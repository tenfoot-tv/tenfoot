//! A short-lived connection on one private adapter. No file or process commands.
//! The page (`assets/phone.html`) asks twice a second what the TV shows: the
//! open text field and what is playing. A password is never sent to it.
use crate::ipc::Incoming;
use crate::platform::HandInput;
use launcher_core::buttons::vk;
use launcher_core::protocol::{Action, MediaRequest, NowPlaying, PhoneField, PhoneKey};
use std::io::{self, Read, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const PAGE: &str = include_str!("../../assets/phone.html");
/// Connections answered at the same time; more are closed at once.
const BUSY: usize = 12;
const FONTS: [(&str, &[u8]); 3] = [
    ("lexend.ttf", include_bytes!("../../../../launcher/slint/ui/fonts/lexend-450.ttf")),
    ("atkinson.ttf", include_bytes!("../../../../launcher/slint/ui/fonts/atkinson-450.ttf")),
    ("atkinson-bold.ttf", include_bytes!("../../../../launcher/slint/ui/fonts/atkinson-650.ttf")),
];
const IDLE: Duration = Duration::from_secs(600);
/// How long a connection waits for its next message. The page asks twice a
/// second, so one connection carries a whole drag of the pointer.
const NEXT: Duration = Duration::from_secs(5);
/// The furthest one message moves the pointer or the page.
const REACH: i32 = 4000;

/// What the page asks about one app (its ID) or a new website.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AppChange {
    Open(String),
    Earlier(String),
    Later(String),
    Hide(String),
    Show(String),
    Site { url: String, name: String },
}

/// The apps as the page lists them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Shelf {
    pub rows: Vec<PhoneRow>,
    pub hidden: Vec<PhoneApp>,
    /// Changes need the settings code, so they are made on the TV.
    pub locked: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PhoneRow {
    pub title: String,
    /// The TV orders this row itself.
    pub most_used: bool,
    pub apps: Vec<PhoneApp>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PhoneApp {
    pub id: String,
    pub name: String,
    pub icon: Option<PathBuf>,
}

impl PhoneApp {
    /// The picture's name in the page's addresses: new when the file is.
    fn picture(&self) -> Option<String> {
        let file = self.icon.as_ref()?;
        let changed = file.metadata().and_then(|m| m.modified()).ok()?.duration_since(UNIX_EPOCH).ok()?;
        Some(format!("app-{}-{}", self.id, changed.as_millis()))
    }

    fn json(&self) -> serde_json::Value {
        serde_json::json!({ "id": self.id, "name": self.name, "icon": self.picture() })
    }
}

impl Shelf {
    fn json(&self) -> String {
        let list = |apps: &[PhoneApp]| apps.iter().map(PhoneApp::json).collect::<Vec<_>>();
        let rows: Vec<_> = self
            .rows
            .iter()
            .map(|r| serde_json::json!({ "title": r.title, "mostUsed": r.most_used, "apps": list(&r.apps) }))
            .collect();
        serde_json::json!({ "rows": rows, "hidden": list(&self.hidden), "locked": self.locked }).to_string()
    }

    /// The file of a picture the page was told about.
    fn file(&self, picture: &str) -> Option<PathBuf> {
        let mut apps = self.rows.iter().flat_map(|r| &r.apps).chain(&self.hidden);
        apps.find(|a| a.picture().as_deref() == Some(picture))?.icon.clone()
    }
}

pub(super) struct Remote {
    events: Receiver<Event>,
    stop: Sender<()>,
    view: Arc<Mutex<View>>,
}
impl Drop for Remote {
    fn drop(&mut self) {
        let _ = self.stop.send(());
    }
}

pub(super) enum Event {
    Button(Action),
    /// The open field's whole text.
    Text(String),
    Key(PhoneKey),
    Media(MediaRequest),
    /// The pointer, its click and its wheel; letters and keys for an app.
    Hand(HandInput),
    App(AppChange),
    Locked,
    End,
}

/// What the page shows of the TV.
#[derive(Default)]
struct View {
    field: Option<PhoneField>,
    song: Option<NowPlaying>,
    /// The name of the app that plays.
    app: Option<String>,
    /// The app in front of Tenfoot, by name.
    front: Option<String>,
    shelf: Shelf,
    /// Counts the changes to `shelf`: the page asks for it again then.
    shelves: u32,
    /// The last answer to the page, and which one it is.
    said: (u32, String),
    /// The colours and corners of the TV's home screen (`phone_look`).
    look: String,
}

impl View {
    /// The cover's name in the page's addresses: new for each picture.
    fn cover(&self) -> Option<&str> {
        std::path::Path::new(self.song.as_ref()?.art.as_ref()?).file_name()?.to_str()
    }

    fn json(&self, now: u64) -> String {
        let playing = self.song.as_ref().map(|s| {
            let since = if s.playing { s.position_at.map_or(0, |at| now.saturating_sub(at)) } else { 0 };
            serde_json::json!({
                "title": s.title, "artist": s.artist, "app": self.app, "art": self.cover(), "playing": s.playing,
                "canPlayPause": s.can_play_pause, "canNext": s.can_next, "canPrevious": s.can_previous,
                "canSeek": s.can_seek, "duration": s.duration_ms,
                "position": s.position_ms.map(|p| p.saturating_add(since).min(s.duration_ms.unwrap_or(u64::MAX))),
            })
        });
        serde_json::json!({
            "field": self.field, "playing": playing, "front": self.front, "apps": self.shelves, "look": self.look,
            "said": { "n": self.said.0, "text": self.said.1 },
        })
        .to_string()
    }
}

fn unix_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
}

