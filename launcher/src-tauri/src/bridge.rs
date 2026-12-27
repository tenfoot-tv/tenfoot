//! The thin bridge between the page and `launcherd` (plan §3.7): JSON lines
//! over `\\.\pipe\tv-launcher-ui`. The page sends with the `daemon_send`
//! command and hears the daemon through the `daemon-message` event
//! (`launcher/ui/src/core/tauriLink.ts`).
//!
//! The window hides itself when the daemon says `app` and comes back at
//! `home` (plan §3.6 steps 3 and 5); the daemon still checks and raises it.
//! When the daemon is not there yet (or restarts), the bridge keeps trying
//! every second and sends the page's `ready` again on each new connection.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use launcher_core::protocol::{DaemonMessage, MAX_LINE_BYTES, SessionState, UI_PIPE, UiMessage};
use tauri::{AppHandle, Emitter, Manager, State};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};

pub const WINDOW: &str = "main";
/// Payload: one `DaemonMessage` as JSON.
const EVENT_MESSAGE: &str = "daemon-message";
/// Payload: `true` when connected to the daemon, `false` when the link is lost.
const EVENT_LINK: &str = "daemon-link";
const RECONNECT_EVERY: Duration = Duration::from_secs(1);

#[derive(Clone)]
pub struct Bridge(Arc<Inner>);

struct Inner {
    to_daemon: UnboundedSender<String>,
    queue: Mutex<Option<UnboundedReceiver<String>>>,
    /// The page's last `ready`, sent again after every reconnection.
    ready: Mutex<Option<String>>,
    connected: AtomicBool,
}

impl Bridge {
    pub fn new() -> Bridge {
        let (to_daemon, queue) = unbounded_channel();
        Bridge(Arc::new(Inner {
            to_daemon,
            queue: Mutex::new(Some(queue)),
            ready: Mutex::new(None),
            connected: AtomicBool::new(false),
        }))
    }
}

fn line(message: &UiMessage) -> String {
    let mut text = serde_json::to_string(message).unwrap_or_default();
    text.push('\n');
    text
}

/// The page sends one message. Unknown shapes are refused by the type itself.
#[tauri::command]
pub fn daemon_send(message: UiMessage, bridge: State<'_, Bridge>) {
    let text = line(&message);
    if matches!(message, UiMessage::Ready { .. })
        && let Ok(mut ready) = bridge.0.ready.lock()
    {
        *ready = Some(text.clone());
    }
    // Only fails when the bridge task has ended, which happens only on exit.
    let _ = bridge.0.to_daemon.send(text);
}

#[tauri::command]
pub fn daemon_connected(bridge: State<'_, Bridge>) -> bool {
    bridge.0.connected.load(Ordering::SeqCst)
}

/// Starts the connection task on Tauri's runtime.
pub fn start(app: AppHandle, bridge: Bridge) {
    let Some(mut queue) = bridge.0.queue.lock().ok().and_then(|mut q| q.take()) else { return };
    tauri::async_runtime::spawn(async move {
        loop {
            if let Ok(pipe) = open_pipe() {
                bridge.0.connected.store(true, Ordering::SeqCst);
                let _ = app.emit(EVENT_LINK, true);
                serve(&app, &bridge, pipe, &mut queue).await;
                bridge.0.connected.store(false, Ordering::SeqCst);
                let _ = app.emit(EVENT_LINK, false);
            }
            tokio::time::sleep(RECONNECT_EVERY).await;
        }
    });
}

#[cfg(windows)]
fn open_pipe() -> std::io::Result<tokio::net::windows::named_pipe::NamedPipeClient> {
    tokio::net::windows::named_pipe::ClientOptions::new().open(UI_PIPE)
}

/// Not built for other systems yet (CONTRIBUTING.md: Windows first).
#[cfg(not(windows))]
fn open_pipe() -> std::io::Result<tokio::io::DuplexStream> {
    let _ = UI_PIPE;
    Err(std::io::Error::new(std::io::ErrorKind::Unsupported, "Windows only"))
}

async fn serve<S>(app: &AppHandle, bridge: &Bridge, pipe: S, queue: &mut UnboundedReceiver<String>)
where
    S: tokio::io::AsyncRead + tokio::io::AsyncWrite,
{
    // What the page said while there was no daemon is out of date, except `ready`.
    while queue.try_recv().is_ok() {}
    let (mut reader, mut writer) = tokio::io::split(pipe);
    let ready = bridge.0.ready.lock().ok().and_then(|r| r.clone());
    if let Some(ready) = ready
        && writer.write_all(ready.as_bytes()).await.is_err()
    {
        return;
    }
    let mut lines = Lines::default();
    let mut buf = vec![0u8; 16 * 1024];
    loop {
        tokio::select! {
            read = reader.read(&mut buf) => match read {
                Ok(0) | Err(_) => return,
                Ok(n) => {
                    for text in lines.push(&buf[..n]) {
                        // A line this version does not know is skipped, never fatal.
                        if let Ok(message) = serde_json::from_slice::<DaemonMessage>(&text) {
                            deliver(app, message);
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

fn deliver(app: &AppHandle, message: DaemonMessage) {
    if let DaemonMessage::State { state } = &message
        && let Some(window) = app.get_webview_window(WINDOW)
    {
        match state {
            // Plan §3.3: hidden while an app runs, which frees the GPU and memory.
            SessionState::App { .. } => {
                let _ = window.hide();
                #[cfg(windows)]
                crate::memory::set_low(&window, true);
            }
            SessionState::Home => {
                #[cfg(windows)]
                crate::memory::set_low(&window, false);
                let _ = window.show();
                let _ = window.set_focus();
            }
            _ => {}
        }
    }
    let _ = app.emit(EVENT_MESSAGE, &message);
}

/// Splits bytes into lines of at most `MAX_LINE_BYTES`; longer lines are dropped.
#[derive(Default)]
struct Lines {
    buffer: Vec<u8>,
    discarding: bool,
}

impl Lines {
    fn push(&mut self, bytes: &[u8]) -> Vec<Vec<u8>> {
        let mut out = Vec::new();
        for &b in bytes {
            if b == b'\n' {
                if !self.discarding && !self.buffer.is_empty() {
                    out.push(std::mem::take(&mut self.buffer));
                }
                self.buffer.clear();
                self.discarding = false;
            } else if self.buffer.len() >= MAX_LINE_BYTES {
                self.discarding = true;
                self.buffer.clear();
            } else if !self.discarding {
                self.buffer.push(b);
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_split_and_cap() {
        let mut l = Lines::default();
        assert!(l.push(b"{\"type\":").is_empty());
        assert_eq!(l.push(b"\"home\"}\n\n{}\n"), vec![b"{\"type\":\"home\"}".to_vec(), b"{}".to_vec()]);
        let long = vec![b'x'; MAX_LINE_BYTES + 1];
        assert!(l.push(&long).is_empty());
        assert_eq!(l.push(b"\nok\n"), vec![b"ok".to_vec()]);
    }

    #[test]
    fn ready_line_is_the_wire_format() {
        let text = line(&UiMessage::Ready { protocol: 1, shell: "living-room".into() });
        assert_eq!(text, "{\"type\":\"ready\",\"protocol\":1,\"shell\":\"living-room\"}\n");
    }
}
