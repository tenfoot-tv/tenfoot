//! The daemon pipe: `\.\pipe\tv-launcher-ui` (a Unix socket on Linux), JSON lines (plan §3.7), the
//! same as launcher/src-tauri/src/bridge.rs. One background thread runs a
//! small tokio runtime (overlapped pipe I/O, so reading and writing never
//! wait for each other). When the daemon is not there yet, or restarts, it
//! tries again every second and sends the UI's last `ready` again on each new
//! connection. Messages from the daemon reach the UI thread through
//! `slint::invoke_from_event_loop`.
//!
//! The heartbeat is sent from this thread every 2 s while the daemon's
//! session is not `app` (the UI flips `beating`): nothing slow runs here, and
//! nothing the UI thread does can delay it (the Wyse restart-loop fix).
//! It still proves the UI thread is alive: each beat posts a tiny ping to the
//! UI thread, and the beat is sent only while the UI answered within
//! `UI_SILENT_LIMIT`. A hung UI thread stops the heartbeat, so the daemon's
//! watchdog restarts it, as it did for the React window.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use launcher_core::protocol::{DaemonMessage, UI_PIPE, UiMessage};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};

use super::{DaemonLink, Lines, line};

const RECONNECT_EVERY: Duration = Duration::from_secs(1);
/// Plan §3.5 rule 6.
const HEARTBEAT_EVERY: Duration = Duration::from_secs(2);
/// No beat once the UI thread has not answered a ping for this long (the
/// daemon's own limit is 6 s, so a busy moment of a second or two is fine).
const UI_SILENT_LIMIT: Duration = Duration::from_secs(5);

/// When the UI thread last answered a ping.
pub(crate) struct Liveness {
    base: Instant,
    last_ms: AtomicU64,
}

impl Liveness {
    fn new() -> Arc<Liveness> {
        Arc::new(Liveness { base: Instant::now(), last_ms: AtomicU64::new(0) })
    }

    fn now_ms(&self) -> u64 {
        u64::try_from(self.base.elapsed().as_millis()).unwrap_or(u64::MAX)
    }

    /// Runs on the UI thread.
    fn answer(&self) {
        self.last_ms.store(self.now_ms(), Ordering::Relaxed);
    }

    fn answered_within(&self, limit: Duration) -> bool {
        let silent = self.now_ms().saturating_sub(self.last_ms.load(Ordering::Relaxed));
        u128::from(silent) <= limit.as_millis()
    }
}

/// Asks the UI thread to answer; it does so the next time its event loop runs.
fn ping_ui(alive: Arc<Liveness>) {
    let _ = slint::invoke_from_event_loop(move || alive.answer());
}

pub struct PipeLink {
    to_daemon: UnboundedSender<String>,
    /// The UI's last `ready`, sent again after every reconnection.
    ready: Arc<Mutex<Option<String>>>,
    /// The heartbeat is due (the daemon's last `state` is not `app`).
    beating: Arc<AtomicBool>,
}

impl PipeLink {
    /// Starts the connection thread. `deliver` runs on the UI thread for each
    /// message from the daemon; `connected` tells it when the link comes and goes.
    pub fn start(deliver: fn(DaemonMessage), connected: fn(bool)) -> std::io::Result<PipeLink> {
        PipeLink::start_on(Door::default(), deliver, connected)
    }

    /// As [`Self::start`], on a line whose other end the daemon already holds
    /// (Android, where both are one app).
    #[cfg(unix)]
    pub fn start_with(
        line: std::os::unix::net::UnixStream,
        deliver: fn(DaemonMessage),
        connected: fn(bool),
    ) -> std::io::Result<PipeLink> {
        line.set_nonblocking(true)?;
        PipeLink::start_on(Door { open: Some(line) }, deliver, connected)
    }

    fn start_on(door: Door, deliver: fn(DaemonMessage), connected: fn(bool)) -> std::io::Result<PipeLink> {
        let (to_daemon, queue) = unbounded_channel();
        let ready = Arc::new(Mutex::new(None));
        let thread_ready = ready.clone();
        let beating = Arc::new(AtomicBool::new(true));
        let thread_beating = beating.clone();
        std::thread::Builder::new().name("daemon-pipe".into()).spawn(move || {
            let runtime = match tokio::runtime::Builder::new_current_thread().enable_all().build() {
                Ok(r) => r,
                Err(e) => {
                    eprintln!("MISSING: the daemon connection ({e})  How to fix: restart Tenfoot");
                    return;
                }
            };
            runtime.block_on(run(door, queue, thread_ready, thread_beating, Liveness::new(), deliver, connected));
        })?;
        Ok(PipeLink { to_daemon, ready, beating })
    }
}