/// The page for one session: its own addresses, this PC's name and the TV's look.
fn page(code: &str, name: &str, look: &str) -> String {
    let name = name.replace('&', "&amp;").replace('<', "&lt;");
    PAGE.replace("{base}", &format!("/{code}")).replace("{name}", &name).replace("{look}", look)
}

fn same_network(ip: Ipv4Addr, peer: Ipv4Addr, prefix: u8) -> bool {
    ip.is_private()
        && peer.is_private()
        && (1..=32).contains(&prefix)
        && (u32::from(ip) ^ u32::from(peer)) >> (32 - prefix) == 0
}

/// `dx,dy`: whole numbers within [`REACH`].
fn two(text: &str) -> Option<(i32, i32)> {
    let (dx, dy) = text.split_once(',')?;
    let far = |n: &str| n.parse().ok().filter(|n| (-REACH..=REACH).contains(n));
    Some((far(dx)?, far(dy)?))
}

/// A line of text from the page: no control characters.
fn line(text: &str) -> Option<String> {
    (text.len() <= 512 && !text.chars().any(char::is_control)).then(|| text.into())
}

fn app_change(body: &str) -> Option<AppChange> {
    let (what, rest) = body.split_once(':')?;
    if what == "site" {
        // An address has no spaces; the rest is the name.
        let (url, name) = rest.split_once(' ').unwrap_or((rest, ""));
        return Some(AppChange::Site { url: line(url)?, name: line(name.trim())? });
    }
    let id = launcher_core::apps::is_valid_id(rest).then(|| rest.to_string());
    match what {
        "open" => id.map(AppChange::Open),
        "earlier" => id.map(AppChange::Earlier),
        "later" => id.map(AppChange::Later),
        "hide" => id.map(AppChange::Hide),
        "show" => id.map(AppChange::Show),
        _ => None,
    }
}

fn command(body: &str) -> Option<Event> {
    let action = match body {
        "up" => Action::Up,
        "down" => Action::Down,
        "left" => Action::Left,
        "right" => Action::Right,
        "ok" => Action::Ok,
        "back" => Action::Back,
        "home" => Action::Home,
        "menu" => Action::Menu,
        "louder" => Action::VolumeUp,
        "quieter" => Action::VolumeDown,
        "mute" => Action::Mute,
        "click" => return Some(Event::Hand(HandInput::Click)),
        "enter" => return Some(Event::Hand(HandInput::Key(vk::ENTER))),
        "erase" => return Some(Event::Hand(HandInput::Key(vk::BACKSPACE))),
        "type" => return Some(Event::Key(PhoneKey::Type)),
        "done" => return Some(Event::Key(PhoneKey::Done)),
        "playpause" => return Some(Event::Media(MediaRequest::PlayPause)),
        "next" => return Some(Event::Media(MediaRequest::Next)),
        "previous" => return Some(Event::Media(MediaRequest::Previous)),
        "bye" => return Some(Event::End),
        _ => {
            if let Some(ms) = body.strip_prefix("seek:") {
                return ms.parse().ok().map(|ms| Event::Media(MediaRequest::Seek { ms }));
            }
            if let Some(by) = body.strip_prefix("move:") {
                return two(by).map(|(dx, dy)| Event::Hand(HandInput::Move { dx, dy }));
            }
            if let Some(by) = body.strip_prefix("scroll:") {
                return two(by).map(|(dx, dy)| Event::Hand(HandInput::Scroll { dx, dy }));
            }
            if let Some(text) = body.strip_prefix("write:") {
                return line(text).filter(|t| !t.is_empty()).map(|t| Event::Hand(HandInput::Text(t)));
            }
            if let Some(text) = body.strip_prefix("text:") {
                return line(text).map(Event::Text);
            }
            return app_change(body).map(Event::App);
        }
    };
    Some(Event::Button(action))
}

