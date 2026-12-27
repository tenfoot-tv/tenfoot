//! The two pipe servers (plan §3.7, `docs/contracts.md` §4):
//!
//! - `\\.\pipe\tv-launcher-ui`: one UI at a time. Its lines become
//!   [`Incoming::Ui`]; what the run loop puts in the [`UiOutbox`](crate::ipc::UiOutbox) is written
//!   back as lines. A second UI cannot connect while one is connected.
//! - `\\.\pipe\tv-launcher-ctl`: `launcherctl`. Each request line becomes
//!   [`Incoming::Ctl`], and the run loop's reply is written back as one line.
//!
//! A synchronous Windows pipe handle serialises its reads and writes, so a
//! read that waits for the UI would hold up messages to it. The UI loop
//! therefore never waits inside a read: it waits on the outbox for a short
//! moment, then takes whatever bytes have arrived ([`Connection::poll_read`]).
//! The loops are generic and tested with in-memory streams; only creating and
//! connecting the pipes is Windows code (`windows` below, the one unsafe part).
//! A broken or vanished client never stops the servers.

use std::io::{self, Read, Write};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::time::Duration;

use launcher_core::protocol::{CtlRequest, CtlResponse, DaemonMessage, PROTOCOL_VERSION, UiMessage};

use super::{Incoming, LineDecoder, encode};

/// How long `launcherctl` waits for the run loop's answer.
pub const CTL_REPLY_TIMEOUT: Duration = Duration::from_secs(5);
/// How often the UI loop looks for bytes from the UI when nothing goes out.
pub const UI_POLL: Duration = Duration::from_millis(15);
const READ_CHUNK: usize = 16 * 1024;

/// A connected UI as the UI loop sees it.
pub trait Connection {
    /// The bytes that have arrived, without waiting: `Ok(None)` when there are
    /// none yet, `Ok(Some(0))` when the UI has gone.
    fn poll_read(&mut self, buf: &mut [u8]) -> io::Result<Option<usize>>;
    fn send(&mut self, bytes: &[u8]) -> io::Result<()>;
}

