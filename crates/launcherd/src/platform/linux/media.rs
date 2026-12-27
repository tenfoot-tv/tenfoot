//! `MediaSessions` and `Sounds` for Linux: MPRIS over the session bus.
//! Browsers, mpv (with its MPRIS script), Spotify, VLC and Kodi publish it.
//! Called only from background threads: a call may take a moment.

use std::collections::HashMap;
use std::ffi::OsString;
use std::os::unix::ffi::OsStringExt;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use launcher_core::protocol::MediaRequest;
use zbus::blocking::connection::Builder;
use zbus::blocking::{Connection, MessageIterator, Proxy};
use zbus::zvariant::{OwnedObjectPath, OwnedValue};

use crate::media::MAX_ART_BYTES;
use crate::platform::{MediaChanged, MediaSessions, MediaSnapshot, PlaybackState, Sounds, Timeline};

const PREFIX: &str = "org.mpris.MediaPlayer2.";
const PATH: &str = "/org/mpris/MediaPlayer2";
const PLAYER: &str = "org.mpris.MediaPlayer2.Player";
/// A player that hangs must not hold the worker for long.
const ANSWER: Duration = Duration::from_secs(2);

type Metadata = HashMap<String, OwnedValue>;

fn connect() -> Result<Connection, String> {
    Builder::session().and_then(|b| b.method_timeout(ANSWER).build()).map_err(|e| format!("no session bus ({e})"))
}

fn players(bus: &Connection) -> Result<Vec<String>, String> {
    let dbus = zbus::blocking::fdo::DBusProxy::new(bus).map_err(|e| e.to_string())?;
    let names = dbus.list_names().map_err(|e| e.to_string())?;
    // Playerctl's daemon only repeats another player.
    let is_player = |n: &String| n.starts_with(PREFIX) && !n.ends_with(".playerctld");
    let mut names: Vec<String> = names.into_iter().map(|n| n.to_string()).filter(is_player).collect();
    names.sort();
    Ok(names)
}

fn player<'a>(bus: &'a Connection, name: &'a str) -> Result<Proxy<'a>, String> {
    use zbus::proxy::CacheProperties;
    zbus::blocking::proxy::Builder::new(bus)
        .destination(name)
        .and_then(|b| b.path(PATH))
        .and_then(|b| b.interface(PLAYER))
        .and_then(|b| b.cache_properties(CacheProperties::No).build())
        .map_err(|e| e.to_string())
}

fn state(p: &Proxy<'_>) -> PlaybackState {
    match p.get_property::<String>("PlaybackStatus").as_deref() {
        Ok("Playing") => PlaybackState::Playing,
        Ok("Paused") => PlaybackState::Paused,
        _ => PlaybackState::Stopped,
    }
}

/// `org.mpris.MediaPlayer2.firefox.instance_1_23` -> `firefox`.
fn short_name(bus_name: &str) -> &str {
    let name = bus_name.strip_prefix(PREFIX).unwrap_or(bus_name);
    match name.find(".instance") {
        Some(at) => &name[..at],
        None => name,
    }
}

/// The program behind a player. Every browser made from Chromium calls itself
/// `chromium` here, so its process says which one it is.
fn source(bus: &Connection, bus_name: &str) -> String {
    let short = short_name(bus_name);
    if short == "chromium" {
        let pid = zbus::blocking::fdo::DBusProxy::new(bus).ok().and_then(|d| {
            let name = zbus::names::BusName::try_from(bus_name).ok()?;
            d.get_connection_unix_process_id(name).ok()
        });
        if let Some(name) = pid.map(super::proc::program_name).filter(|n| !n.is_empty()) {
            return name;
        }
    }
    short.to_string()
}

fn text(meta: &Metadata, key: &str) -> String {
    meta.get(key).and_then(|v| v.downcast_ref::<String>().ok()).unwrap_or_default()
}

/// `xesam:artist` is a list; some players send one string.
fn texts(meta: &Metadata, key: &str) -> String {
    let list = meta.get(key).and_then(|v| v.try_clone().ok()).and_then(|v| Vec::<String>::try_from(v).ok());
    list.map(|l| l.join(", ")).unwrap_or_else(|| text(meta, key))
}