fn reply(stream: &mut TcpStream, status: &str, kind: &str, keep: &str, body: &[u8]) -> io::Result<()> {
    // One write for the whole answer: the next message never waits for the rest of it.
    let mut answer = Vec::with_capacity(body.len() + 512);
    let refused = if status.starts_with('4') { "Connection: close\r\n" } else { "" };
    write!(
        answer,
        "HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nCache-Control: {keep}\r\nReferrer-Policy: no-referrer\r\nX-Frame-Options: DENY\r\nX-Content-Type-Options: nosniff\r\nContent-Security-Policy: default-src 'none'; style-src 'unsafe-inline'; script-src 'unsafe-inline'; font-src 'self'; img-src 'self' data:; connect-src 'self'; base-uri 'none'; form-action 'none'\r\nContent-Length: {}\r\n{refused}\r\n",
        body.len()
    )?;
    answer.extend_from_slice(body);
    stream.write_all(&answer)
}

fn answer(stream: &mut TcpStream, status: &str, body: &str) -> io::Result<()> {
    reply(stream, status, "text/html; charset=utf-8", "no-store", body.as_bytes())
}

/// A part of the page: what the TV shows, a font or the cover.
fn part(stream: &mut TcpStream, name: &str, view: &Mutex<View>) -> io::Result<()> {
    if name == "state" {
        let json = view.lock().unwrap_or_else(PoisonError::into_inner).json(unix_ms());
        return reply(stream, "200 OK", "application/json", "no-store", json.as_bytes());
    }
    if name == "apps" {
        let json = view.lock().unwrap_or_else(PoisonError::into_inner).shelf.json();
        return reply(stream, "200 OK", "application/json", "no-store", json.as_bytes());
    }
    if name.starts_with("app-") {
        let file = view.lock().unwrap_or_else(PoisonError::into_inner).shelf.file(name);
        let kind = match file.as_ref().and_then(|f| f.extension()).and_then(|e| e.to_str()) {
            Some("svg") => "image/svg+xml",
            _ => "image/png",
        };
        return match file.and_then(|f| std::fs::read(f).ok()) {
            Some(picture) => reply(stream, "200 OK", kind, "private, max-age=3600", &picture),
            None => answer(stream, "404 Not Found", ""),
        };
    }
    if let Some((_, font)) = FONTS.iter().find(|(font, _)| *font == name) {
        return reply(stream, "200 OK", "font/ttf", "private, max-age=3600", font);
    }
    // Only the cover shown now, by the name the page was given.
    let file = {
        let view = view.lock().unwrap_or_else(PoisonError::into_inner);
        (view.cover() == Some(name)).then(|| view.song.as_ref().and_then(|s| s.art.clone())).flatten()
    };
    match file.and_then(|f| std::fs::read(f).ok()) {
        Some(jpeg) => reply(stream, "200 OK", "image/jpeg", "private, max-age=3600", &jpeg),
        None => answer(stream, "404 Not Found", ""),
    }
}

#[derive(Debug, PartialEq)]
enum Request {
    Page,
    Part(String),
    Command(usize),
}

fn authorize(headers: &str, host: &str, code: &str) -> Option<Request> {
    let mut lines = headers.lines();
    let first = lines.next()?;
    let header = |key: &str| {
        let mut values = lines
            .clone()
            .filter_map(|s| s.split_once(':'))
            .filter(|(k, _)| k.eq_ignore_ascii_case(key))
            .map(|(_, v)| v.trim());
        let value = values.next()?;
        values.next().is_none().then_some(value)
    };
    if header("Host")? != host
        || lines.clone().any(|s| s.split_once(':').is_some_and(|(k, _)| k.eq_ignore_ascii_case("Transfer-Encoding")))
    {
        return None;
    }
    if first == format!("GET /{code} HTTP/1.1") {
        return Some(Request::Page);
    }
    let part = first.strip_prefix(&format!("GET /{code}/")).and_then(|s| s.strip_suffix(" HTTP/1.1"));
    if let Some(part) = part {
        return Some(Request::Part(part.into()));
    }
    if first != format!("POST /{code} HTTP/1.1")
        || header("Origin")? != format!("http://{host}")
        || header("X-Tenfoot")? != code
    {
        return None;
    }
    let len = header("Content-Length")?.parse().ok()?;
    (1..=517).contains(&len).then_some(Request::Command(len))
}