/// Serves one connected UI until it disconnects. Returns `false` when the run
/// loop has gone (the outbox is closed) and the server should stop.
pub fn serve_ui(conn: &mut impl Connection, incoming: &Sender<Incoming>, outbox: &Receiver<DaemonMessage>) -> bool {
    // Messages meant for an earlier UI are dropped; the run loop sends the
    // current state when it sees `UiConnected`.
    while outbox.try_recv().is_ok() {}
    if incoming.send(Incoming::UiConnected).is_err() {
        return false;
    }
    let mut decoder = LineDecoder::default();
    let mut buf = vec![0u8; READ_CHUNK];
    let mut gate = ReadyGate::default();
    let keep_serving = 'serve: loop {
        match outbox.recv_timeout(UI_POLL) {
            Ok(first) => {
                let mut lines = encode(&first);
                while let Ok(more) = outbox.try_recv() {
                    lines.push_str(&encode(&more));
                }
                if conn.send(lines.as_bytes()).is_err() {
                    break true;
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break false,
        }
        loop {
            match conn.poll_read(&mut buf) {
                Ok(None) => break,
                Ok(Some(0)) | Err(_) => break 'serve true,
                Ok(Some(n)) => {
                    for message in decoder.push::<UiMessage>(&buf[..n]) {
                        match message {
                            Ok(m) => {
                                let (pass, refused) = gate.pass(m);
                                for m in pass {
                                    if incoming.send(Incoming::Ui(m)).is_err() {
                                        break 'serve false;
                                    }
                                }
                                if refused {
                                    log("UI pipe: a launcher screen of another version; disconnected");
                                    break 'serve true;
                                }
                            }
                            Err(e) => log(&format!("UI pipe: {e}")),
                        }
                    }
                }
            }
        }
    };
    let _ = incoming.send(Incoming::UiDisconnected);
    keep_serving
}

/// Messages a UI sends before its `ready` (at most this many) wait for it.
const MAX_BEFORE_READY: usize = 256;

/// One connection's `ready` rule (audit 19 December, #4): nothing a UI asks
/// counts before it said `ready` with this daemon's protocol. What came
/// earlier waits for that `ready`; a `ready` of another protocol ends the
/// connection (it is passed on first, so the run loop logs why).
#[derive(Default)]
struct ReadyGate {
    ready: bool,
    waiting: Vec<UiMessage>,
}

impl ReadyGate {
    /// The messages to hand to the run loop now, and whether to disconnect.
    fn pass(&mut self, message: UiMessage) -> (Vec<UiMessage>, bool) {
        match message {
            UiMessage::Ready { protocol, .. } if protocol != PROTOCOL_VERSION => {
                self.waiting.clear();
                (vec![message], true)
            }
            UiMessage::Ready { .. } => {
                self.ready = true;
                let mut pass = vec![message];
                pass.append(&mut self.waiting);
                (pass, false)
            }
            _ if self.ready => (vec![message], false),
            _ => {
                if self.waiting.len() < MAX_BEFORE_READY {
                    self.waiting.push(message);
                } else {
                    log("UI pipe: too many messages before ready; one was dropped");
                }
                (Vec::new(), false)
            }
        }
    }
}

/// Serves one `launcherctl` connection: every request line gets one answer
/// line. Returns when the client closes the connection.
pub fn serve_ctl(stream: &mut (impl Read + Write), incoming: &Sender<Incoming>) {
    let mut decoder = LineDecoder::default();
    let mut buf = vec![0u8; READ_CHUNK];
    loop {
        let n = match stream.read(&mut buf) {
            Ok(0) | Err(_) => return,
            Ok(n) => n,
        };
        for request in decoder.push::<CtlRequest>(&buf[..n]) {
            let response = match request {
                Ok(request) => ask_run_loop(incoming, request),
                Err(e) => failure(e),
            };
            if stream.write_all(encode(&response).as_bytes()).and_then(|()| stream.flush()).is_err() {
                return;
            }
        }
    }
}

fn ask_run_loop(incoming: &Sender<Incoming>, request: CtlRequest) -> CtlResponse {
    let (reply, answer) = mpsc::channel();
    if incoming.send(Incoming::ctl(request, reply)).is_err() {
        return failure("the launcher is shutting down".into());
    }
    answer.recv_timeout(CTL_REPLY_TIMEOUT).unwrap_or_else(|_| {
        failure("the launcher did not answer in time; if it had already started, it may still finish".into())
    })
}

fn failure(message: String) -> CtlResponse {
    CtlResponse { ok: false, message: Some(message), status: None, update: None }
}

fn log(line: &str) {
    eprintln!("launcherd: {line}");
}

/// Why `launcherctl` could not get an answer.
#[derive(Debug)]
pub enum CtlError {
    /// No control pipe: the daemon is not running.
    NotRunning,
    Io(io::Error),
    BadAnswer(String),
}

impl std::fmt::Display for CtlError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            CtlError::NotRunning => write!(
                f,
                "the launcher is not running (no launcherd found). It starts when the TV account signs in; \
                 to start it by hand, run {}",
                if cfg!(windows) { "launcherd.exe" } else { "Tenfoot from the menu" }
            ),
            CtlError::Io(e) => write!(f, "could not talk to the launcher: {e}"),
            CtlError::BadAnswer(e) => {
                write!(f, "the launcher gave an answer this launcherctl does not understand: {e}")
            }
        }
    }
}

/// Reads one answer line from a blocking stream (the `launcherctl` side).
pub fn read_answer(stream: &mut impl Read) -> Result<CtlResponse, CtlError> {
    let mut decoder = LineDecoder::default();
    let mut buf = [0u8; 4096];
    loop {
        let n = stream.read(&mut buf).map_err(CtlError::Io)?;
        if n == 0 {
            return Err(CtlError::BadAnswer("the connection closed before an answer".into()));
        }
        if let Some(first) = decoder.push::<CtlResponse>(&buf[..n]).into_iter().next() {
            return first.map_err(CtlError::BadAnswer);
        }
    }
}

