//! The two servers of `ipc/pipe.rs` on Unix sockets: `tv-launcher-ui` and
//! `tv-launcher-ctl` in `$XDG_RUNTIME_DIR/tenfoot/`, a folder only this user
//! can enter (Windows' pipes give the same: the creating user only). The
//! loops, the messages and the rules are the ones in `pipe.rs`.

use std::fs::{self, DirBuilder, File, Permissions};
use std::io::{self, Read, Write};
use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender};
use std::time::Duration;

use launcher_core::protocol::{CTL_PIPE, CtlRequest, CtlResponse, DaemonMessage, UI_PIPE, socket_path};

use super::pipe::{Connection, CtlError, read_answer, serve_ctl, serve_ui};
use super::{Incoming, encode};

/// A UI that takes nothing for this long is gone (a hung one is the
/// watchdog's business; the server must not wait for ever).
const SEND_LIMIT: Duration = Duration::from_secs(5);
/// Wait after a failed accept, so a failure cannot spin.
const RETRY_PAUSE: Duration = Duration::from_millis(500);

/// Starts both servers on the standard sockets (`supervisor::Hooks::start_pipes`).
pub fn start(incoming: Sender<Incoming>, outbox: Receiver<DaemonMessage>) -> io::Result<()> {
    let (Some(ui), Some(ctl)) = (socket_path(UI_PIPE), socket_path(CTL_PIPE)) else {
        return Err(io::Error::new(io::ErrorKind::NotFound, "XDG_RUNTIME_DIR is not set; sign in through a session"));
    };
    start_named(&ui, &ctl, incoming, outbox)
}

/// Starts both servers, each on its own thread. When the run loop drops its
/// end of the outbox, the UI server stops.
pub fn start_named(
    ui_path: &Path,
    ctl_path: &Path,
    incoming: Sender<Incoming>,
    from_run_loop: Receiver<DaemonMessage>,
) -> io::Result<()> {
    // The lock, not the socket file, says whether a daemon runs: the system
    // drops it even when the daemon crashes, so a socket file found while
    // holding it is a leftover.
    let lock = lock(ui_path)?;
    let ui = bind(ui_path)?;
    let ctl = bind(ctl_path)?;

    let ctl_incoming = incoming.clone();
    std::thread::Builder::new().name("ipc-ctl".into()).spawn(move || ctl_server(&ctl, &ctl_incoming))?;
    std::thread::Builder::new().name("ipc-ui".into()).spawn(move || ui_server(ui, lock, incoming, from_run_loop))?;
    Ok(())
}

/// Serves the UI on a line that is open already (Android: both ends are in
/// one app, so there is no socket to find and no `launcherctl`).
pub fn serve_stream(ui: UnixStream, incoming: Sender<Incoming>, outbox: Receiver<DaemonMessage>) -> io::Result<()> {
    let mut ui = UiSocket::new(ui)?;
    std::thread::Builder::new().name("ipc-ui".into()).spawn(move || serve_ui(&mut ui, &incoming, &outbox))?;
    Ok(())
}

fn lock(ui_path: &Path) -> io::Result<File> {
    let dir = ui_path.parent().ok_or(io::ErrorKind::InvalidInput)?;
    DirBuilder::new().recursive(true).mode(0o700).create(dir)?;
    fs::set_permissions(dir, Permissions::from_mode(0o700))?;
    let file = File::create(ui_path.with_extension("lock"))?;
    file.try_lock().map_err(|_| io::Error::new(io::ErrorKind::AddrInUse, "launcherd is already running"))?;
    Ok(file)
}

fn bind(path: &Path) -> io::Result<UnixListener> {
    match fs::remove_file(path) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => UnixListener::bind(path),
    }
}

/// One UI at a time: while one is connected, another is disconnected at once.
fn ui_server(listener: UnixListener, lock: File, incoming: Sender<Incoming>, outbox: Receiver<DaemonMessage>) {
    let _lock = lock;
    let busy = Arc::new(AtomicBool::new(false));
    let (accepted, clients) = std::sync::mpsc::channel::<UnixStream>();
    let taken = busy.clone();
    let door = move || {
        loop {
            match listener.accept() {
                Ok((client, _)) => {
                    if taken.swap(true, Ordering::AcqRel) {
                        drop(client);
                    } else if accepted.send(client).is_err() {
                        return;
                    }
                }
                Err(e) => {
                    eprintln!("launcherd: UI socket: {e}");
                    std::thread::sleep(RETRY_PAUSE);
                }
            }
        }
    };
    if let Err(e) = std::thread::Builder::new().name("ipc-ui-door".into()).spawn(door) {
        eprintln!("launcherd: UI socket: {e}");
        return;
    }
    while let Ok(client) = clients.recv() {
        let keep_serving = match UiSocket::new(client) {
            Ok(mut ui) => serve_ui(&mut ui, &incoming, &outbox),
            Err(e) => {
                eprintln!("launcherd: UI socket: {e}");
                true
            }
        };
        busy.store(false, Ordering::Release);
        if !keep_serving {
            return;
        }
    }
}

/// Each `launcherctl` call is served on its own thread.
fn ctl_server(listener: &UnixListener, incoming: &Sender<Incoming>) {
    loop {
        let mut client = match listener.accept() {
            Ok((client, _)) => client,
            Err(e) => {
                eprintln!("launcherd: control socket: {e}");
                std::thread::sleep(RETRY_PAUSE);
                continue;
            }
        };
        let incoming = incoming.clone();
        let spawned =
            std::thread::Builder::new().name("ipc-ctl-client".into()).spawn(move || serve_ctl(&mut client, &incoming));
        if let Err(e) = spawned {
            eprintln!("launcherd: control socket: {e}");
        }
    }
}

struct UiSocket(UnixStream);

impl UiSocket {
    fn new(stream: UnixStream) -> io::Result<UiSocket> {
        stream.set_write_timeout(Some(SEND_LIMIT))?;
        Ok(UiSocket(stream))
    }
}

impl Connection for UiSocket {
    fn poll_read(&mut self, buf: &mut [u8]) -> io::Result<Option<usize>> {
        self.0.set_nonblocking(true)?;
        let read = self.0.read(buf);
        self.0.set_nonblocking(false)?;
        match read {
            Ok(n) => Ok(Some(n)),
            Err(e) if matches!(e.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted) => Ok(None),
            Err(e) => Err(e),
        }
    }

    fn send(&mut self, bytes: &[u8]) -> io::Result<()> {
        self.0.write_all(bytes)
    }
}

/// `launcherctl`'s side of the control socket (blocking, one request at a time).
pub struct CtlClient {
    stream: UnixStream,
}

impl CtlClient {
    pub fn connect() -> Result<CtlClient, CtlError> {
        let path: PathBuf = socket_path(CTL_PIPE).ok_or(CtlError::NotRunning)?;
        CtlClient::connect_to(&path)
    }

    pub fn connect_to(path: &Path) -> Result<CtlClient, CtlError> {
        match UnixStream::connect(path) {
            Ok(stream) => Ok(CtlClient { stream }),
            // No socket, or one a crashed daemon left behind.
            Err(e) if matches!(e.kind(), io::ErrorKind::NotFound | io::ErrorKind::ConnectionRefused) => {
                Err(CtlError::NotRunning)
            }
            Err(e) => Err(CtlError::Io(e)),
        }
    }

    pub fn request(&mut self, request: &CtlRequest) -> Result<CtlResponse, CtlError> {
        self.stream.write_all(encode(request).as_bytes()).map_err(CtlError::Io)?;
        read_answer(&mut self.stream)
    }
}