// Count rejected pairing attempts, not a phone checking for a site icon,
// a lost connection, or a busy command queue. Only a new session resets it.
#[derive(Default)]
struct Pairing {
    failures: u8,
}

impl Pairing {
    fn locked(&self) -> bool {
        self.failures >= 5
    }

    fn check(&mut self, headers: &str, host: &str, code: &str) -> Option<Request> {
        if self.locked() {
            return None;
        }
        let request = authorize(headers, host, code);
        let icon = ["GET /favicon.ico ", "GET /apple-touch-icon"].iter().any(|i| headers.starts_with(i));
        if request.is_none() && !icon {
            self.failures += 1;
        }
        request
    }
}

/// What one message was.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Heard {
    /// The page was opened, or something was pressed.
    Press,
    /// The page looked at the TV.
    Look,
    /// Nothing to go on with: the connection ends.
    Refused,
}

fn request(
    stream: &mut TcpStream,
    host: &str,
    code: &str,
    events: &mpsc::SyncSender<Event>,
    pairing: &Mutex<Pairing>,
    view: &Mutex<View>,
) -> io::Result<Heard> {
    let mut data = [0; 4096];
    let end = Instant::now() + Duration::from_secs(2);
    // Windows accepted sockets can inherit the listener's nonblocking mode.
    // Only this worker waits for the phone, bounded by the request deadline.
    stream.set_nonblocking(false)?;
    stream.set_write_timeout(Some(Duration::from_secs(1)))?;
    let mut count = 0;
    loop {
        stream.set_read_timeout(Some(end.saturating_duration_since(Instant::now())))?;
        let n = stream.read(&mut data[count..])?;
        if n == 0 {
            return Ok(Heard::Refused);
        }
        count += n;
        let Some(at) = data[..count].windows(4).position(|w| w == b"\r\n\r\n") else { continue };
        let Ok(headers) = std::str::from_utf8(&data[..at]) else { return Ok(Heard::Refused) };
        let asked = pairing.lock().unwrap_or_else(PoisonError::into_inner).check(headers, host, code);
        let len = match asked {
            Some(Request::Page) => {
                let name = std::env::var("COMPUTERNAME").unwrap_or_else(|_| "Tenfoot".into());
                let look = view.lock().unwrap_or_else(PoisonError::into_inner).look.clone();
                answer(stream, "200 OK", &page(code, &name, &look))?;
                return Ok(Heard::Press);
            }
            Some(Request::Part(name)) => {
                part(stream, &name, view)?;
                return Ok(Heard::Look);
            }
            Some(Request::Command(len)) => len,
            None => {
                answer(stream, "403 Forbidden", "Check the code on the TV.")?;
                return Ok(Heard::Refused);
            }
        };
        if count < at + 4 + len {
            continue;
        }
        let Some(event) = std::str::from_utf8(&data[at + 4..at + 4 + len]).ok().and_then(command) else {
            return Ok(Heard::Refused);
        };
        let sent = events.try_send(event).is_ok();
        answer(stream, if sent { "204 No Content" } else { "503 Busy" }, "")?;
        return Ok(if sent { Heard::Press } else { Heard::Look });
    }
}

impl Remote {
    pub(super) fn show_field(&self, field: Option<PhoneField>) {
        self.view.lock().unwrap_or_else(PoisonError::into_inner).field = field;
    }

    pub(super) fn show_song(&self, song: Option<NowPlaying>, app: Option<String>) {
        let mut view = self.view.lock().unwrap_or_else(PoisonError::into_inner);
        view.song = song;
        view.app = app;
    }

    pub(super) fn show_front(&self, front: Option<String>) {
        self.view.lock().unwrap_or_else(PoisonError::into_inner).front = front;
    }

    pub(super) fn show_apps(&self, shelf: Shelf) {
        let mut view = self.view.lock().unwrap_or_else(PoisonError::into_inner);
        view.shelf = shelf;
        view.shelves += 1;
    }

    pub(super) fn show_look(&self, look: String) {
        self.view.lock().unwrap_or_else(PoisonError::into_inner).look = look;
    }

    /// One sentence for the page: what became of its last change.
    pub(super) fn say(&self, text: String) {
        let mut view = self.view.lock().unwrap_or_else(PoisonError::into_inner);
        view.said = (view.said.0 + 1, text);
    }

    pub(super) fn poll(&self) -> Option<Event> {
        match self.events.try_recv() {
            Ok(e) => Some(e),
            Err(mpsc::TryRecvError::Empty) => None,
            Err(_) => Some(Event::End),
        }
    }