#[cfg(windows)]
pub use windows::{CtlClient, start, start_named};

#[cfg(unix)]
pub use super::socket::{CtlClient, serve_stream, start, start_named};

#[cfg(windows)]
#[allow(unsafe_code)]
mod windows {
    use std::fs::{File, OpenOptions};
    use std::io::{self, Read, Write};
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
    use std::sync::mpsc::{Receiver, Sender};
    use std::time::{Duration, Instant};

    use launcher_core::protocol::{CTL_PIPE, CtlRequest, CtlResponse, DaemonMessage, UI_PIPE};
    use windows_sys::Win32::Foundation::{ERROR_BROKEN_PIPE, ERROR_PIPE_CONNECTED, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::Storage::FileSystem::{FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_ACCESS_DUPLEX};
    use windows_sys::Win32::System::Pipes::{
        ConnectNamedPipe, CreateNamedPipeW, PIPE_READMODE_BYTE, PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE,
        PIPE_UNLIMITED_INSTANCES, PIPE_WAIT, PeekNamedPipe,
    };

    use super::{Connection, CtlError, Incoming, encode, log, read_answer, serve_ctl, serve_ui};

    /// `ERROR_PIPE_BUSY`: every instance is in use.
    const ERROR_PIPE_BUSY: i32 = 231;
    const BUSY_WAIT: Duration = Duration::from_secs(3);
    /// Wait before re-creating a pipe after an error, so a failure cannot spin.
    const RETRY_PAUSE: Duration = Duration::from_millis(500);
    const BUFFER_BYTES: u32 = 64 * 1024;

    /// Starts both servers on the standard pipe names (`supervisor::Hooks::start_pipes`).
    pub fn start(incoming: Sender<Incoming>, outbox: Receiver<DaemonMessage>) -> io::Result<()> {
        start_named(UI_PIPE, CTL_PIPE, incoming, outbox)
    }

    /// Starts both servers, each on its own thread. `from_run_loop` is the
    /// receiving end of the run loop's [`UiOutbox`](crate::ipc::UiOutbox); when the run loop drops
    /// its sender, the UI server stops.
    pub fn start_named(
        ui_pipe: &str,
        ctl_pipe: &str,
        incoming: Sender<Incoming>,
        from_run_loop: Receiver<DaemonMessage>,
    ) -> io::Result<()> {
        // The first instances are made here, so a second daemon fails at once
        // (FILE_FLAG_FIRST_PIPE_INSTANCE) instead of quietly sharing the names.
        let ui_first = create(ui_pipe, true, 1)?;
        let ctl_first = create(ctl_pipe, true, PIPE_UNLIMITED_INSTANCES)?;

        let ctl_incoming = incoming.clone();
        let ctl_name = ctl_pipe.to_string();
        std::thread::Builder::new()
            .name("ipc-ctl".into())
            .spawn(move || ctl_server(ctl_first, &ctl_name, &ctl_incoming))?;
        let ui_name = ui_pipe.to_string();
        std::thread::Builder::new()
            .name("ipc-ui".into())
            .spawn(move || ui_server(ui_first, &ui_name, &incoming, &from_run_loop))?;
        Ok(())
    }

    /// One UI at a time: a single pipe instance, made again after the UI has gone.
    fn ui_server(first: File, name: &str, incoming: &Sender<Incoming>, outbox: &Receiver<DaemonMessage>) {
        let mut server = first;
        loop {
            if connect(&server).is_ok() && !serve_ui(&mut UiPipe(&server), incoming, outbox) {
                return;
            }
            drop(server);
            server = create_retrying(name, 1);
        }
    }

    /// Each `launcherctl` call is served on its own thread; the next instance
    /// exists before a call is served, so a second call never finds no pipe.
    fn ctl_server(first: File, name: &str, incoming: &Sender<Incoming>) {
        let mut server = first;
        loop {
            if let Err(e) = connect(&server) {
                log(&format!("control pipe: {e}"));
                server = create_retrying(name, PIPE_UNLIMITED_INSTANCES);
                continue;
            }
            let mut connected = std::mem::replace(&mut server, create_retrying(name, PIPE_UNLIMITED_INSTANCES));
            let incoming = incoming.clone();
            let spawned = std::thread::Builder::new()
                .name("ipc-ctl-client".into())
                .spawn(move || serve_ctl(&mut connected, &incoming));
            if let Err(e) = spawned {
                log(&format!("control pipe: {e}"));
            }
        }
    }

    fn create_retrying(name: &str, max_instances: u32) -> File {
        loop {
            match create(name, false, max_instances) {
                Ok(pipe) => return pipe,
                Err(e) => {
                    log(&format!("could not create pipe {name}: {e}"));
                    std::thread::sleep(RETRY_PAUSE);
                }
            }
        }
    }

    fn create(name: &str, first: bool, max_instances: u32) -> io::Result<File> {
        let wide: Vec<u16> = name.encode_utf16().chain(Some(0)).collect();
        let open_mode = PIPE_ACCESS_DUPLEX | if first { FILE_FLAG_FIRST_PIPE_INSTANCE } else { 0 };
        let pipe_mode = PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS;
        // SAFETY: `wide` is a NUL-terminated UTF-16 string that outlives the
        // call; a null security-attributes pointer asks for the default
        // descriptor (the creating user, SYSTEM and administrators).
        let handle = unsafe {
            CreateNamedPipeW(
                wide.as_ptr(),
                open_mode,
                pipe_mode,
                max_instances,
                BUFFER_BYTES,
                BUFFER_BYTES,
                0,
                std::ptr::null(),
            )
        };
        if handle == INVALID_HANDLE_VALUE {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: CreateNamedPipeW returned a valid handle that nothing else
        // owns; the File closes it exactly once.
        Ok(File::from(unsafe { OwnedHandle::from_raw_handle(handle) }))
    }

    /// Waits for a client. A client that connected between create and this
    /// call (ERROR_PIPE_CONNECTED) is a success too.
    fn connect(pipe: &File) -> io::Result<()> {
        // SAFETY: the handle is a pipe server handle owned by `pipe` and open
        // for the whole call; a null OVERLAPPED means a blocking wait, which
        // matches the synchronous handle made by `create`.
        let ok = unsafe { ConnectNamedPipe(pipe.as_raw_handle(), std::ptr::null_mut()) };
        if ok != 0 {
            return Ok(());
        }
        let e = io::Error::last_os_error();
        if e.raw_os_error() == Some(ERROR_PIPE_CONNECTED as i32) { Ok(()) } else { Err(e) }
    }

    struct UiPipe<'a>(&'a File);

    impl Connection for UiPipe<'_> {
        fn poll_read(&mut self, buf: &mut [u8]) -> io::Result<Option<usize>> {
            let mut available: u32 = 0;
            // SAFETY: the handle is open for the call; no data buffer is
            // passed (null, size 0), and `available` is a valid out pointer.
            let ok = unsafe {
                PeekNamedPipe(
                    self.0.as_raw_handle(),
                    std::ptr::null_mut(),
                    0,
                    std::ptr::null_mut(),
                    &mut available,
                    std::ptr::null_mut(),
                )
            };
            if ok == 0 {
                let e = io::Error::last_os_error();
                return if e.raw_os_error() == Some(ERROR_BROKEN_PIPE as i32) { Ok(Some(0)) } else { Err(e) };
            }
            if available == 0 {
                return Ok(None);
            }
            // At least `available` bytes are waiting, so this read returns at once.
            let take = buf.len().min(available as usize);
            (&*self.0).read(&mut buf[..take]).map(Some)
        }

        fn send(&mut self, bytes: &[u8]) -> io::Result<()> {
            (&*self.0).write_all(bytes)
        }
    }

