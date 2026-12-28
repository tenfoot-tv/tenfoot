//! The phone page, on one private adapter. No file or process commands. Two ways in:
//! a short-lived one with four digits (plain HTTP, any browser), and one for
//! phones allowed before, encrypted (`phone_door.rs`, the Android app).
//! The page (`assets/phone.html`) asks twice a second what the TV shows: the
//! open text field and what is playing. A password is never sent to it.
use super::phone_door::{self, Book, PORTS};
use crate::ipc::Incoming;
use crate::platform::HandInput;
use launcher_core::buttons::vk;
use launcher_core::protocol::{Action, MediaRequest, NowPlaying, PhoneField, PhoneKey};
use rustls::{ServerConfig, ServerConnection, StreamOwned};
use std::cell::Cell;
use std::io::{self, BufRead, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, Sender, SyncSender};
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
/// How long one message, or the start of an encrypted connection, may take.
const WHOLE: Duration = Duration::from_secs(2);
/// How long the TV asks whether a phone may connect by itself.
pub(super) const ASK: Duration = Duration::from_secs(60);
/// An Allow sooner than this after the question appeared is not an answer to
/// it: a click a phone sent just before could still land on the button.
const SETTLE: Duration = Duration::from_millis(500);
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

/// Everything phones reach: the page's view, and the ways in that are open.
pub(super) struct Remote {
    events: Receiver<Event>,
    tell: SyncSender<Event>,
    view: Arc<Mutex<View>>,
    wake: Option<Sender<Incoming>>,
    /// The four digits, while Phone remote is on.
    session: Option<Listening>,
    /// For phones that connect by themselves, and the address it is at.
    door: Option<(Listening, Ipv4Addr, u8)>,
    offer: Arc<Offer>,
}

/// A listener's thread: it ends when this is dropped.
struct Listening {
    stop: Sender<()>,
}
impl Drop for Listening {
    fn drop(&mut self) {
        let _ = self.stop.send(());
    }
}

/// What pairing needs to know of the session with the four digits.
#[derive(Default)]
struct Offer {
    session: Mutex<Option<(String, Arc<Mutex<Pairing>>)>>,
    /// The question on the TV: its number, who waits for the answer, since when.
    asking: Mutex<Option<(u32, Sender<bool>, Instant)>>,
    asked: AtomicU32,
}

impl Offer {
    /// Whether these are the digits on the TV; a wrong guess counts as one on the page does.
    fn code(&self, typed: &str) -> bool {
        let session = held(&self.session);
        let Some((code, pairing)) = &*session else { return false };
        let mut pairing = held(pairing);
        if pairing.locked() {
            return false;
        }
        let right = typed == code;
        if !right {
            pairing.failures += 1;
        }
        right
    }

    /// Asks on the TV: the question's number and the answer, no when there is
    /// none. Nothing while another phone is asking.
    fn ask(&self, name: &str, number: &str, tell: &dyn Fn(Event)) -> Option<(u32, bool)> {
        let id = self.asked.fetch_add(1, Ordering::Relaxed);
        let (say, said) = mpsc::channel();
        {
            let mut asking = held(&self.asking);
            if asking.is_some() {
                return None;
            }
            *asking = Some((id, say, Instant::now()));
        }
        // One question for each time Phone remote is turned on.
        *held(&self.session) = None;
        tell(Event::Ask { id, name: name.into(), number: number.into() });
        let yes = said.recv_timeout(ASK).unwrap_or(false);
        let mut asking = held(&self.asking);
        if asking.as_ref().is_some_and(|(asked, ..)| *asked == id) {
            *asking = None;
        }
        Some((id, yes))
    }
}

fn held<T>(lock: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    lock.lock().unwrap_or_else(PoisonError::into_inner)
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
    /// A phone wants to connect by itself: its name and the digits it shows.
    Ask {
        id: u32,
        name: String,
        number: String,
    },
    /// The question with this number is answered or out of time.
    Asked(u32),
    /// A paired phone disconnected for good.
    Forget(String),
}