    /// `wake` tells the run loop at once that something was pressed.
    pub(super) fn start(
        ip: Ipv4Addr,
        prefix: u8,
        code: String,
        wake: Option<Sender<Incoming>>,
    ) -> io::Result<(Self, String)> {
        if std::env::var_os("TV_LAUNCHER_LAPTOP_TEST").is_some() || !same_network(ip, ip, prefix) {
            return Err(io::Error::other("Phone remote disabled"));
        }
        Self::serve(ip, code, wake, move |peer| same_network(ip, peer, prefix))
    }

    fn serve(
        ip: Ipv4Addr,
        code: String,
        wake: Option<Sender<Incoming>>,
        near: impl Fn(Ipv4Addr) -> bool + Send + 'static,
    ) -> io::Result<(Self, String)> {
        let listener = TcpListener::bind((ip, 0))?;
        listener.set_nonblocking(true)?;
        let host = listener.local_addr()?.to_string();
        let url = format!("http://{host}/{code}");
        let (events_tx, events) = mpsc::sync_channel(32);
        let (stop, stopped) = mpsc::channel();
        let view = Arc::new(Mutex::new(View::default()));
        let shown = view.clone();
        std::thread::Builder::new().name("phone".into()).spawn(move || {
            let active = Mutex::new(Instant::now());
            let pairing = Mutex::new(Pairing::default());
            let idle = || active.lock().unwrap_or_else(PoisonError::into_inner).elapsed() >= IDLE;
            let locked = || pairing.lock().unwrap_or_else(PoisonError::into_inner).locked();
            let open = std::sync::atomic::AtomicUsize::new(0);
            let ended = std::sync::atomic::AtomicBool::new(false);
            let serve = |mut stream: TcpStream, wake: Option<Sender<Incoming>>| {
                let _ = stream.set_nodelay(true);
                loop {
                    let heard = request(&mut stream, &host, &code, &events_tx, &pairing, &shown);
                    let heard = heard.unwrap_or(Heard::Refused);
                    let pressed = heard == Heard::Press;
                    if pressed {
                        *active.lock().unwrap_or_else(PoisonError::into_inner) = Instant::now();
                    } else if locked() {
                        let _ = events_tx.try_send(Event::Locked);
                    }
                    if let Some(wake) = wake.as_ref().filter(|_| pressed || locked()) {
                        let _ = wake.send(Incoming::Phone);
                    }
                    let more = heard != Heard::Refused
                        && !ended.load(Ordering::Acquire)
                        && stream.set_read_timeout(Some(NEXT)).is_ok()
                        && stream.peek(&mut [0]).is_ok_and(|n| n > 0);
                    if !more || ended.load(Ordering::Acquire) {
                        break;
                    }
                }
                drop(stream);
                open.fetch_sub(1, Ordering::AcqRel);
            };
            // Browsers open spare connections and leave them silent: each has its
            // own short-lived thread, so a press never waits for one of them.
            std::thread::scope(|threads| {
                while !idle() && !locked() && stopped.try_recv().is_err() {
                    match listener.accept() {
                        Ok((stream, std::net::SocketAddr::V4(peer))) if near(*peer.ip()) => {
                            if open.load(Ordering::Acquire) < BUSY {
                                open.fetch_add(1, Ordering::AcqRel);
                                let wake = wake.clone();
                                let serve = &serve;
                                threads.spawn(move || serve(stream, wake));
                            }
                        }
                        Ok(_) => {}
                        Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                            if stopped.recv_timeout(Duration::from_millis(60)).is_ok() {
                                break;
                            }
                        }
                        Err(_) => break,
                    }
                }
                ended.store(true, Ordering::Release);
            });
        })?;
        Ok((Self { events, stop, view }, url))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn five_wrong_codes_end_pairing_until_restarted() {
        let host = "192.168.1.20:49155";
        let page = |code: &str| format!("GET /{code} HTTP/1.1\r\nHost: {host}");
        let mut p = Pairing::default();
        for guess in ["0000", "0001", "0002", "0003", "0004"] {
            assert_eq!(p.check(&page("favicon.ico"), host, "0341"), None);
            assert!(!p.locked());
            assert_eq!(p.check(&page(guess), host, "0341"), None);
        }
        assert!(p.locked());
        assert_eq!(p.check(&page("0341"), host, "0341"), None);
        assert_eq!(Pairing::default().check(&page("0341"), host, "0341"), Some(Request::Page));
    }

