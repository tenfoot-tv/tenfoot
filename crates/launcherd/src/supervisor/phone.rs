//! A short-lived connection on one private adapter. No file or process commands.
use launcher_core::protocol::Action;
use std::io::{self, Read, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::{Duration, Instant};

const PAGE: &str = include_str!("../../assets/phone.html");
const IDLE: Duration = Duration::from_secs(600);
pub(super) struct Remote {
    events: Receiver<Event>,
    stop: Sender<()>,
}
impl Drop for Remote {
    fn drop(&mut self) {
        let _ = self.stop.send(());
    }
}

pub(super) enum Event {
    Button(Action),
    Text(String),
    Locked,
    End,
}

fn same_network(ip: Ipv4Addr, peer: Ipv4Addr, prefix: u8) -> bool {
    ip.is_private()
        && peer.is_private()
        && (1..=32).contains(&prefix)
        && (u32::from(ip) ^ u32::from(peer)) >> (32 - prefix) == 0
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
        _ => {
            let text = body.strip_prefix("text:")?;
            return (!text.is_empty() && text.len() <= 512 && !text.chars().any(char::is_control))
                .then(|| Event::Text(text.into()));
        }
    };
    Some(Event::Button(action))
}

fn answer(stream: &mut TcpStream, status: &str, body: &str) -> io::Result<()> {
    write!(
        stream,
        "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nCache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nX-Frame-Options: DENY\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
}

#[derive(Debug, PartialEq)]
enum Request {
    Page,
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
        if request.is_none() && !headers.starts_with("GET /favicon.ico ") {
            self.failures += 1;
        }
        request
    }
}

fn request(
    stream: &mut TcpStream,
    host: &str,
    code: &str,
    events: &mpsc::SyncSender<Event>,
    pairing: &mut Pairing,
) -> io::Result<bool> {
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
            return Ok(false);
        }
        count += n;
        let Some(at) = data[..count].windows(4).position(|w| w == b"\r\n\r\n") else { continue };
        let Ok(headers) = std::str::from_utf8(&data[..at]) else { return Ok(false) };
        let len = match pairing.check(headers, host, code) {
            Some(Request::Page) => {
                answer(stream, "200 OK", PAGE)?;
                return Ok(true);
            }
            Some(Request::Command(len)) => len,
            None => {
                answer(stream, "403 Forbidden", "Check the code on the TV.")?;
                return Ok(false);
            }
        };
        if count < at + 4 + len {
            continue;
        }
        let Some(event) = std::str::from_utf8(&data[at + 4..at + 4 + len]).ok().and_then(command) else {
            return Ok(false);
        };
        let sent = events.try_send(event).is_ok();
        answer(stream, if sent { "204 No Content" } else { "503 Busy" }, "")?;
        return Ok(sent);
    }
}

impl Remote {
    pub(super) fn poll(&self) -> Option<Event> {
        match self.events.try_recv() {
            Ok(e) => Some(e),
            Err(mpsc::TryRecvError::Empty) => None,
            Err(_) => Some(Event::End),
        }
    }

    pub(super) fn start(ip: Ipv4Addr, prefix: u8, code: String) -> io::Result<(Self, String)> {
        if std::env::var_os("TV_LAUNCHER_LAPTOP_TEST").is_some() || !same_network(ip, ip, prefix) {
            return Err(io::Error::other("Phone remote disabled"));
        }
        let listener = TcpListener::bind((ip, 0))?;
        listener.set_nonblocking(true)?;
        let host = listener.local_addr()?.to_string();
        let url = format!("http://{host}/{code}");
        let (events_tx, events) = mpsc::sync_channel(32);
        let (stop, stopped) = mpsc::channel();
        std::thread::Builder::new().name("phone".into()).spawn(move || {
            let mut active = Instant::now();
            let mut pairing = Pairing::default();
            while active.elapsed() < IDLE && !pairing.locked() && stopped.try_recv().is_err() {
                match listener.accept() {
                    Ok((mut stream, std::net::SocketAddr::V4(peer))) if same_network(ip, *peer.ip(), prefix) => {
                        if request(&mut stream, &host, &code, &events_tx, &mut pairing).unwrap_or(false) {
                            active = Instant::now();
                        } else if pairing.locked() {
                            let _ = events_tx.try_send(Event::Locked);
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
        })?;
        Ok((Self { events, stop }, url))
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

    #[test]
    fn private_subnet_and_limited_commands() {
        let here = Ipv4Addr::new(192, 168, 0, 1);
        assert!(same_network(here, Ipv4Addr::new(192, 168, 0, 3), 24));
        assert!(!same_network(here, Ipv4Addr::new(192, 168, 1, 3), 24));
        assert!(!same_network(here, Ipv4Addr::LOCALHOST, 24));
        assert!(matches!(command("home"), Some(Event::Button(Action::Home))));
        assert!(matches!(command("text:Hello"), Some(Event::Text(_))));
        assert!(command("text:\n").is_none());
        assert!(command("shutdown").is_none());
    }
}