/// `file:///tmp/a%20b.png` -> `/tmp/a b.png`; `None` for anything else.
fn file_of_address(address: &str) -> Option<PathBuf> {
    let path = address.strip_prefix("file://")?;
    let mut bytes = Vec::new();
    let mut rest = path.strip_prefix("localhost").unwrap_or(path).bytes();
    while let Some(b) = rest.next() {
        let byte = if b == b'%' {
            let hex = [rest.next()?, rest.next()?];
            u8::from_str_radix(std::str::from_utf8(&hex).ok()?, 16).ok()?
        } else {
            b
        };
        bytes.push(byte);
    }
    Some(PathBuf::from(OsString::from_vec(bytes))).filter(|p| p.is_absolute())
}

/// Players disagree on the number's type.
fn number(meta: &Metadata, key: &str) -> Option<i64> {
    let v = meta.get(key)?;
    v.downcast_ref::<i64>()
        .ok()
        .or_else(|| v.downcast_ref::<u64>().ok().and_then(|n| i64::try_from(n).ok()))
        .or_else(|| v.downcast_ref::<i32>().ok().map(i64::from))
        .or_else(|| v.downcast_ref::<f64>().ok().map(|n| n as i64))
}

/// Microseconds from the player; only a track with a length has a timeline.
fn timeline(position: i64, length: Option<i64>, now_ms: Option<u64>) -> Option<Timeline> {
    let duration_ms = u64::try_from(length? / 1_000).ok().filter(|d| *d > 0)?;
    let position_ms = u64::try_from(position.max(0) / 1_000).ok()?.min(duration_ms);
    Some(Timeline { position_ms, duration_ms, at_unix_ms: now_ms })
}

fn now_ms() -> Option<u64> {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).ok()?;
    u64::try_from(now.as_millis()).ok()
}

fn read(bus: &Connection, name: &str) -> Result<MediaSnapshot, String> {
    let p = player(bus, name)?;
    let meta: Metadata = p.get_property("Metadata").unwrap_or_default();
    let can = |what: &str| p.get_property::<bool>(what).unwrap_or(false);
    let controlled = p.get_property::<bool>("CanControl").unwrap_or(true);
    let position = p.get_property::<i64>("Position").unwrap_or(0);
    Ok(MediaSnapshot {
        source: source(bus, name),
        title: text(&meta, "xesam:title"),
        artist: texts(&meta, "xesam:artist"),
        album: text(&meta, "xesam:album"),
        state: state(&p),
        can_play_pause: controlled && (can("CanPause") || can("CanPlay")),
        can_next: controlled && can("CanGoNext"),
        can_previous: controlled && can("CanGoPrevious"),
        can_stop: controlled,
        can_seek: controlled && can("CanSeek"),
        timeline: timeline(position, number(&meta, "mpris:length"), now_ms()),
    })
}

#[derive(Default)]
struct State {
    bus: Option<Connection>,
    /// The player shown last: it stays the current one until another plays.
    last: Option<String>,
    watching: Option<Arc<AtomicBool>>,
}

#[derive(Default)]
pub struct LinuxMediaSessions(Mutex<State>);

impl LinuxMediaSessions {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The player to show: the last one while it plays, else one that plays,
    /// else the last one if it is only paused, else any that is paused.
    fn choose(state: &mut State) -> Result<Option<(Connection, String)>, String> {
        let bus = match &state.bus {
            Some(bus) => bus.clone(),
            None => state.bus.insert(connect()?).clone(),
        };
        let names = players(&bus).inspect_err(|_| state.bus = None)?;
        let with_state: Vec<(String, PlaybackState)> = names
            .into_iter()
            .map(|n| {
                let s = player(&bus, &n).map_or(PlaybackState::Stopped, |p| self::state(&p));
                (n, s)
            })
            .collect();
        state.last = pick(&with_state, state.last.as_deref()).map(str::to_string);
        Ok(state.last.clone().map(|n| (bus, n)))
    }
}

