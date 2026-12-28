//! The Linux platform code against a real X server, window manager and session
//! bus. It opens and moves windows, so it runs only when asked, on an
//! invisible test screen:
//!
//! ```text
//! xvfb-run -a dbus-run-session -- sh -c 'openbox & sleep 1; TENFOOT_REAL_X11=1 \
//!   DBUS_SYSTEM_BUS_ADDRESS="$DBUS_SESSION_BUS_ADDRESS" cargo test -p launcherd --test real_linux -- --ignored --test-threads=1'
//! ```
#![cfg(target_os = "linux")]

use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use launcher_core::protocol::MediaRequest;
use launcherd::platform::linux::{media::LinuxMediaSessions, media::LinuxSounds, x11::X11};
use launcherd::platform::{MediaSessions, PlaybackState, Rect, Sounds};
use x11rb::connection::Connection;
use x11rb::protocol::Event;
use x11rb::protocol::xproto::{ConnectionExt as _, CreateWindowAux, EventMask, PropMode, WindowClass};
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;
use zbus::zvariant::Value;

/// These tests change windows: only on a screen made for them.
fn asked() {
    assert!(std::env::var_os("TENFOOT_REAL_X11").is_some(), "only on an invisible test screen (see the file's top)");
}

fn until(what: &str, mut done: impl FnMut() -> bool) {
    let started = Instant::now();
    while !done() {
        assert!(started.elapsed() < Duration::from_secs(5), "waited too long: {what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn open(x: &RustConnection, screen: usize, title: &str) -> u32 {
    let s = &x.setup().roots[screen];
    let w = x.generate_id().unwrap();
    let look = CreateWindowAux::new().event_mask(EventMask::KEY_PRESS);
    x.create_window(0, w, s.root, 50, 60, 400, 300, 0, WindowClass::INPUT_OUTPUT, 0, &look).unwrap();
    let atom = |n: &[u8]| x.intern_atom(false, n).unwrap().reply().unwrap().atom;
    let (name, utf8) = (atom(b"_NET_WM_NAME"), atom(b"UTF8_STRING"));
    x.change_property8(PropMode::REPLACE, w, name, utf8, title.as_bytes()).unwrap();
    let (protocols, delete) = (atom(b"WM_PROTOCOLS"), atom(b"WM_DELETE_WINDOW"));
    x.change_property32(PropMode::REPLACE, w, protocols, atom(b"ATOM"), &[delete]).unwrap();
    x.map_window(w).unwrap();
    x.flush().unwrap();
    w
}

#[test]
#[ignore = "opens windows; only on an invisible test screen"]
fn windows_are_listed_raised_made_full_screen_and_closed() {
    asked();
    let desk = X11::connect().unwrap();
    assert!(desk.has_window_manager());
    let (x, screen) = x11rb::connect(None).unwrap();
    let (a, b) = (u64::from(open(&x, screen, "Film ä")), u64::from(open(&x, screen, "Music")));
    until("both windows", || desk.windows().len() == 2);
    let film = desk.windows().into_iter().find(|w| w.id == a).unwrap();
    assert_eq!(film.title, "Film ä");
    assert_eq!(film.pid, std::process::id(), "the X server knows the process");
    assert!(film.process.starts_with("real_linux"), "{}", film.process);

    assert!(desk.raise(a) && desk.foreground() == Some(a));
    assert!(desk.raise(b) && desk.foreground() == Some(b));
    assert_eq!(desk.windows()[0].id, b, "the front one comes first");

    let tv = desk.tv_monitor();
    assert_eq!(tv, Rect { left: 0, top: 0, width: 1920, height: 1080 });
    assert!(!desk.is_fullscreen(a));
    desk.make_fullscreen(a, tv).unwrap();
    assert!(desk.is_fullscreen(a), "done when it says so, or F11 would be pressed as well");
    assert_eq!(desk.window_rect(a), Some(tv));
    desk.maximise(b).unwrap();
    until("maximised", || desk.window_rect(b).is_some_and(|r| r.width == tv.width));
    assert!(!desk.is_fullscreen(b), "it keeps its frame");

    desk.minimize(a);
    until("minimised", || desk.foreground() != Some(a));
    assert!(desk.windows().iter().any(|w| w.id == a), "still known");
    assert!(desk.raise(a), "and comes back");

    // F11 reaches the window in front and no other.
    assert!(desk.send_f11(b).is_err());
    desk.send_f11(a).unwrap();
    let mut keys = 0;
    until("F11", || {
        while let Some(event) = x.poll_for_event().unwrap() {
            keys += usize::from(matches!(event, Event::KeyPress(k) if u64::from(k.event) == a));
        }
        keys == 1
    });

    desk.close(b);
    let mut told = false;
    until("the close request", || {
        while let Some(event) = x.poll_for_event().unwrap() {
            told |= matches!(event, Event::ClientMessage(m) if u64::from(m.window) == b);
        }
        told
    });
    drop(x);
    until("all gone", || desk.windows().is_empty());
    until("nothing in front", || desk.foreground().is_none());
    assert!(!desk.raise(a));
}

/// Keys arrive while another window is in front, and also when it holds the
/// whole keyboard, as a full-screen game may.
#[test]
#[ignore = "sends keys; only on an invisible test screen"]
fn keys_arrive_while_another_program_holds_the_keyboard() {
    use launcherd::input::{InputShared, RawEvent, linux::InputReaders};
    use x11rb::protocol::xproto::GrabMode;
    use x11rb::protocol::xtest::ConnectionExt as _;
    asked();
    let (tx, rx) = std::sync::mpsc::channel();
    let readers = InputReaders::start(tx, InputShared::default()).unwrap();
    readers.set_hook(false, true);
    let (x, screen) = x11rb::connect(None).unwrap();
    let root = x.setup().roots[screen].root;
    let press = |code: u8| {
        for kind in [2, 3] {
            x.xtest_fake_input(kind, code, 0, x11rb::NONE, 0, 0, 0).unwrap();
        }
        x.flush().unwrap();
    };
    let next = || rx.recv_timeout(Duration::from_secs(3)).expect("a key");
    // The kernel's numbers plus eight: Home on a remote, then Escape.
    press(180);
    assert_eq!([next(), next()], [RawEvent::Key { vk: 0xAC, down: true }, RawEvent::Key { vk: 0xAC, down: false }]);
    x.grab_keyboard(true, root, x11rb::CURRENT_TIME, GrabMode::ASYNC, GrabMode::ASYNC).unwrap().reply().unwrap();
    press(180);
    assert_eq!([next(), next()], [RawEvent::Key { vk: 0xAC, down: true }, RawEvent::Key { vk: 0xAC, down: false }]);
    // Held: said again, which going home by holding Back counts on.
    x.xtest_fake_input(2, 9, 0, x11rb::NONE, 0, 0, 0).unwrap();
    x.flush().unwrap();
    for _ in 0..4 {
        assert_eq!(next(), RawEvent::Key { vk: 0x1B, down: true });
    }
    x.xtest_fake_input(3, 9, 0, x11rb::NONE, 0, 0, 0).unwrap();
    x.flush().unwrap();
    while next() != (RawEvent::Key { vk: 0x1B, down: false }) {}
}

/// The phone remote's pointer, keys and letters reach the window in front.
#[test]
#[ignore = "moves the pointer; only on an invisible test screen"]
fn the_phone_moves_clicks_scrolls_and_types() {
    use launcher_core::buttons::vk;
    use launcherd::platform::linux::hand::LinuxHand;
    use launcherd::platform::{HandInput, PhoneHand};
    use x11rb::protocol::xproto::ChangeWindowAttributesAux;
    asked();
    let desk = X11::connect().unwrap();
    let (x, screen) = x11rb::connect(None).unwrap();
    let window = open(&x, screen, "Page");
    let all = EventMask::KEY_PRESS | EventMask::BUTTON_PRESS;
    x.change_window_attributes(window, &ChangeWindowAttributesAux::new().event_mask(all)).unwrap();
    x.flush().unwrap();
    until("the window", || desk.windows().len() == 1);
    let tv = desk.tv_monitor();
    desk.make_fullscreen(window.into(), tv).unwrap();
    assert!(desk.raise(window.into()));

    let hand = LinuxHand::default();
    let root = x.setup().roots[screen].root;
    let pointer = || x.query_pointer(root).unwrap().reply().unwrap();
    hand.send(HandInput::Move { dx: -9_999, dy: -9_999 });
    hand.send(HandInput::Move { dx: 300, dy: 200 });
    until("the pointer", || (pointer().root_x, pointer().root_y) == (300, 200));

    hand.send(HandInput::Click);
    hand.send(HandInput::Scroll { dx: 0, dy: 60 });
    hand.send(HandInput::Scroll { dx: 0, dy: 60 });
    hand.send(HandInput::Scroll { dx: -100, dy: -120 });
    let mut buttons = Vec::new();
    until("a click, then down, up and left on the wheel", || {
        while let Some(event) = x.poll_for_event().unwrap() {
            if let Event::ButtonPress(b) = event {
                buttons.push(b.detail);
            }
        }
        buttons.len() == 4
    });
    assert_eq!(buttons, [1, 5, 4, 6]);

    // What each key means when it arrives, as a program reads it.
    hand.send(HandInput::Key(vk::UP));
    hand.send(HandInput::Text("aAé ž😀a".into()));
    hand.send(HandInput::Key(vk::ENTER));
    hand.send(HandInput::Text("b".into()));
    let mut typed = Vec::new();
    until("every letter", || {
        while let Some(event) = x.poll_for_event().unwrap() {
            if let Event::KeyPress(key) = event {
                typed.push(x.get_keyboard_mapping(key.detail, 1).unwrap().reply().unwrap().keysyms[0]);
            }
        }
        typed.len() == 10
    });
    let wanted = [0xff52, 0x61, 0x41, 0xe9, 0x20, 0x0100_017e, 0x0101_f600, 0x61, 0xff0d, 0x62];
    assert_eq!(typed, wanted);

    // The spare keys are empty again.
    let (first, last) = (x.setup().min_keycode, x.setup().max_keycode);
    until("empty keys", || {
        let map = x.get_keyboard_mapping(first, last - first + 1).unwrap().reply().unwrap();
        !map.keysyms.contains(&0x0101_f600) && !map.keysyms.contains(&0x0100_017e)
    });
    x.destroy_window(window).unwrap();
    x.flush().unwrap();
    until("gone", || desk.windows().is_empty());
}

/// A player as browsers and music programs publish one.
struct Player {
    status: Arc<Mutex<&'static str>>,
    calls: Arc<Mutex<Vec<String>>>,
}

#[zbus::interface(name = "org.mpris.MediaPlayer2.Player")]
impl Player {
    fn play_pause(&self) {
        self.calls.lock().unwrap().push("PlayPause".into());
    }
    fn pause(&self) {
        *self.status.lock().unwrap() = "Paused";
        self.calls.lock().unwrap().push("Pause".into());
    }
    fn set_position(&self, _track: zbus::zvariant::ObjectPath<'_>, to: i64) {
        self.calls.lock().unwrap().push(format!("SetPosition {to}"));
    }
    #[zbus(property)]
    fn playback_status(&self) -> String {
        self.status.lock().unwrap().to_string()
    }
    #[zbus(property)]
    fn metadata(&self) -> HashMap<String, Value<'static>> {
        HashMap::from([
            ("xesam:title".into(), "Song".into()),
            ("xesam:artist".into(), vec!["One".to_string(), "Two".to_string()].into()),
            ("mpris:length".into(), 200_000_000_i64.into()),
            ("mpris:trackid".into(), zbus::zvariant::ObjectPath::try_from("/track/1").unwrap().into()),
        ])
    }
    #[zbus(property)]
    fn position(&self) -> i64 {
        5_000_000
    }
    #[zbus(property)]
    fn can_pause(&self) -> bool {
        true
    }
    #[zbus(property)]
    fn can_seek(&self) -> bool {
        true
    }
}

#[test]
#[ignore = "needs a session bus of its own"]
fn now_playing_reads_and_controls_a_player() {
    asked();
    let (status, calls) = (Arc::new(Mutex::new("Playing")), Arc::new(Mutex::new(Vec::new())));
    let sessions = LinuxMediaSessions::default();
    let changes = Arc::new(AtomicUsize::new(0));
    let count = changes.clone();
    let watched = sessions.watch(Arc::new(move || {
        count.fetch_add(1, Ordering::SeqCst);
    }));
    watched.unwrap();
    assert_eq!(sessions.current(), Ok(None));

    let player = Player { status: status.clone(), calls: calls.clone() };
    let bus = zbus::blocking::connection::Builder::session()
        .unwrap()
        .name("org.mpris.MediaPlayer2.spotify")
        .unwrap()
        .serve_at("/org/mpris/MediaPlayer2", player)
        .unwrap()
        .build()
        .unwrap();
    until("the new player's event", || changes.load(Ordering::SeqCst) > 0);
    let now = sessions.current().unwrap().unwrap();
    assert_eq!((now.source.as_str(), now.title.as_str(), now.artist.as_str()), ("spotify", "Song", "One, Two"));
    assert_eq!(now.state, PlaybackState::Playing);
    assert!(now.can_play_pause && now.can_seek && !now.can_next);
    let t = now.timeline.unwrap();
    assert_eq!((t.position_ms, t.duration_ms), (5_000, 200_000));

    sessions.control(MediaRequest::PlayPause).unwrap();
    sessions.control(MediaRequest::Seek { ms: 90_000 }).unwrap();
    assert_eq!(LinuxSounds.playing(), Ok(vec!["spotify".to_string()]));
    LinuxSounds.pause_all().unwrap();
    assert_eq!(*calls.lock().unwrap(), ["PlayPause", "SetPosition 90000000", "Pause"]);
    assert_eq!(sessions.current().unwrap().unwrap().state, PlaybackState::Paused);
    drop(bus);
    until("the player to go", || sessions.current() == Ok(None));
}

/// One signal to every program on the bus, with a header flag that the D-Bus
/// library doesn't know: it stops reading there (RUSTSEC-2026-0724).
fn cut_everyone_off(address: &str) {
    use std::io::{Read, Write};
    let path = address.split("path=").nth(1).unwrap().split(',').next().unwrap();
    let names = zbus::blocking::connection::Builder::address(address).unwrap().build().unwrap();
    let names = zbus::blocking::fdo::DBusProxy::new(&names).unwrap().list_names().unwrap();

    let mut bus = std::os::unix::net::UnixStream::connect(path).unwrap();
    let user: String =
        rustix::process::getuid().as_raw().to_string().bytes().map(|digit| format!("{digit:02x}")).collect();
    bus.write_all(format!("\0AUTH EXTERNAL {user}\r\n").as_bytes()).unwrap();
    assert!(bus.read(&mut [0; 256]).unwrap() > 0);
    bus.write_all(b"BEGIN\r\n").unwrap();
    let hello = zbus::message::Message::method_call("/org/freedesktop/DBus", "Hello").unwrap();
    let hello = hello.interface("org.freedesktop.DBus").unwrap().destination("org.freedesktop.DBus").unwrap();
    bus.write_all(hello.build(&()).unwrap().data()).unwrap();
    for name in names.iter().filter(|n| n.starts_with(':')) {
        let signal = zbus::message::Message::signal("/x", "x.y", "Z").unwrap().destination(name.as_str()).unwrap();
        let mut bytes = signal.build(&()).unwrap().data().to_vec();
        bytes[2] |= 0x40;
        bus.write_all(&bytes).unwrap();
    }
    // Once the bus has answered, it has passed on what came before.
    let mut answer = [0; 4096];
    assert!(bus.read(&mut answer).unwrap() > 0);
    std::thread::sleep(Duration::from_millis(300));
}

#[test]
#[ignore = "needs a session bus of its own"]
fn now_playing_comes_back_after_the_bus_cut_it_off() {
    asked();
    let sessions = LinuxMediaSessions::default();
    let changes = Arc::new(AtomicUsize::new(0));
    let count = changes.clone();
    let watched = sessions.watch(Arc::new(move || {
        count.fetch_add(1, Ordering::SeqCst);
    }));
    watched.unwrap();
    cut_everyone_off(&std::env::var("DBUS_SESSION_BUS_ADDRESS").unwrap());
    // It says so once, as something may have changed meanwhile.
    let started = Instant::now();
    while changes.load(Ordering::SeqCst) == 0 {
        assert!(started.elapsed() < Duration::from_secs(15), "it did not listen again");
        std::thread::sleep(Duration::from_millis(50));
    }

    let before = changes.load(Ordering::SeqCst);
    let player = Player { status: Arc::new(Mutex::new("Playing")), calls: Arc::default() };
    let builder = zbus::blocking::connection::Builder::session().unwrap();
    let builder = builder.name("org.mpris.MediaPlayer2.spotify").unwrap();
    let _bus = builder.serve_at("/org/mpris/MediaPlayer2", player).unwrap().build().unwrap();
    until("the new player's event", || changes.load(Ordering::SeqCst) > before);
    assert_eq!(sessions.current().unwrap().unwrap().source, "spotify");
}

/// The system's sign-in service, as far as Home after wake needs it.
struct SignIn;

#[zbus::interface(name = "org.freedesktop.login1.Manager")]
impl SignIn {
    #[zbus(signal)]
    async fn prepare_for_sleep(emitter: &zbus::object_server::SignalEmitter<'_>, start: bool) -> zbus::Result<()>;
}

/// Needs `DBUS_SYSTEM_BUS_ADDRESS` to be the test's own bus, never the real one.
#[test]
#[ignore = "needs a system bus of its own"]
fn waking_is_noticed_again_after_the_bus_cut_it_off() {
    use launcherd::platform::linux::wake;
    asked();
    let session = std::env::var("DBUS_SESSION_BUS_ADDRESS").unwrap();
    let address = std::env::var("DBUS_SYSTEM_BUS_ADDRESS").expect("a system bus made for this test");
    assert_eq!(address, session, "only on the test's own bus");
    let sign_in = || {
        let builder = zbus::blocking::connection::Builder::address(address.as_str()).unwrap();
        let builder = builder.name("org.freedesktop.login1").unwrap();
        builder.serve_at("/org/freedesktop/login1", SignIn).unwrap().build().unwrap()
    };
    let woke = |bus: &zbus::blocking::Connection| {
        bus.emit_signal(
            None::<&str>,
            "/org/freedesktop/login1",
            "org.freedesktop.login1.Manager",
            "PrepareForSleep",
            &false,
        )
        .unwrap();
        std::thread::sleep(Duration::from_millis(50));
        wake::take()
    };
    let bus = sign_in();
    wake::listen();
    until("the first wake", || woke(&bus));

    cut_everyone_off(&address);
    drop(bus);
    let bus = sign_in();
    let started = Instant::now();
    while !woke(&bus) {
        assert!(started.elapsed() < Duration::from_secs(15), "it did not listen again");
    }
}