impl Event {
    /// Whether it does something on the TV that could answer a question there.
    fn acts(&self) -> bool {
        matches!(self, Event::Button(_) | Event::Hand(_) | Event::Key(_) | Event::Text(_) | Event::App(_))
    }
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
    /// Where a phone can pair; the page tells Tenfoot's app.
    door: Option<u16>,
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
            "field": self.field, "playing": playing, "front": self.front, "apps": self.shelves, "look": self.look, "door": self.door,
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

/// A connection, plain or encrypted, whose every read ends in time.
pub(super) trait Wire: Read + Write {
    fn until(&mut self, end: Instant);
    /// Waits for the next message; false when there is none.
    fn more(&mut self) -> bool;
}

/// A socket with a time by which all reading is done, however slowly it comes.
struct Timed {
    tcp: TcpStream,
    end: Instant,
}

impl Timed {
    fn new(tcp: TcpStream) -> io::Result<Self> {
        // Windows accepted sockets can inherit the listener's nonblocking mode.
        tcp.set_nonblocking(false)?;
        tcp.set_nodelay(true)?;
        tcp.set_write_timeout(Some(Duration::from_secs(1)))?;
        Ok(Self { tcp, end: Instant::now() + WHOLE })
    }
}

impl Read for Timed {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let left = self.end.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(io::ErrorKind::TimedOut.into());
        }
        self.tcp.set_read_timeout(Some(left))?;
        self.tcp.read(buf)
    }
}

impl Write for Timed {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.tcp.write(buf)
    }
    fn flush(&mut self) -> io::Result<()> {
        self.tcp.flush()
    }
}

impl Wire for Timed {
    fn until(&mut self, end: Instant) {
        self.end = end;
    }
    fn more(&mut self) -> bool {
        self.tcp.set_read_timeout(Some(NEXT)).is_ok() && self.tcp.peek(&mut [0]).is_ok_and(|n| n > 0)
    }
}

type Sealed = StreamOwned<ServerConnection, Timed>;

impl Wire for Sealed {
    fn until(&mut self, end: Instant) {
        self.sock.end = end;
    }
    fn more(&mut self) -> bool {
        self.sock.end = Instant::now() + NEXT;
        self.fill_buf().is_ok_and(|b| !b.is_empty())
    }
}

/// What the page may load and run.
const PAGE_MAY: &str = "default-src 'none'; style-src 'unsafe-inline'; script-src 'unsafe-inline'; font-src 'self'; img-src 'self' data:; connect-src 'self'; base-uri 'none'; form-action 'none'";
/// Everything else runs nothing: an app's SVG picture opened by itself could hold a script.
const PART_MAY: &str = "default-src 'none'; style-src 'unsafe-inline'; sandbox";

fn reply(stream: &mut dyn Wire, status: &str, kind: &str, keep: &str, body: &[u8]) -> io::Result<()> {
    // One write for the whole answer: the next message never waits for the rest of it.
    let mut answer = Vec::with_capacity(body.len() + 512);
    let refused = if status.starts_with('4') { "Connection: close\r\n" } else { "" };
    let may = if kind.starts_with("text/html") { PAGE_MAY } else { PART_MAY };
    write!(
        answer,
        "HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nCache-Control: {keep}\r\nReferrer-Policy: no-referrer\r\nX-Frame-Options: DENY\r\nX-Content-Type-Options: nosniff\r\nContent-Security-Policy: {may}\r\nContent-Length: {}\r\n{refused}\r\n",
        body.len()
    )?;
    answer.extend_from_slice(body);
    stream.write_all(&answer)?;
    stream.flush()
}

fn answer(stream: &mut dyn Wire, status: &str, body: &str) -> io::Result<()> {
    reply(stream, status, "text/html; charset=utf-8", "no-store", body.as_bytes())
}