fn pick<'a>(players: &'a [(String, PlaybackState)], last: Option<&str>) -> Option<&'a str> {
    let find = |wanted: PlaybackState, only: Option<&str>| {
        let fits = |(n, s): &&(String, PlaybackState)| *s == wanted && only.is_none_or(|o| o == n);
        players.iter().find(fits).map(|(n, _)| n.as_str())
    };
    let kept = |wanted| last.and_then(|l| find(wanted, Some(l)));
    kept(PlaybackState::Playing)
        .or_else(|| find(PlaybackState::Playing, None))
        .or_else(|| kept(PlaybackState::Paused))
        .or_else(|| find(PlaybackState::Paused, None))
}

/// Every message about a player's changes, on a connection of its own.
fn events() -> Result<MessageIterator, String> {
    // No time limit here: waiting for the next change is the point.
    let bus = Connection::session().map_err(|e| format!("no session bus ({e})"))?;
    let rules = [
        format!("type='signal',path='{PATH}',interface='org.freedesktop.DBus.Properties',member='PropertiesChanged'"),
        format!("type='signal',path='{PATH}',interface='{PLAYER}',member='Seeked'"),
        "type='signal',sender='org.freedesktop.DBus',member='NameOwnerChanged',arg0namespace='org.mpris.MediaPlayer2'"
            .to_string(),
    ];
    let dbus = zbus::blocking::fdo::DBusProxy::new(&bus).map_err(|e| e.to_string())?;
    for rule in &rules {
        let rule = zbus::MatchRule::try_from(rule.as_str()).map_err(|e| e.to_string())?;
        dbus.add_match_rule(rule).map_err(|e| e.to_string())?;
    }
    Ok(MessageIterator::from(&bus))
}

/// Tells `changed` about every change until `on` is false.
fn listen(changed: MediaChanged, on: Arc<AtomicBool>) -> Result<(), String> {
    let mut messages = events()?;
    std::thread::Builder::new()
        .name("media-events".into())
        .spawn(move || {
            loop {
                for message in messages.by_ref() {
                    if !on.load(Ordering::Relaxed) {
                        return;
                    }
                    let Ok(message) = message else { break };
                    if message.message_type() == zbus::message::Type::Signal {
                        changed();
                    }
                }
                // The connection ended: listen again, and look once for what
                // changed meanwhile.
                messages = loop {
                    std::thread::sleep(super::BUS_AGAIN);
                    if !on.load(Ordering::Relaxed) {
                        return;
                    }
                    if let Ok(new) = events() {
                        break new;
                    }
                };
                changed();
            }
        })
        .map(drop)
        .map_err(|e| e.to_string())
}

impl MediaSessions for LinuxMediaSessions {
    fn watch(&self, changed: MediaChanged) -> Result<(), String> {
        self.unwatch();
        let on = Arc::new(AtomicBool::new(true));
        listen(changed, on.clone())?;
        self.lock().watching = Some(on);
        Ok(())
    }

    fn unwatch(&self) {
        let mut state = self.lock();
        if let Some(on) = state.watching.take() {
            on.store(false, Ordering::Relaxed);
        }
        state.bus = None;
    }

    fn current(&self) -> Result<Option<MediaSnapshot>, String> {
        match Self::choose(&mut self.lock())? {
            Some((bus, name)) => read(&bus, &name).map(Some),
            None => Ok(None),
        }
    }

    /// Only pictures on this computer; most browsers write one there. An
    /// internet address is not fetched: a web page could name any address.
    fn thumbnail(&self) -> Option<Vec<u8>> {
        let (bus, name) = Self::choose(&mut self.lock()).ok()??;
        let meta: Metadata = player(&bus, &name).ok()?.get_property("Metadata").ok()?;
        let path = file_of_address(&text(&meta, "mpris:artUrl"))?;
        let size = path.metadata().ok().filter(|m| m.is_file())?.len();
        if size == 0 || size > MAX_ART_BYTES as u64 {
            return None;
        }
        std::fs::read(path).ok()
    }