impl DaemonLink for PipeLink {
    fn send(&mut self, message: &UiMessage) {
        let text = line(message);
        if matches!(message, UiMessage::Ready { .. })
            && let Ok(mut ready) = self.ready.lock()
        {
            *ready = Some(text.clone());
        }
        // Only fails when the pipe thread has ended, which happens only on exit.
        let _ = self.to_daemon.send(text);
    }

    fn set_heartbeat(&mut self, on: bool) {
        self.beating.store(on, Ordering::Relaxed);
    }

    fn heartbeat(&self) -> bool {
        self.beating.load(Ordering::Relaxed)
    }
}

async fn run(
    mut door: Door,
    mut queue: UnboundedReceiver<String>,
    ready: Arc<Mutex<Option<String>>>,
    beating: Arc<AtomicBool>,
    alive: Arc<Liveness>,
    deliver: fn(DaemonMessage),
    connected: fn(bool),
) {
    let beat = Beat { every: HEARTBEAT_EVERY, silent_limit: UI_SILENT_LIMIT, ping: ping_ui };
    let mut first = true;
    loop {
        if let Ok(pipe) = door.connect().await {
            let _ = slint::invoke_from_event_loop(move || connected(true));
            serve(pipe, &ready, &beating, &alive, &beat, &mut queue, deliver).await;
            let _ = slint::invoke_from_event_loop(move || connected(false));
        } else if first {
            // No daemon at start: the window knows apps cannot open yet.
            let _ = slint::invoke_from_event_loop(move || connected(false));
        }
        first = false;
        tokio::time::sleep(RECONNECT_EVERY).await;
    }
}

/// Where the daemon is met.
#[derive(Default)]
struct Door {
    /// A line that is open already, taken first.
    #[cfg(unix)]
    open: Option<std::os::unix::net::UnixStream>,
}

impl Door {
    #[cfg(windows)]
    async fn connect(&mut self) -> std::io::Result<tokio::net::windows::named_pipe::NamedPipeClient> {
        tokio::net::windows::named_pipe::ClientOptions::new().open(UI_PIPE)
    }

    #[cfg(unix)]
    async fn connect(&mut self) -> std::io::Result<tokio::net::UnixStream> {
        if let Some(line) = self.open.take() {
            return tokio::net::UnixStream::from_std(line);
        }
        let path = launcher_core::protocol::socket_path(UI_PIPE).ok_or(std::io::ErrorKind::NotFound)?;
        tokio::net::UnixStream::connect(path).await
    }
}

/// How the heartbeat runs (tests shorten the times and fake the UI thread).
struct Beat {
    every: Duration,
    silent_limit: Duration,
    ping: fn(Arc<Liveness>),
}