    /// `launcherctl`'s side of the control pipe (blocking, one request at a time).
    pub struct CtlClient {
        pipe: File,
    }

    impl CtlClient {
        pub fn connect() -> Result<CtlClient, CtlError> {
            CtlClient::connect_to(CTL_PIPE)
        }

        pub fn connect_to(name: &str) -> Result<CtlClient, CtlError> {
            let started = Instant::now();
            loop {
                match OpenOptions::new().read(true).write(true).open(name) {
                    Ok(pipe) => return Ok(CtlClient { pipe }),
                    Err(e) if e.kind() == io::ErrorKind::NotFound => return Err(CtlError::NotRunning),
                    Err(e) if e.raw_os_error() == Some(ERROR_PIPE_BUSY) && started.elapsed() < BUSY_WAIT => {
                        std::thread::sleep(Duration::from_millis(50));
                    }
                    Err(e) => return Err(CtlError::Io(e)),
                }
            }
        }

        pub fn request(&mut self, request: &CtlRequest) -> Result<CtlResponse, CtlError> {
            self.pipe.write_all(encode(request).as_bytes()).map_err(CtlError::Io)?;
            read_answer(&mut self.pipe)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use launcher_core::protocol::{Action, SessionState};
    use std::collections::VecDeque;
    use std::sync::{Arc, Mutex};

    fn next(rx: &Receiver<Incoming>) -> Incoming {
        rx.recv_timeout(Duration::from_secs(5)).expect("no message from the pipe server")
    }

    /// An in-memory UI: chunks to deliver, then a disconnect; what was sent.
    #[derive(Default, Clone)]
    struct FakeUi {
        chunks: Arc<Mutex<VecDeque<Vec<u8>>>>,
        sent: Arc<Mutex<Vec<u8>>>,
        gone: Arc<Mutex<bool>>,
    }

    impl Connection for FakeUi {
        fn poll_read(&mut self, buf: &mut [u8]) -> io::Result<Option<usize>> {
            match self.chunks.lock().unwrap().pop_front() {
                Some(chunk) => {
                    buf[..chunk.len()].copy_from_slice(&chunk);
                    Ok(Some(chunk.len()))
                }
                None if *self.gone.lock().unwrap() => Ok(Some(0)),
                None => Ok(None),
            }
        }
        fn send(&mut self, bytes: &[u8]) -> io::Result<()> {
            self.sent.lock().unwrap().extend_from_slice(bytes);
            Ok(())
        }
    }

    #[test]
    fn ui_lines_in_both_directions() {
        let (tx, rx) = mpsc::channel();
        let (outbox, queue) = mpsc::channel();
        // Queued before the UI connected: dropped.
        outbox.send(DaemonMessage::AdminMenu).unwrap();
        let ui = FakeUi::default();
        let ready = encode(&UiMessage::Ready { protocol: 1, shell: "living-room".into() });
        let (a, b) = ready.split_at(7);
        ui.chunks
            .lock()
            .unwrap()
            .extend([a.as_bytes().to_vec(), format!("{b}not json\n{}", encode(&UiMessage::Home)).into_bytes()]);
        let mut conn = ui.clone();
        let server = std::thread::spawn(move || serve_ui(&mut conn, &tx, &queue));

        assert!(matches!(next(&rx), Incoming::UiConnected));
        assert!(matches!(next(&rx), Incoming::Ui(UiMessage::Ready { protocol: 1, .. })));
        assert!(matches!(next(&rx), Incoming::Ui(UiMessage::Home)));
        outbox.send(DaemonMessage::State { state: SessionState::Home }).unwrap();
        outbox.send(DaemonMessage::Input { action: Action::Down }).unwrap();
        let expected = "{\"type\":\"state\",\"state\":{\"name\":\"home\"}}\n{\"type\":\"input\",\"action\":\"down\"}\n";
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        while ui.sent.lock().unwrap().len() < expected.len() && std::time::Instant::now() < deadline {
            std::thread::sleep(UI_POLL);
        }
        assert_eq!(String::from_utf8(ui.sent.lock().unwrap().clone()).unwrap(), expected);

        *ui.gone.lock().unwrap() = true;
        assert!(server.join().unwrap(), "a UI leaving must not stop the server");
        assert!(matches!(next(&rx), Incoming::UiDisconnected));
    }

    /// Audit 19 December, #4: a UI of another protocol cannot change
    /// anything: its `ready` is passed on (the run loop logs it), what follows
    /// is not, and the connection ends. A UI's requests before its `ready`
    /// wait for it.
    #[test]
    fn nothing_counts_before_a_ready_of_this_protocol() {
        let (tx, rx) = mpsc::channel();
        let (_outbox, queue) = mpsc::channel();
        let ui = FakeUi::default();
        let wrong = UiMessage::Ready { protocol: PROTOCOL_VERSION + 1, shell: "living-room".into() };
        ui.chunks.lock().unwrap().push_back(format!("{}{}", encode(&wrong), encode(&UiMessage::Running)).into_bytes());
        let mut conn = ui.clone();
        assert!(serve_ui(&mut conn, &tx, &queue), "the server goes on for the next UI");
        assert!(matches!(next(&rx), Incoming::UiConnected));
        assert!(matches!(next(&rx), Incoming::Ui(UiMessage::Ready { .. })));
        assert!(matches!(next(&rx), Incoming::UiDisconnected));
        assert!(rx.try_recv().is_err(), "nothing after the wrong ready");

        let (tx, rx) = mpsc::channel();
        let (_outbox, queue) = mpsc::channel();
        let ui = FakeUi::default();
        let ready = UiMessage::Ready { protocol: PROTOCOL_VERSION, shell: "living-room".into() };
        ui.chunks.lock().unwrap().extend([
            encode(&UiMessage::Running).into_bytes(),
            encode(&ready).into_bytes(),
            encode(&UiMessage::Home).into_bytes(),
        ]);
        *ui.gone.lock().unwrap() = true;
        let mut conn = ui.clone();
        assert!(serve_ui(&mut conn, &tx, &queue));
        assert!(matches!(next(&rx), Incoming::UiConnected));
        assert!(matches!(next(&rx), Incoming::Ui(UiMessage::Ready { .. })), "ready first");
        assert!(matches!(next(&rx), Incoming::Ui(UiMessage::Running)), "then what waited for it");
        assert!(matches!(next(&rx), Incoming::Ui(UiMessage::Home)));
        assert!(matches!(next(&rx), Incoming::UiDisconnected));
    }

    #[test]
    fn closed_outbox_stops_the_ui_server() {
        let (tx, rx) = mpsc::channel();
        let (outbox, queue) = mpsc::channel::<DaemonMessage>();
        drop(outbox);
        assert!(!serve_ui(&mut FakeUi::default(), &tx, &queue));
        assert!(matches!(next(&rx), Incoming::UiConnected));
        assert!(matches!(next(&rx), Incoming::UiDisconnected));
    }

    /// A blocking in-memory `launcherctl` connection.
    struct FakeCtl {
        input: io::Cursor<Vec<u8>>,
        output: Vec<u8>,
    }
    impl Read for FakeCtl {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            // Three bytes at a time: lines arrive split across reads.
            let n = buf.len().min(3);
            self.input.read(&mut buf[..n])
        }
    }
    impl Write for FakeCtl {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            self.output.write(buf)
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    /// A fake run loop: answers `status` with ok, anything else with a message.
    fn fake_run_loop(rx: Receiver<Incoming>) -> std::thread::JoinHandle<usize> {
        std::thread::spawn(move || {
            let mut answered = 0;
            while let Ok(Incoming::Ctl { request, reply, .. }) = rx.recv_timeout(Duration::from_secs(5)) {
                answered += 1;
                let ok = matches!(request, CtlRequest::Status);
                let _ = reply.send(CtlResponse {
                    ok,
                    message: (!ok).then(|| format!("{request:?}")),
                    status: None,
                    update: None,
                });
            }
            answered
        })
    }