    #[test]
    fn every_request_needs_a_code_and_commands_are_same_origin() {
        let host = "192.168.1.20:49155";
        let page = format!("GET /0341 HTTP/1.1\r\nHost: {host}");
        let post = format!(
            "POST /0341 HTTP/1.1\r\nHost: {host}\r\nOrigin: http://{host}\r\nX-Tenfoot: 0341\r\nContent-Length: 2"
        );
        assert_eq!(authorize(&page, host, "0341"), Some(Request::Page));
        assert_eq!(authorize(&post, host, "0341"), Some(Request::Command(2)));
        assert_eq!(authorize(&page, host, "9999"), None);
        assert_eq!(authorize(&post.replace("Tenfoot: 0341", "Tenfoot: 9999"), host, "0341"), None);
        assert_eq!(authorize(&post.replace("http://", "http://other."), host, "0341"), None);
        assert_eq!(authorize(&post.replace("Length: 2", "Length: 518"), host, "0341"), None);
    }

    /// One request over a real socket: the whole answer, and what the daemon hears.
    fn ask(view: &Mutex<View>, line: &str, body: &str) -> (Vec<u8>, Option<Event>) {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("a port");
        let host = listener.local_addr().expect("an address").to_string();
        let mut phone = TcpStream::connect(&host).expect("connected");
        write!(phone, "{line} HTTP/1.1\r\nHost: {host}\r\nOrigin: http://{host}\r\nX-Tenfoot: 0341\r\nContent-Length: {}\r\n\r\n{body}", body.len())
            .expect("sent");
        let (tx, rx) = mpsc::sync_channel(4);
        let (mut stream, _) = listener.accept().expect("accepted");
        let _ = request(&mut stream, &host, "0341", &tx, &Mutex::default(), view);
        drop(stream);
        let mut answer = Vec::new();
        phone.read_to_end(&mut answer).expect("an answer");
        (answer, rx.try_recv().ok())
    }

    #[test]
    fn the_page_gets_its_own_addresses_and_the_pcs_name() {
        let html = page("0341", "Den <TV> & co", "--bg:#621824;");
        assert!(html.contains("<html lang=\"en\" style=\"--bg:#621824;\">"));
        assert!(html.contains("<h1>Den &lt;TV> &amp; co</h1>"));
        assert!(html.contains("url(\"/0341/lexend.ttf\")") && html.contains("const base='/0341'"));
        assert!(!html.contains("{base}") && !html.contains("{name}") && !html.contains("{look}"));
        for (font, bytes) in FONTS {
            assert!(html.contains(&format!("/0341/{font}")), "{font}");
            let (answer, _) = ask(&Mutex::default(), &format!("GET /0341/{font}"), "");
            assert!(answer.starts_with(b"HTTP/1.1 200 OK") && answer.ends_with(bytes), "{font}");
        }
    }