async fn serve<S>(
    pipe: S,
    ready: &Mutex<Option<String>>,
    beating: &AtomicBool,
    alive: &Arc<Liveness>,
    beat_rule: &Beat,
    queue: &mut UnboundedReceiver<String>,
    deliver: fn(DaemonMessage),
) where
    S: tokio::io::AsyncRead + tokio::io::AsyncWrite,
{
    // What the UI said while there was no daemon is out of date, except `ready`.
    while queue.try_recv().is_ok() {}
    let (mut reader, mut writer) = tokio::io::split(pipe);
    let ready = ready.lock().ok().and_then(|r| r.clone());
    if let Some(ready) = ready
        && writer.write_all(ready.as_bytes()).await.is_err()
    {
        return;
    }
    let heartbeat = line(&UiMessage::Heartbeat { frame_ms: 0.0 });
    // A new connection starts with a fresh answer, so the first beat goes out.
    alive.answer();
    let mut beat = tokio::time::interval(beat_rule.every);
    beat.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    beat.tick().await;
    let mut lines = Lines::default();
    let mut buf = vec![0u8; 16 * 1024];
    loop {
        tokio::select! {
            _ = beat.tick() => {
                if beating.load(Ordering::Relaxed) {
                    (beat_rule.ping)(alive.clone());
                    if alive.answered_within(beat_rule.silent_limit)
                        && writer.write_all(heartbeat.as_bytes()).await.is_err()
                    {
                        return;
                    }
                }
            },
            read = reader.read(&mut buf) => match read {
                Ok(0) | Err(_) => return,
                Ok(n) => {
                    for text in lines.push(&buf[..n]) {
                        // A line this version does not know is skipped, never fatal.
                        if let Ok(message) = serde_json::from_slice::<DaemonMessage>(&text) {
                            let _ = slint::invoke_from_event_loop(move || deliver(message));
                        }
                    }
                }
            },
            next = queue.recv() => match next {
                Some(text) => {
                    if writer.write_all(text.as_bytes()).await.is_err() {
                        return;
                    }
                }
                None => return,
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn no_messages(_: DaemonMessage) {}

    /// A UI thread that answers at once.
    fn answers(alive: Arc<Liveness>) {
        alive.answer();
    }

    /// A hung UI thread: the ping is never answered.
    fn hung(_: Arc<Liveness>) {}

    /// Reads what the UI wrote for `wait`, with the heartbeat on or off.
    fn written(on: bool, wait: Duration) -> String {
        written_with(on, answers, wait)
    }

    fn written_with(on: bool, ping: fn(Arc<Liveness>), wait: Duration) -> String {
        let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().expect("a runtime");
        runtime.block_on(async {
            let (ui_end, mut daemon_end) = tokio::io::duplex(4096);
            let (_to_daemon, mut queue) = unbounded_channel::<String>();
            let ready = Mutex::new(None);
            let beating = AtomicBool::new(on);
            let alive = Liveness::new();
            let rule = Beat { every: Duration::from_millis(20), silent_limit: Duration::from_millis(50), ping };
            let _ = tokio::time::timeout(wait, serve(ui_end, &ready, &beating, &alive, &rule, &mut queue, no_messages))
                .await;
            let mut out = vec![0u8; 4096];
            let n = tokio::time::timeout(Duration::from_millis(50), daemon_end.read(&mut out)).await;
            String::from_utf8_lossy(&out[..n.ok().and_then(Result::ok).unwrap_or(0)]).into_owned()
        })
    }

    #[test]
    fn heartbeat_runs_on_the_pipe_thread_and_stops_while_an_app_is_in_front() {
        // Every 20 ms: three in 400 ms leaves room for a busy build PC.
        let on = written(true, Duration::from_millis(400));
        assert!(on.matches("\"heartbeat\"").count() >= 3, "{on}");
        let off = written(false, Duration::from_millis(400));
        assert!(!off.contains("heartbeat"), "{off}");
    }

    /// A new connection (the daemon restarted, or the pipe came back) starts
    /// with the UI's last `ready`; what was queued while there was no daemon
    /// (a `launch` pressed meanwhile) is dropped, never sent late.
    #[test]
    fn a_new_connection_sends_ready_first_and_drops_what_was_queued() {
        let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().expect("a runtime");
        let text = runtime.block_on(async {
            let (ui_end, mut daemon_end) = tokio::io::duplex(4096);
            let (to_daemon, mut queue) = unbounded_channel::<String>();
            to_daemon.send(line(&UiMessage::Launch { app_id: "stale".into() })).expect("queued");
            let ready = Mutex::new(Some(line(&UiMessage::Ready { protocol: 1, shell: "living-room".into() })));
            let beating = AtomicBool::new(false);
            let alive = Liveness::new();
            let rule = Beat { every: Duration::from_secs(60), silent_limit: Duration::from_secs(60), ping: answers };
            let serving = serve(ui_end, &ready, &beating, &alive, &rule, &mut queue, no_messages);
            let _ = tokio::time::timeout(Duration::from_millis(50), serving).await;
            let mut out = vec![0u8; 4096];
            let n = tokio::time::timeout(Duration::from_millis(50), daemon_end.read(&mut out)).await;
            String::from_utf8_lossy(&out[..n.ok().and_then(Result::ok).unwrap_or(0)]).into_owned()
        });
        assert!(text.starts_with("{\"type\":\"ready\""), "{text}");
        assert!(!text.contains("stale"), "a launch from before the connection was sent: {text}");
    }

    #[test]
    fn a_hung_ui_thread_stops_the_heartbeat() {
        // The connection's fresh answer covers the first 50 ms, then nothing
        // answers: a few beats at most, then silence for the rest of the window.
        let text = written_with(true, hung, Duration::from_millis(300));
        let beats = text.matches("\"heartbeat\"").count();
        assert!(beats <= 3, "{beats} beats from a hung UI: {text}");
        let alive = written_with(true, answers, Duration::from_millis(300));
        // Windows timers tick about every 15.6 ms, so 20 ms beats come slower.
        assert!(alive.matches("\"heartbeat\"").count() >= 5, "{alive}");
    }
}