    #[test]
    fn ctl_answers_each_line_and_reports_bad_ones() {
        let (tx, rx) = mpsc::channel();
        let run_loop = fake_run_loop(rx);
        let input =
            format!("{}garbage\n{}", encode(&CtlRequest::Status), encode(&CtlRequest::Inject { action: Action::Ok }));
        let mut conn = FakeCtl { input: io::Cursor::new(input.into_bytes()), output: Vec::new() };
        serve_ctl(&mut conn, &tx);
        drop(tx);
        let answers: Vec<CtlResponse> =
            String::from_utf8(conn.output).unwrap().lines().map(|l| serde_json::from_str(l).unwrap()).collect();
        assert_eq!(answers.len(), 3);
        assert!(answers[0].ok);
        assert!(!answers[1].ok && answers[1].message.as_deref().unwrap().starts_with("bad message"));
        assert!(!answers[2].ok && answers[2].message.as_deref().unwrap().contains("Inject"));
        assert_eq!(run_loop.join().unwrap(), 2);
    }

    #[test]
    fn ctl_without_a_run_loop_answers_not_ok() {
        let (tx, rx) = mpsc::channel();
        drop(rx);
        let mut conn = FakeCtl { input: io::Cursor::new(encode(&CtlRequest::Status).into_bytes()), output: Vec::new() };
        serve_ctl(&mut conn, &tx);
        let answer: CtlResponse = serde_json::from_slice(conn.output.trim_ascii_end()).unwrap();
        assert!(!answer.ok);
    }