    fn control(&self, request: MediaRequest) -> Result<(), String> {
        let (bus, name) = Self::choose(&mut self.lock())?.ok_or("nothing is playing")?;
        let p = player(&bus, &name)?;
        let call = |method: &str| p.call_method(method, &()).map(drop).map_err(|e| e.to_string());
        match request {
            MediaRequest::PlayPause => call("PlayPause"),
            MediaRequest::Play => call("Play"),
            MediaRequest::Pause => call("Pause"),
            MediaRequest::Next => call("Next"),
            MediaRequest::Previous => call("Previous"),
            MediaRequest::Stop => call("Stop"),
            MediaRequest::Seek { ms } => {
                let to = i64::try_from(ms).unwrap_or(i64::MAX).saturating_mul(1_000);
                let meta: Metadata = p.get_property("Metadata").unwrap_or_default();
                let track = meta.get("mpris:trackid").and_then(|v| v.try_clone().ok());
                match track.and_then(|v| OwnedObjectPath::try_from(v).ok()) {
                    Some(track) => p.call_method("SetPosition", &(track, to)),
                    // No track ID: move by the difference instead.
                    None => p.call_method("Seek", &(to - p.get_property::<i64>("Position").unwrap_or(0))),
                }
                .map(drop)
                .map_err(|e| e.to_string())
            }
        }
    }
}

/// Every player's sound, for "one sound at a time".
pub struct LinuxSounds;

fn playing_now(bus: &Connection) -> Result<Vec<String>, String> {
    let plays = |n: &String| player(bus, n).is_ok_and(|p| state(&p) == PlaybackState::Playing);
    Ok(players(bus)?.into_iter().filter(plays).collect())
}

impl Sounds for LinuxSounds {
    fn playing(&self) -> Result<Vec<String>, String> {
        let bus = connect()?;
        Ok(playing_now(&bus)?.iter().map(|n| source(&bus, n)).collect())
    }

    fn pause_all(&self) -> Result<(), String> {
        let bus = connect()?;
        let paused = |n: &String| player(&bus, n).is_ok_and(|p| p.call_method("Pause", &()).is_ok());
        let refused = playing_now(&bus)?.iter().filter(|n| !paused(n)).count();
        if refused > 0 { Err(format!("{refused} player(s) did not pause")) } else { Ok(()) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_without_the_instance() {
        assert_eq!(short_name("org.mpris.MediaPlayer2.firefox.instance_1_23"), "firefox");
        assert_eq!(short_name("org.mpris.MediaPlayer2.chromium.instance42"), "chromium");
        assert_eq!(short_name("org.mpris.MediaPlayer2.spotify"), "spotify");
    }

    #[test]
    fn the_playing_one_wins_and_the_last_one_stays() {
        use PlaybackState::{Paused, Playing, Stopped};
        let p = |n: &str, s| (n.to_string(), s);
        assert_eq!(pick(&[p("a", Paused), p("b", Playing)], Some("a")), Some("b"));
        assert_eq!(pick(&[p("a", Playing), p("b", Playing)], Some("b")), Some("b"));
        assert_eq!(pick(&[p("a", Paused), p("b", Paused)], Some("b")), Some("b"));
        assert_eq!(pick(&[p("a", Stopped)], Some("a")), None);
    }

    #[test]
    fn only_pictures_on_this_computer() {
        assert_eq!(file_of_address("file:///tmp/a%20b.png"), Some("/tmp/a b.png".into()));
        assert_eq!(file_of_address("https://example.com/a.png"), None);
        assert_eq!(file_of_address("file://server/a.png"), None);
        assert_eq!(file_of_address("file:///a%2"), None);
    }

    #[test]
    fn a_timeline_needs_a_length() {
        let t = timeline(61_500_000, Some(215_000_000), Some(5)).unwrap();
        assert_eq!((t.position_ms, t.duration_ms, t.at_unix_ms), (61_500, 215_000, Some(5)));
        assert_eq!(timeline(9_000_000, Some(2_000_000), None).unwrap().position_ms, 2_000);
        assert_eq!(timeline(1, None, None), None);
        assert_eq!(timeline(1, Some(0), None), None);
    }
}