/// A part of the page: what the TV shows, a font or the cover.
fn part(stream: &mut dyn Wire, name: &str, view: &Mutex<View>) -> io::Result<()> {
    if name == "state" {
        let json = held(view).json(unix_ms());
        return reply(stream, "200 OK", "application/json", "no-store", json.as_bytes());
    }
    if name == "apps" {
        let json = held(view).shelf.json();
        return reply(stream, "200 OK", "application/json", "no-store", json.as_bytes());
    }
    if name.starts_with("app-") {
        let file = held(view).shelf.file(name);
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
        let view = held(view);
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

/// `origin` is the page's own address up to the host: `http://…` or `https://…`.
fn authorize(headers: &str, origin: &str, code: &str) -> Option<Request> {
    let host = origin.split_once("://")?.1;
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
    if first != format!("POST /{code} HTTP/1.1") || header("Origin")? != origin || header("X-Tenfoot")? != code {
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

    fn check(&mut self, headers: &str, origin: &str, code: &str) -> Option<Request> {
        if self.locked() {
            return None;
        }
        let request = authorize(headers, origin, code);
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

/// Who may ask for what on a connection.
enum Entry<'a> {
    Digits { code: &'a str, pairing: &'a Mutex<Pairing> },
    Phones(&'a Mutex<Book>),
}

/// The key a paired phone's address begins with: 64 digits, or nothing.
fn key(headers: &str) -> Option<&str> {
    let path = headers.split(' ').nth(1)?.strip_prefix('/')?;
    let key = path.split('/').next()?;
    (key.len() == 64 && key.bytes().all(|b| b.is_ascii_hexdigit())).then_some(key)
}

impl Entry<'_> {
    /// Whether a refusal is said out loud. A phone that hears one forgets the
    /// TV, so with the switch off it hears nothing.
    fn says_no(&self) -> bool {
        match self {
            Entry::Digits { .. } => true,
            Entry::Phones(book) => held(book).on(),
        }
    }

    /// The request, the code its page uses, and the paired phone it came from.
    fn check(&self, headers: &str, origin: &str) -> Option<(Request, String, Option<String>)> {
        match self {
            Entry::Digits { code, pairing } => {
                held(pairing).check(headers, origin, code).map(|r| (r, (*code).to_string(), None))
            }
            Entry::Phones(book) => {
                let key = key(headers)?;
                let id = held(book).find(key)?.id.clone();
                authorize(headers, origin, key).map(|r| (r, key.to_string(), Some(id)))
            }
        }
    }
}

fn pc_name() -> String {
    std::env::var("COMPUTERNAME").unwrap_or_else(|_| "Tenfoot".into())
}

fn request(
    stream: &mut dyn Wire,
    origin: &str,
    entry: &Entry,
    events: &SyncSender<Event>,
    view: &Mutex<View>,
) -> io::Result<Heard> {
    let mut data = [0; 4096];
    // Only this worker waits for the phone, bounded by the request's deadline.
    stream.until(Instant::now() + WHOLE);
    let mut count = 0;
    loop {
        let n = stream.read(&mut data[count..])?;
        if n == 0 {
            return Ok(Heard::Refused);
        }
        count += n;
        let Some(at) = data[..count].windows(4).position(|w| w == b"\r\n\r\n") else { continue };
        let Ok(headers) = std::str::from_utf8(&data[..at]) else { return Ok(Heard::Refused) };
        let Some((asked, code, phone)) = entry.check(headers, origin) else {
            if entry.says_no() {
                answer(stream, "403 Forbidden", "Check the code on the TV.")?;
            }
            return Ok(Heard::Refused);
        };
        let len = match asked {
            Request::Page => {
                let look = held(view).look.clone();
                answer(stream, "200 OK", &page(&code, &pc_name(), &look))?;
                return Ok(Heard::Press);
            }
            Request::Part(name) => {
                part(stream, &name, view)?;
                return Ok(Heard::Look);
            }
            Request::Command(len) => len,
        };
        if count < at + 4 + len {
            continue;
        }
        let Some(event) = std::str::from_utf8(&data[at + 4..at + 4 + len]).ok().and_then(command) else {
            return Ok(Heard::Refused);
        };
        let event = match (event, phone) {
            // A paired phone that disconnects is forgotten; the session goes on.
            (Event::End, Some(id)) => Event::Forget(id),
            (event, _) => event,
        };
        let sent = events.try_send(event).is_ok();
        answer(stream, if sent { "204 No Content" } else { "503 Busy" }, "")?;
        return Ok(if sent { Heard::Press } else { Heard::Look });
    }
}

impl Remote {
    pub(super) fn show_field(&self, field: Option<PhoneField>) {
        held(&self.view).field = field;
    }

    pub(super) fn show_song(&self, song: Option<NowPlaying>, app: Option<String>) {
        let mut view = held(&self.view);
        view.song = song;
        view.app = app;
    }

    pub(super) fn show_front(&self, front: Option<String>) {
        held(&self.view).front = front;
    }

    pub(super) fn show_apps(&self, shelf: Shelf) {
        let mut view = held(&self.view);
        view.shelf = shelf;
        view.shelves += 1;
    }

    pub(super) fn show_look(&self, look: String) {
        held(&self.view).look = look;
    }

    /// One sentence for the page: what became of its last change.
    pub(super) fn say(&self, text: String) {
        let mut view = held(&self.view);
        view.said = (view.said.0 + 1, text);
    }

    /// The next thing a phone did. While the TV asks whether to let a phone in,
    /// no phone presses, points or types there: it could allow itself.
    pub(super) fn poll(&self) -> Option<Event> {
        loop {
            match self.events.try_recv() {
                Ok(event) if event.acts() && held(&self.offer.asking).is_some() => {}
                Ok(event) => return Some(event),
                Err(mpsc::TryRecvError::Empty) => return None,
                Err(_) => return Some(Event::End),
            }
        }
    }

    /// `wake` tells the run loop at once that something was pressed.
    pub(super) fn new(wake: Option<Sender<Incoming>>) -> Self {
        let (tell, events) = mpsc::sync_channel(32);
        let (view, offer) = (Arc::default(), Arc::default());
        Self { events, tell, view, wake, session: None, door: None, offer }
    }

    /// Whether any phone could reach the page.
    pub(super) fn open(&self) -> bool {
        self.session.is_some() || self.door.is_some()
    }

    /// Turns the four digits on; the page's address.
    pub(super) fn start(&mut self, ip: Ipv4Addr, prefix: u8, code: String) -> io::Result<String> {
        if std::env::var_os("TV_LAUNCHER_LAPTOP_TEST").is_some() || !same_network(ip, ip, prefix) {
            return Err(io::Error::other("Phone remote disabled"));
        }
        self.serve(ip, code, move |peer| same_network(ip, peer, prefix))
    }

    pub(super) fn end(&mut self) {
        self.session = None;
        *held(&self.offer.session) = None;
        // Whoever is asking gets a no.
        *held(&self.offer.asking) = None;
    }

    pub(super) fn answer(&self, id: u32, allow: bool) {
        if let Some((_, say, since)) = held(&self.offer.asking).as_ref().filter(|(asked, ..)| *asked == id) {
            let _ = say.send(allow && since.elapsed() >= SETTLE);
        }
    }

    /// Opens, moves or closes the way in for paired phones. True when that changed something.
    pub(super) fn door(&mut self, at: Option<(Ipv4Addr, u8)>, book: &Arc<Mutex<Book>>) -> bool {
        let laptop = std::env::var_os("TV_LAUNCHER_LAPTOP_TEST").is_some();
        let at = at.filter(|(ip, prefix)| !laptop && same_network(*ip, *ip, *prefix));
        if self.door.as_ref().map(|(_, ip, prefix)| (*ip, *prefix)) == at {
            return false;
        }
        self.door = None;
        held(&self.view).door = None;
        if let Some((ip, prefix)) = at {
            // The old thread may still hold its port for a moment: then the next one is used.
            let near = move |peer| same_network(ip, peer, prefix);
            if let Ok((door, _)) = self.admit(ip, PORTS, book, near) {
                self.door = Some((door, ip, prefix));
            }
        }
        true
    }

    fn serve(
        &mut self,
        ip: Ipv4Addr,
        code: String,
        near: impl Fn(Ipv4Addr) -> bool + Send + 'static,
    ) -> io::Result<String> {
        let listener = TcpListener::bind((ip, 0))?;
        let origin = format!("http://{}", listener.local_addr()?);
        let url = format!("{origin}/{code}");
        let pairing = Arc::new(Mutex::new(Pairing::default()));
        *held(&self.offer.session) = Some((code.clone(), pairing.clone()));
        let (tell, view, wake) = (self.tell.clone(), self.view.clone(), self.wake.clone());
        let active = Arc::new(Mutex::new(Instant::now()));
        let locked = pairing.clone();
        let going = {
            let active = active.clone();
            let (pairing, tell, wake) = (pairing.clone(), tell.clone(), wake.clone());
            move || {
                let locked = held(&pairing).locked();
                if locked || held(&active).elapsed() >= IDLE {
                    let _ = tell.try_send(if locked { Event::Locked } else { Event::End });
                    if let Some(wake) = &wake {
                        let _ = wake.send(Incoming::Phone);
                    }
                    return false;
                }
                true
            }
        };
        let talk = move |tcp: TcpStream, ended: &AtomicBool| {
            let Ok(mut stream) = Timed::new(tcp) else { return };
            let entry = Entry::Digits { code: &code, pairing: &locked };
            converse(&mut stream, &origin, &entry, &tell, &view, wake.as_ref(), ended, || {
                *held(&active) = Instant::now();
            });
        };
        self.session = Some(listen(listener, "phone", Duration::from_millis(60), near, going, talk)?);
        Ok(url)
    }

    /// The encrypted way in: the page for paired phones, and pairing.
    fn admit(
        &self,
        ip: Ipv4Addr,
        ports: impl IntoIterator<Item = u16>,
        book: &Arc<Mutex<Book>>,
        near: impl Fn(Ipv4Addr) -> bool + Send + 'static,
    ) -> io::Result<(Listening, SocketAddr)> {
        let tls: Arc<ServerConfig> = held(book).tls()?;
        let listener = ports
            .into_iter()
            .find_map(|port| TcpListener::bind((ip, port)).ok())
            .ok_or_else(|| io::Error::from(io::ErrorKind::AddrInUse))?;
        let at = listener.local_addr()?;
        let origin = format!("https://{at}");
        let (tell, view, wake) = (self.tell.clone(), self.view.clone(), self.wake.clone());
        let (book, offer) = (book.clone(), self.offer.clone());
        let talk = move |tcp: TcpStream, ended: &AtomicBool| {
            let Ok(stream) = Timed::new(tcp) else { return };
            let Ok(tls) = ServerConnection::new(tls.clone()) else { return };
            let mut stream = StreamOwned::new(tls, stream);
            // The first words say which it is: a page's request or a phone that wants to pair.
            let pairs = match stream.fill_buf() {
                Ok(first) if !first.is_empty() => first.starts_with(b"PAIR"),
                _ => return,
            };
            if !pairs {
                converse(&mut stream, &origin, &Entry::Phones(&book), &tell, &view, wake.as_ref(), ended, || {});
                return;
            }
            // These wait for room in the queue: a busy phone never hides a question or its end.
            let say = |event| {
                let _ = tell.send(event);
                if let Some(wake) = &wake {
                    let _ = wake.send(Incoming::Phone);
                }
            };
            let asked = Cell::new(None);
            let _ = phone_door::pair(
                &mut stream,
                &book,
                &pc_name(),
                |code| offer.code(code),
                |name, number| {
                    offer.ask(name, number, &say).is_some_and(|(id, yes)| {
                        asked.set(Some(id));
                        yes
                    })
                },
            );
            // Only the phone that asked ends its question.
            if let Some(id) = asked.get() {
                say(Event::Asked(id));
            }
        };
        let door = listen(listener, "phones", Duration::from_millis(250), near, || true, talk)?;
        held(&self.view).door = Some(at.port());
        Ok((door, at))
    }
}

/// Answers one connection's messages until it says no more.
#[expect(clippy::too_many_arguments, reason = "the listener's own parts, handed on once")]
fn converse(
    stream: &mut dyn Wire,
    origin: &str,
    entry: &Entry,
    tell: &SyncSender<Event>,
    view: &Mutex<View>,
    wake: Option<&Sender<Incoming>>,
    ended: &AtomicBool,
    pressed: impl Fn(),
) {
    while !ended.load(Ordering::Acquire) {
        let heard = request(stream, origin, entry, tell, view).unwrap_or(Heard::Refused);
        if heard == Heard::Press {
            pressed();
            if let Some(wake) = wake {
                let _ = wake.send(Incoming::Phone);
            }
        }
        if heard == Heard::Refused || ended.load(Ordering::Acquire) || !stream.more() {
            break;
        }
    }
}

/// Listens on a thread of its own until it is dropped or `going` says no.
/// Browsers open spare connections and leave them silent: each has its own
/// short-lived thread, so a press never waits for one of them.
fn listen(
    listener: TcpListener,
    name: &str,
    pause: Duration,
    near: impl Fn(Ipv4Addr) -> bool + Send + 'static,
    going: impl Fn() -> bool + Send + 'static,
    talk: impl Fn(TcpStream, &AtomicBool) + Send + Sync + 'static,
) -> io::Result<Listening> {
    listener.set_nonblocking(true)?;
    let (stop, stopped) = mpsc::channel::<()>();
    std::thread::Builder::new().name(name.into()).spawn(move || {
        let (open, ended) = (AtomicUsize::new(0), AtomicBool::new(false));
        std::thread::scope(|threads| {
            // A dropped `Listening` says stop, or is simply gone.
            while going() && matches!(stopped.try_recv(), Err(mpsc::TryRecvError::Empty)) {
                match listener.accept() {
                    Ok((stream, SocketAddr::V4(peer))) if near(*peer.ip()) => {
                        if open.load(Ordering::Acquire) < BUSY {
                            open.fetch_add(1, Ordering::AcqRel);
                            let (talk, open, ended) = (&talk, &open, &ended);
                            threads.spawn(move || {
                                talk(stream, ended);
                                open.fetch_sub(1, Ordering::AcqRel);
                            });
                        }
                    }
                    Ok(_) => {}
                    // Nobody there, or a phone that left before it was answered.
                    Err(_) => {
                        if !matches!(stopped.recv_timeout(pause), Err(mpsc::RecvTimeoutError::Timeout)) {
                            break;
                        }
                    }
                }
            }
            // The port is free at once, not when the last phone hangs up.
            drop(listener);
            ended.store(true, Ordering::Release);
        });
    })?;
    Ok(Listening { stop })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn five_wrong_codes_end_pairing_until_restarted() {
        let (host, origin) = ("192.168.1.20:49155", "http://192.168.1.20:49155");
        let page = |code: &str| format!("GET /{code} HTTP/1.1\r\nHost: {host}");
        let mut p = Pairing::default();
        for guess in ["0000", "0001", "0002", "0003", "0004"] {
            assert_eq!(p.check(&page("favicon.ico"), origin, "0341"), None);
            assert!(!p.locked());
            assert_eq!(p.check(&page(guess), origin, "0341"), None);
        }
        assert!(p.locked());
        assert_eq!(p.check(&page("0341"), origin, "0341"), None);
        assert_eq!(Pairing::default().check(&page("0341"), origin, "0341"), Some(Request::Page));
    }

    #[test]
    fn every_request_needs_a_code_and_commands_are_same_origin() {
        let (host, origin) = ("192.168.1.20:49155", "http://192.168.1.20:49155");
        let page = format!("GET /0341 HTTP/1.1\r\nHost: {host}");
        let post = format!(
            "POST /0341 HTTP/1.1\r\nHost: {host}\r\nOrigin: http://{host}\r\nX-Tenfoot: 0341\r\nContent-Length: 2"
        );
        assert_eq!(authorize(&page, origin, "0341"), Some(Request::Page));
        assert_eq!(authorize(&post, origin, "0341"), Some(Request::Command(2)));
        assert_eq!(authorize(&page, origin, "9999"), None);
        assert_eq!(authorize(&post.replace("Tenfoot: 0341", "Tenfoot: 9999"), origin, "0341"), None);
        assert_eq!(authorize(&post.replace("http://", "http://other."), origin, "0341"), None);
        assert_eq!(authorize(&post.replace("Length: 2", "Length: 518"), origin, "0341"), None);
    }

    /// One request over a real socket: the whole answer, and what the daemon hears.
    fn ask(view: &Mutex<View>, line: &str, body: &str) -> (Vec<u8>, Option<Event>) {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("a port");
        let host = listener.local_addr().expect("an address").to_string();
        let mut phone = TcpStream::connect(&host).expect("connected");
        write!(phone, "{line} HTTP/1.1\r\nHost: {host}\r\nOrigin: http://{host}\r\nX-Tenfoot: 0341\r\nContent-Length: {}\r\n\r\n{body}", body.len())
            .expect("sent");
        let (tx, rx) = mpsc::sync_channel(4);
        let mut stream = Timed::new(listener.accept().expect("accepted").0).expect("ready");
        let entry = Entry::Digits { code: "0341", pairing: &Mutex::default() };
        let _ = request(&mut stream, &format!("http://{host}"), &entry, &tx, view);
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
        assert!(html.contains("url(\"/0341/lexend.ttf\")") && html.contains("base='/0341'"));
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
        assert!(answer.ends_with(b"<svg/>"));
        let answer = String::from_utf8_lossy(&answer);
        assert!(answer.contains("image/svg+xml") && answer.contains("; sandbox") && !answer.contains("script-src"));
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
        let mut remote = Remote::new(Some(wake));
        let url = remote.serve(Ipv4Addr::LOCALHOST, "0341".into(), |_| true).expect("started");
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
            p.check("GET /apple-touch-icon-precomposed.png HTTP/1.1\r\nHost: a", "http://a", "0341");
        }
        assert!(!p.locked());
    }

    /// The phone's side: any certificate, as Tenfoot's app before it knows the TV's.
    #[derive(Debug)]
    struct Any;
    impl rustls::client::danger::ServerCertVerifier for Any {
        fn verify_server_cert(
            &self,
            _: &rustls::pki_types::CertificateDer<'_>,
            _: &[rustls::pki_types::CertificateDer<'_>],
            _: &rustls::pki_types::ServerName<'_>,
            _: &[u8],
            _: rustls::pki_types::UnixTime,
        ) -> Result<rustls::client::danger::ServerCertVerified, rustls::Error> {
            Ok(rustls::client::danger::ServerCertVerified::assertion())
        }
        fn verify_tls12_signature(
            &self,
            _: &[u8],
            _: &rustls::pki_types::CertificateDer<'_>,
            _: &rustls::DigitallySignedStruct,
        ) -> Result<rustls::client::danger::HandshakeSignatureValid, rustls::Error> {
            Ok(rustls::client::danger::HandshakeSignatureValid::assertion())
        }
        fn verify_tls13_signature(
            &self,
            _: &[u8],
            _: &rustls::pki_types::CertificateDer<'_>,
            _: &rustls::DigitallySignedStruct,
        ) -> Result<rustls::client::danger::HandshakeSignatureValid, rustls::Error> {
            Ok(rustls::client::danger::HandshakeSignatureValid::assertion())
        }
        fn supported_verify_schemes(&self) -> Vec<rustls::SignatureScheme> {
            vec![rustls::SignatureScheme::ECDSA_NISTP256_SHA256]
        }
    }

    fn sealed(at: SocketAddr) -> StreamOwned<rustls::ClientConnection, TcpStream> {
        let provider = Arc::new(phone_door::ring());
        let config = rustls::ClientConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .expect("versions")
            .dangerous()
            .with_custom_certificate_verifier(Arc::new(Any))
            .with_no_client_auth();
        let name = "tenfoot.local".try_into().expect("a name");
        let tls = rustls::ClientConnection::new(Arc::new(config), name).expect("a client");
        StreamOwned::new(tls, TcpStream::connect(at).expect("connected"))
    }

    fn heard(line: &mut impl BufRead) -> String {
        let mut text = String::new();
        // Nothing, when the TV hangs up without a word.
        let _ = line.read_line(&mut text);
        text.trim_end().into()
    }

    fn event(remote: &Remote) -> Event {
        let since = Instant::now();
        loop {
            match remote.poll() {
                Some(event) => return event,
                None => assert!(since.elapsed() < Duration::from_secs(5), "nothing came"),
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    /// Pairs over a real encrypted connection, presses a button with the key,
    /// and is out once forgotten.
    #[test]
    fn a_phone_pairs_once_and_then_needs_no_digits() {
        let path = std::env::temp_dir().join(format!("tenfoot-door-{}.json", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let book = Arc::new(Mutex::new(Book::open(path.clone()).expect("a book")));
        let mut remote = Remote::new(None);
        let (door, at) = remote.admit(Ipv4Addr::LOCALHOST, [0], &book, |_| true).expect("open");
        assert_eq!(held(&remote.view).door, Some(at.port()));

        // Phone remote is off: nobody can pair.
        let mut line = sealed(at);
        writeln!(line, "PAIR 1 0341 Pixel").expect("sent");
        assert_eq!(heard(&mut line), "CODE");

        remote.serve(Ipv4Addr::LOCALHOST, "0341".into(), |_| true).expect("started");
        let mut line = sealed(at);
        writeln!(line, "PAIR 1 0341 Pixel").expect("sent");
        heard(&mut line);
        writeln!(line, "{}", "07".repeat(32)).expect("sent");
        heard(&mut line);
        let id = loop {
            if let Event::Ask { id, name, .. } = event(&remote) {
                assert_eq!(name, "Pixel");
                break id;
            }
        };
        // Whoever has the digits or a key cannot press Allow for a phone.
        for press in ["up", "ok", "click", "enter", "type", "text:a", "open:kodi"] {
            remote.tell.send(command(press).expect(press)).expect("sent");
        }
        remote.tell.send(Event::Media(MediaRequest::Next)).expect("sent");
        assert!(matches!(remote.poll(), Some(Event::Media(MediaRequest::Next))), "only the music");
        // Nor can a stranger end the question.
        let mut stranger = sealed(at);
        writeln!(stranger, "PAIR 1 0341 Stranger").expect("sent");
        assert_eq!(heard(&mut stranger), "CODE");
        std::thread::sleep(SETTLE);
        assert!(remote.poll().is_none(), "the question is still there");
        remote.answer(id + 1, true);
        remote.answer(id, true);
        writeln!(line, "YES").expect("sent");
        let ok = heard(&mut line);
        assert!(matches!(event(&remote), Event::Asked(over) if over == id));
        let key = ok.split(' ').nth(1).expect("a key").to_string();

        // The same question can't be asked twice in one session.
        let mut line = sealed(at);
        writeln!(line, "PAIR 1 0341 Another").expect("sent");
        assert_eq!(heard(&mut line), "CODE");

        remote.end();
        let post = |key: &str, origin: &str, body: &str| {
            let mut line = sealed(at);
            write!(line, "POST /{key} HTTP/1.1\r\nHost: {at}\r\nOrigin: {origin}\r\nX-Tenfoot: {key}\r\nContent-Length: {}\r\n\r\n{body}", body.len())
                .expect("sent");
            heard(&mut line)
        };
        let home = format!("https://{at}");
        assert_eq!(post(&key, &home, "menu"), "HTTP/1.1 204 No Content");
        while !matches!(event(&remote), Event::Button(Action::Menu)) {}
        for (key, origin) in [("0341", &*home), (&"0".repeat(64), &*home), (&*key, "https://example.com")] {
            assert_eq!(post(key, origin, "ok"), "HTTP/1.1 403 Forbidden", "{key} {origin}");
        }
        // With the switch off the phone hears nothing, so it does not forget the TV.
        held(&book).set_on(false).expect("saved");
        assert_eq!(post(&key, &home, "ok"), "");
        held(&book).set_on(true).expect("saved");
        assert_eq!(post(&key, &home, "ok"), "HTTP/1.1 204 No Content");
        while !matches!(event(&remote), Event::Button(Action::Ok)) {}
        // Disconnecting there names the phone; it is not the session's end.
        assert_eq!(post(&key, &home, "bye"), "HTTP/1.1 204 No Content");
        let Event::Forget(phone) = event(&remote) else { panic!("not forgotten") };
        held(&book).forget(&phone).expect("saved");
        assert_eq!(post(&key, &home, "ok"), "HTTP/1.1 403 Forbidden");
        drop(door);
        let _ = std::fs::remove_file(path);
    }

    /// The Android app's own code against this server. Start this one, then, with
    /// `TENFOOT_DOOR=47815`, `gradlew testDebugUnitTest` in `phone/android`.
    #[test]
    #[ignore = "waits two minutes for the Android app's test"]
    fn a_phone_in_java() {
        let path = std::env::temp_dir().join(format!("tenfoot-java-{}.json", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let book = Arc::new(Mutex::new(Book::open(path.clone()).expect("a book")));
        let mut remote = Remote::new(None);
        let (_door, _) = remote.admit(Ipv4Addr::LOCALHOST, [47815], &book, |_| true).expect("open");
        remote.serve(Ipv4Addr::LOCALHOST, "0341".into(), |_| true).expect("started");
        let since = Instant::now();
        while held(&book).phones().is_empty() {
            assert!(since.elapsed() < Duration::from_secs(120), "no phone paired");
            if let Some(Event::Ask { id, name, number }) = remote.poll() {
                println!("{name} shows {number}");
                std::thread::sleep(SETTLE);
                remote.answer(id, true);
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        // Time for the rest of its test.
        std::thread::sleep(Duration::from_secs(5));
        let _ = std::fs::remove_file(path);
    }

    /// Turning Phone remote off answers no for whoever is asking.
    #[test]
    fn turning_it_off_ends_the_question() {
        let offer = Offer::default();
        *held(&offer.session) = Some(("0341".into(), Arc::default()));
        std::thread::scope(|threads| {
            let (tell, told) = mpsc::channel();
            let asked = threads.spawn(|| offer.ask("Pixel", "123 456", &move |e| drop(tell.send(e))));
            assert!(matches!(told.recv(), Ok(Event::Ask { .. })));
            *held(&offer.asking) = None;
            assert!(matches!(asked.join().expect("an answer"), Some((_, false))));
        });
        assert!(!offer.code("0341"), "one question a session");
    }

    /// A click on its way before the question showed does not allow anyone.
    #[test]
    fn an_allow_that_comes_with_the_question_is_a_no() {
        let remote = Remote::new(None);
        std::thread::scope(|threads| {
            let (tell, told) = mpsc::channel();
            let offer = &remote.offer;
            let asked = threads.spawn(move || offer.ask("Pixel", "123 456", &move |e| drop(tell.send(e))));
            let Ok(Event::Ask { id, .. }) = told.recv() else { panic!("no question") };
            remote.answer(id, true);
            assert_eq!(asked.join().expect("an answer"), Some((id, false)));
        });
    }

    /// Guesses over the encrypted way in count with those on the page.
    #[test]
    fn five_wrong_guesses_lock_pairing_too() {
        let offer = Offer::default();
        *held(&offer.session) = Some(("0341".into(), Arc::default()));
        assert!(offer.code("0341"));
        for _ in 0..5 {
            assert!(!offer.code("9999"));
        }
        assert!(!offer.code("0341"));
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
        let mut remote = Remote::new(None);
        let url = remote.serve(Ipv4Addr::LOCALHOST, "0341".into(), |_| true).expect("started");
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