    #[test]
    fn blocking_answer_reader() {
        let mut stream: &[u8] = b"{\"ok\":true}\n";
        assert!(read_answer(&mut stream).unwrap().ok);
        let mut empty: &[u8] = b"";
        assert!(matches!(read_answer(&mut empty), Err(CtlError::BadAnswer(_))));
    }

    /// The real sockets, in a folder of their own so a running daemon is not disturbed.
    #[cfg(unix)]
    #[test]
    fn real_sockets_end_to_end() {
        use std::io::BufRead;
        use std::os::unix::fs::PermissionsExt;
        use std::os::unix::net::UnixStream;
        let dir = std::env::temp_dir().join(format!("tenfoot-ipc-{}", std::process::id()));
        let (ui_path, ctl_path) = (dir.join("ui"), dir.join("ctl"));
        std::fs::create_dir_all(&dir).unwrap();
        // A daemon that crashed leaves its socket files behind.
        drop(std::os::unix::net::UnixListener::bind(&ui_path).unwrap());
        assert!(ui_path.exists());

        let (tx, rx) = mpsc::channel();
        let (outbox, outbox_rx) = mpsc::channel();
        start_named(&ui_path, &ctl_path, tx.clone(), outbox_rx).unwrap();
        // Only this user may enter the folder.
        assert_eq!(std::fs::metadata(&dir).unwrap().permissions().mode() & 0o777, 0o700);
        // A second daemon cannot take the same sockets, and leaves the first's alone.
        assert!(start_named(&ui_path, &ctl_path, tx, mpsc::channel().1).is_err());

        let mut ui = UnixStream::connect(&ui_path).unwrap();
        assert!(matches!(next(&rx), Incoming::UiConnected));
        // One UI at a time: a second one is turned away.
        let mut second = UnixStream::connect(&ui_path).unwrap();
        second.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        assert_eq!(second.read(&mut [0u8; 8]).unwrap(), 0, "the second UI should be disconnected");
        let ready = UiMessage::Ready { protocol: PROTOCOL_VERSION, shell: "living-room".into() };
        ui.write_all(format!("{}{}", encode(&ready), encode(&UiMessage::Running)).as_bytes()).unwrap();
        assert!(matches!(next(&rx), Incoming::Ui(UiMessage::Ready { .. })));
        assert!(matches!(next(&rx), Incoming::Ui(UiMessage::Running)));
        outbox.send(DaemonMessage::State { state: SessionState::Home }).unwrap();
        let mut line = String::new();
        io::BufReader::new(&ui).read_line(&mut line).unwrap();
        assert_eq!(line.trim_end(), r#"{"type":"state","state":{"name":"home"}}"#);
        drop(ui);
        assert!(matches!(next(&rx), Incoming::UiDisconnected));

        // A new UI may connect after the first has gone.
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        let third = loop {
            let third = UnixStream::connect(&ui_path).unwrap();
            match rx.recv_timeout(Duration::from_millis(200)) {
                Ok(Incoming::UiConnected) => break third,
                Ok(_) => panic!("expected the new UI"),
                Err(_) => assert!(std::time::Instant::now() < deadline, "no new UI was taken"),
            }
        };
        drop(third);
        assert!(matches!(next(&rx), Incoming::UiDisconnected));

        // Control: two clients one after the other.
        let run_loop = fake_run_loop(rx);
        for _ in 0..2 {
            let mut ctl = CtlClient::connect_to(&ctl_path).unwrap();
            assert!(ctl.request(&CtlRequest::Status).unwrap().ok);
        }
        drop(outbox);
        assert!(matches!(CtlClient::connect_to(&dir.join("none")), Err(CtlError::NotRunning)));
        drop(run_loop);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// The real pipes, on names of their own so a running daemon is not disturbed.
    #[cfg(windows)]
    #[test]
    fn real_pipes_end_to_end() {
        use std::io::BufRead;
        let id = std::process::id();
        let ui_name = format!(r"\\.\pipe\tv-launcher-test-ui-{id}");
        let ctl_name = format!(r"\\.\pipe\tv-launcher-test-ctl-{id}");
        let (tx, rx) = mpsc::channel();
        let (outbox, outbox_rx) = mpsc::channel();
        start_named(&ui_name, &ctl_name, tx.clone(), outbox_rx).unwrap();
        // A second daemon cannot take the same names.
        assert!(start_named(&ui_name, &ctl_name, tx, mpsc::channel().1).is_err());

        // UI: connect, send a line, get a line back while nothing is read the other way.
        let mut ui = std::fs::OpenOptions::new().read(true).write(true).open(&ui_name).unwrap();
        assert!(matches!(next(&rx), Incoming::UiConnected));
        // One UI at a time.
        assert!(std::fs::OpenOptions::new().read(true).write(true).open(&ui_name).is_err());
        let ready = UiMessage::Ready { protocol: PROTOCOL_VERSION, shell: "living-room".into() };
        ui.write_all(format!("{}{}", encode(&ready), encode(&UiMessage::Running)).as_bytes()).unwrap();
        assert!(matches!(next(&rx), Incoming::Ui(UiMessage::Ready { .. })));
        assert!(matches!(next(&rx), Incoming::Ui(UiMessage::Running)));
        outbox.send(DaemonMessage::State { state: SessionState::Home }).unwrap();
        let mut line = String::new();
        io::BufReader::new(&ui).read_line(&mut line).unwrap();
        assert_eq!(line.trim_end(), r#"{"type":"state","state":{"name":"home"}}"#);
        drop(ui);
        assert!(matches!(next(&rx), Incoming::UiDisconnected));

        // The UI pipe takes a new UI after the first has gone.
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        let second = loop {
            match std::fs::OpenOptions::new().read(true).write(true).open(&ui_name) {
                Ok(pipe) => break pipe,
                Err(_) if std::time::Instant::now() < deadline => std::thread::sleep(Duration::from_millis(20)),
                Err(e) => panic!("second UI could not connect: {e}"),
            }
        };
        assert!(matches!(next(&rx), Incoming::UiConnected));
        drop(second);
        assert!(matches!(next(&rx), Incoming::UiDisconnected));

        // Control: two clients one after the other.
        let run_loop = fake_run_loop(rx);
        for _ in 0..2 {
            let mut ctl = CtlClient::connect_to(&ctl_name).unwrap();
            assert!(ctl.request(&CtlRequest::Status).unwrap().ok);
        }
        drop(outbox);
        assert!(matches!(CtlClient::connect_to(r"\\.\pipe\tv-launcher-test-none"), Err(CtlError::NotRunning)));
        drop(run_loop);
    }
}