    #[test]
    fn the_page_sees_the_open_field_and_the_song_but_no_other_file() {
        let dir = std::env::temp_dir().join(format!("tenfoot-phone-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("a folder");
        std::fs::write(dir.join("art-7.jpg"), b"cover").expect("a cover");
        std::fs::write(dir.join("art-8.jpg"), b"other").expect("another file");
        let view = Mutex::new(View {
            field: Some(PhoneField {
                key: "name".into(),
                title: "Name of the row".into(),
                text: "Mov".into(),
                secret: false,
            }),
            song: Some(NowPlaying {
                title: Some("Slow Season".into()),
                art: Some(dir.join("art-7.jpg").display().to_string()),
                playing: true,
                position_ms: Some(5_000),
                position_at: Some(1_000),
                duration_ms: Some(9_000),
                ..NowPlaying::default()
            }),
            app: Some("Spotify".into()),
            look: "--bg:#621824;".into(),
            ..View::default()
        });
        let read =
            |now| -> serde_json::Value { serde_json::from_str(&view.lock().expect("a view").json(now)).expect("JSON") };
        assert_eq!(read(3_000)["playing"]["position"], 7_000, "counted on while it plays");
        assert_eq!(read(90_000)["playing"]["position"], 9_000, "never past the end");
        assert_eq!(read(0)["field"]["text"], "Mov");
        assert_eq!(read(0)["playing"]["app"], "Spotify");
        assert_eq!(read(0)["look"], "--bg:#621824;");
        assert_eq!(read(0)["playing"]["art"], "art-7.jpg", "a name, not a path on the PC");
        assert!(ask(&view, "GET /0341/state", "").0.starts_with(b"HTTP/1.1 200 OK"));
        assert!(ask(&view, "GET /0341/art-7.jpg", "").0.ends_with(b"cover"));
        for other in ["art-8.jpg", "../art-7.jpg", "", "state/"] {
            assert!(ask(&view, &format!("GET /0341/{other}"), "").0.starts_with(b"HTTP/1.1 404"), "{other}");
        }
        assert!(ask(&view, "GET /0342/state", "").0.starts_with(b"HTTP/1.1 403"));
        let empty: serde_json::Value = serde_json::from_str(&View::default().json(0)).expect("JSON");
        assert_eq!((&empty["field"], &empty["playing"]), (&serde_json::Value::Null, &serde_json::Value::Null));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn the_page_sees_app_names_and_pictures_but_no_path() {
        let dir = std::env::temp_dir().join(format!("tenfoot-phone-apps-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("a folder");
        std::fs::write(dir.join("tv.svg"), b"<svg/>").expect("a picture");
        let app = |id: &str, icon: Option<&str>| PhoneApp {
            id: id.into(),
            name: id.to_uppercase(),
            icon: icon.map(|f| dir.join(f)),
        };
        let row = PhoneRow { title: "Watch".into(), most_used: false, apps: vec![app("tube", Some("tv.svg"))] };
        let shelf = Shelf { rows: vec![row], hidden: vec![app("kodi", Some("gone.png"))], locked: false };
        let view = Mutex::new(View { shelf, ..View::default() });
        let (answer, _) = ask(&view, "GET /0341/apps", "");
        let answer = String::from_utf8(answer).expect("text");
        let json: serde_json::Value =
            serde_json::from_str(answer.split("\r\n\r\n").nth(1).expect("a body")).expect("JSON");
        assert!(!answer.contains(&*dir.file_name().expect("a name").to_string_lossy()), "no path: {answer}");
        assert_eq!(json["hidden"][0], serde_json::json!({ "id": "kodi", "name": "KODI", "icon": null }));
        let picture = json["rows"][0]["apps"][0]["icon"].as_str().expect("a picture");
        let (answer, _) = ask(&view, &format!("GET /0341/{picture}"), "");
        assert!(answer.ends_with(b"<svg/>") && String::from_utf8_lossy(&answer).contains("image/svg+xml"));
        for other in ["app-kodi-1", "app-tube", "app-", "app-../tv.svg"] {
            assert!(ask(&view, &format!("GET /0341/{other}"), "").0.starts_with(b"HTTP/1.1 404"), "{other}");
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn apps_websites_and_letters_are_read_whole_or_not_at_all() {
        let change = |body: &str| if let Some(Event::App(change)) = command(body) { Some(change) } else { None };
        assert_eq!(change("open:kodi"), Some(AppChange::Open("kodi".into())));
        assert_eq!(change("earlier:kodi"), Some(AppChange::Earlier("kodi".into())));
        let site = |url: &str, name: &str| Some(AppChange::Site { url: url.into(), name: name.into() });
        assert_eq!(change("site:example.com My news"), site("example.com", "My news"));
        assert_eq!(change("site:example.com"), site("example.com", ""));
        for wrong in ["open:", "open:../config", "open:Kodi", "delete:kodi", "site:a\nb", "kodi"] {
            assert!(command(wrong).is_none(), "{wrong:?}");
        }
        assert!(matches!(command("write:Zoë: 5"), Some(Event::Hand(HandInput::Text(t))) if t == "Zoë: 5"));
        assert!(command("write:").is_none() && command("write:a\u{8}").is_none());
        assert!(matches!(command("erase"), Some(Event::Hand(HandInput::Key(vk::BACKSPACE)))));
    }

    /// Browsers keep spare connections open without a word on them.
    #[test]
    fn a_silent_connection_never_delays_a_press() {
        let (wake, woken) = mpsc::channel();
        let (remote, url) = Remote::serve(Ipv4Addr::LOCALHOST, "0341".into(), Some(wake), |_| true).expect("started");
        let host = url.trim_start_matches("http://").trim_end_matches("/0341").to_string();
        let silent: Vec<_> = (0..4).map(|_| TcpStream::connect(&host).expect("connected")).collect();
        let since = Instant::now();
        let mut phone = TcpStream::connect(&host).expect("connected");
        write!(phone, "POST /0341 HTTP/1.1\r\nHost: {host}\r\nOrigin: http://{host}\r\nX-Tenfoot: 0341\r\nContent-Length: 2\r\n\r\nok")
            .expect("sent");
        assert!(matches!(woken.recv_timeout(Duration::from_secs(5)), Ok(Incoming::Phone)));
        assert!(since.elapsed() < Duration::from_millis(1500), "{:?}", since.elapsed());
        assert!(matches!(remote.poll(), Some(Event::Button(Action::Ok))));
        drop(silent);
    }

    #[test]
    fn a_press_reaches_the_daemon_and_an_iphone_icon_is_no_wrong_code() {
        let (answer, event) = ask(&Mutex::default(), "POST /0341", "menu");
        assert!(answer.starts_with(b"HTTP/1.1 204"));
        assert!(matches!(event, Some(Event::Button(Action::Menu))));
        let mut p = Pairing::default();
        for _ in 0..6 {
            p.check("GET /apple-touch-icon-precomposed.png HTTP/1.1\r\nHost: a", "a", "0341");
        }
        assert!(!p.locked());
    }

    #[test]
    fn private_subnet_and_limited_commands() {
        let here = Ipv4Addr::new(192, 168, 0, 1);
        assert!(same_network(here, Ipv4Addr::new(192, 168, 0, 3), 24));
        assert!(!same_network(here, Ipv4Addr::new(192, 168, 1, 3), 24));
        assert!(!same_network(here, Ipv4Addr::LOCALHOST, 24));
        assert!(matches!(command("home"), Some(Event::Button(Action::Home))));
        assert!(matches!(command("text:Hello"), Some(Event::Text(_))));
        assert!(matches!(command("text:"), Some(Event::Text(t)) if t.is_empty()), "Clear empties the field");
        assert!(command("text:\n").is_none());
        assert!(matches!(command("menu"), Some(Event::Button(Action::Menu))));
        assert!(matches!(command("type"), Some(Event::Key(PhoneKey::Type))));
        assert!(matches!(command("done"), Some(Event::Key(PhoneKey::Done))));
        assert!(matches!(command("playpause"), Some(Event::Media(MediaRequest::PlayPause))));
        assert!(matches!(command("seek:90000"), Some(Event::Media(MediaRequest::Seek { ms: 90_000 }))));
        assert!(command("seek:-1").is_none());
        assert!(command("seek:").is_none());
        assert!(command("shutdown").is_none());
        assert!(matches!(command("louder"), Some(Event::Button(Action::VolumeUp))));
    }

    #[test]
    fn the_pointer_takes_two_whole_numbers_within_reach() {
        let hand = |body: &str| if let Some(Event::Hand(input)) = command(body) { Some(input) } else { None };
        assert_eq!(hand("move:12,-3"), Some(HandInput::Move { dx: 12, dy: -3 }));
        assert_eq!(hand("scroll:0,120"), Some(HandInput::Scroll { dx: 0, dy: 120 }));
        assert_eq!(hand("click"), Some(HandInput::Click));
        for wrong in ["move:", "move:1", "move:1,", "move:1,2,3", "move:1.5,2", "move:4001,0", "scroll:0,-99999"] {
            assert_eq!(hand(wrong), None, "{wrong}");
        }
    }

    /// A drag of the pointer is many small messages: they share one connection.
    #[test]
    fn one_connection_carries_many_messages_until_the_remote_ends() {
        let (remote, url) = Remote::serve(Ipv4Addr::LOCALHOST, "0341".into(), None, |_| true).expect("started");
        let host = url.trim_start_matches("http://").trim_end_matches("/0341").to_string();
        let mut phone = TcpStream::connect(&host).expect("connected");
        phone.set_read_timeout(Some(Duration::from_secs(5))).expect("a limit");
        let mut say = |body: &str| {
            let head = format!("POST /0341 HTTP/1.1\r\nHost: {host}\r\nOrigin: http://{host}\r\nX-Tenfoot: 0341");
            // A remote that is off may have closed the connection: then there is no answer.
            let _ = phone.write_all(format!("{head}\r\nContent-Length: {}\r\n\r\n{body}", body.len()).as_bytes());
            let mut answer = Vec::new();
            let mut byte = [0];
            while !answer.ends_with(b"\r\n\r\n") && phone.read(&mut byte).is_ok_and(|n| n == 1) {
                answer.push(byte[0]);
            }
            String::from_utf8(answer).expect("text")
        };
        for n in 1..=20 {
            assert!(say(&format!("move:{n},0")).starts_with("HTTP/1.1 204"), "message {n}");
            assert!(matches!(remote.poll(), Some(Event::Hand(HandInput::Move { dx, .. })) if dx == n));
        }
        drop(remote);
        std::thread::sleep(Duration::from_millis(300));
        assert!(!say("click").starts_with("HTTP/1.1 204"), "nothing is taken once the remote is off");
    }
}
