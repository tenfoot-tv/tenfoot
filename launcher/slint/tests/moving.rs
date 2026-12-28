//! The moving background behind the home screens (plan amendment "One
//! moving-background layer"): each home screen's setting "Background" picks
//! its picture, rain or a visualizer; it moves only on the home screen with
//! no app in front, never in Lite mode, and a visualizer's scene and the
//! daemon's listening exist only while it moves. With the stress test the
//! owner asked for: keys pressed fast, the background switched, apps and the
//! visualizer opened and closed quickly; nothing is left running behind an
//! app, and listening is always on exactly when something needs it.
//!
//!   cargo test -p tenfoot-ui --test moving
//!
//! `moving_pictures` (ignored) draws Dream, Canyon and the rain behind a few
//! home screens. Pictures go to shots/slint/moving/ or `TENFOOT_SHOTS_DIR`.
//!
//!   cargo test -p tenfoot-ui --test moving -- --ignored

mod common;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use launcher_core::protocol::{Action, DaemonMessage, SessionState, UiMessage, VisualiserRequest};
use slint::ComponentHandle;
use tenfoot_ui::app::AppRc;
use tenfoot_ui::{MovingState, ScreensaverState};

fn set_background(app: &AppRc, home: &str, kind: &str) {
    set_option(app, home, "background", kind);
}

fn set_option(app: &AppRc, home: &str, option: &str, value: &str) {
    let list = BTreeMap::from([(option.to_string(), value.to_string())]);
    let options = BTreeMap::from([(home.to_string(), list)]);
    app.borrow_mut().receive(DaemonMessage::ShellSettings { options, skins: BTreeMap::new() });
    common::settle();
}

fn act(app: &AppRc, action: Action) {
    app.borrow_mut().action(action);
    common::settle();
}

/// (kind, may move, a visualizer's scene exists)
fn now(app: &AppRc) -> (String, bool, bool) {
    app.borrow().moving_now()
}

/// Whether the daemon was last asked to listen.
fn listening(app: &AppRc) -> bool {
    app.borrow()
        .sent()
        .iter()
        .rev()
        .find_map(|m| match m {
            UiMessage::Visualiser(VisualiserRequest::Listen { on }) => Some(*on),
            _ => None,
        })
        .unwrap_or(false)
}

fn frame_width(app: &AppRc) -> u32 {
    app.borrow().ui().global::<MovingState>().get_frame().size().width
}

fn saver<T>(app: &AppRc, read: impl Fn(&ScreensaverState) -> T) -> T {
    let a = app.borrow();
    read(&a.ui().global::<ScreensaverState>())
}

/// Minutes go by without a key.
fn wait_minutes(minutes: u64) {
    for _ in 0..minutes * 2 {
        i_slint_backend_testing::mock_elapsed_time(std::time::Duration::from_secs(30));
        slint::platform::update_timers_and_animations();
    }
    common::settle();
}

fn in_front(app: &AppRc, open: bool) {
    let state = if open { SessionState::App { app_ids: vec!["youtube".into()] } } else { SessionState::Home };
    app.borrow_mut().receive(DaemonMessage::State { state });
    common::settle();
}

#[test]
fn background_moves_only_on_home_and_stress() {
    common::init();
    let app = common::app();
    let home = app.borrow().home_screen();
    act(&app, Action::Home);

    // The picture by default: nothing moves, nothing listens.
    assert_eq!(now(&app), ("picture".into(), true, false));
    assert!(!listening(&app));

    // Dream: a scene, pictures, and the daemon listens.
    set_background(&app, home, "dream");
    assert_eq!(now(&app), ("dream".into(), true, true));
    assert!(listening(&app));
    common::settle();
    assert!(frame_width(&app) > 0, "Dream draws behind the home screen");

    // A key wakes it.
    let before = app.borrow().ui().global::<MovingState>().get_wake();
    act(&app, Action::Right);
    assert_ne!(app.borrow().ui().global::<MovingState>().get_wake(), before);

    // Settings over it: nothing runs behind.
    app.borrow_mut().open("settings", "");
    common::settle();
    assert_eq!(now(&app), ("dream".into(), false, false));
    assert!(!listening(&app));
    act(&app, Action::Home);
    assert_eq!(now(&app), ("dream".into(), true, true));
    assert!(listening(&app));

    // The visualizer screen keeps listening; back home, the background does.
    app.borrow_mut().open("visualiser", "");
    common::settle();
    assert!(!now(&app).2);
    assert!(listening(&app), "the visualizer listens for itself");
    act(&app, Action::Back);
    assert_eq!(app.borrow().current_screen(), home);
    assert_eq!(now(&app), ("dream".into(), true, true));
    assert!(listening(&app));

    // An app in front: nothing runs behind it.
    in_front(&app, true);
    assert_eq!(now(&app), ("dream".into(), false, false));
    assert!(!listening(&app));
    in_front(&app, false);
    assert_eq!(now(&app), ("dream".into(), true, true));

    // Lite mode: still.
    app.borrow_mut().set_display(common::display(true, 1.0));
    assert_eq!(now(&app), ("dream".into(), false, false));
    app.borrow_mut().set_display(common::display(false, 1.0));
    assert_eq!(now(&app), ("dream".into(), true, true));

    // Rain and Canyon.
    set_background(&app, home, "rain");
    assert_eq!(now(&app), ("rain".into(), true, false));
    assert!(!listening(&app));
    set_background(&app, home, "canyon");
    assert_eq!(now(&app), ("canyon".into(), true, true));
    common::settle();
    assert!(frame_width(&app) > 0, "Canyon draws behind the home screen");

    // The vibing cat nods by itself, and listens for the beat.
    set_background(&app, home, "cat");
    assert_eq!(now(&app), ("cat".into(), true, true));
    assert!(listening(&app));
    let nods: Vec<f32> = (0..6)
        .map(|_| {
            common::settle();
            app.borrow().ui().global::<MovingState>().get_nod()
        })
        .collect();
    assert!(nods.iter().any(|n| *n > 0.2) && nods.iter().any(|n| *n < 0.8), "its head moves: {nods:?}");

    // ----- The screensaver -----
    set_background(&app, home, "picture");
    assert_eq!(saver(&app, |s| s.get_minutes()), 0, "off by default");
    wait_minutes(11);
    assert!(!saver(&app, |s| s.get_active()));
    set_option(&app, home, "screensaver", "logo-2");
    assert_eq!(saver(&app, |s| s.get_minutes()), 2);
    wait_minutes(1);
    assert!(!saver(&app, |s| s.get_active()), "not before its minutes");
    wait_minutes(2);
    assert!(saver(&app, |s| s.get_active()), "after two minutes without a key");
    // The key only ends it: the focus stays where it was.
    let before = app.borrow().focused();
    act(&app, Action::Right);
    assert!(!saver(&app, |s| s.get_active()));
    assert_eq!(app.borrow().focused(), before, "the key that ends it does nothing else");
    act(&app, Action::Right);
    assert_ne!(app.borrow().focused(), before, "the next key works again");
    // Bunchie bounces the same way; the logo's cat stays the first choice.
    assert!(!saver(&app, |s| s.get_bunchie()));
    set_option(&app, home, "screensaver", "bunchie-5");
    assert_eq!(saver(&app, |s| (s.get_minutes(), s.get_bunchie())), (5, true));
    wait_minutes(6);
    assert!(saver(&app, |s| s.get_active()), "after five minutes without a key");
    act(&app, Action::Right);
    assert!(!saver(&app, |s| s.get_active()), "a key ends it");
    set_option(&app, home, "screensaver", "logo-2");
    assert!(!saver(&app, |s| s.get_bunchie()));
    // Never while an app is in front.
    in_front(&app, true);
    wait_minutes(5);
    assert!(!saver(&app, |s| s.get_active()));
    in_front(&app, false);
    // Nor over Settings.
    app.borrow_mut().open("settings", "");
    wait_minutes(5);
    assert!(!saver(&app, |s| s.get_active()));
    act(&app, Action::Home);
    set_option(&app, home, "screensaver", "off");

    // ----- The stress test -----
    let kinds = ["picture", "rain", "dream", "canyon", "cat"];
    let keys = [Action::Right, Action::Down, Action::Left, Action::Up, Action::Right, Action::Ok];
    let mut seed: u32 = 7;
    let mut next = |n: u32| {
        seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        (seed >> 16) % n
    };
    for round in 0..300 {
        let op = next(9);
        // Screens open from Home, as the remote opens them. (Settings over
        // the open visualizer leaves it listening under Settings: the
        // visualizer's own behaviour, not the background's.)
        let op = if (op == 1 || op == 2) && app.borrow().current_screen() != home { 6 } else { op };
        match op {
            0 => set_background(&app, home, kinds[next(5) as usize]),
            1 => app.borrow_mut().open("visualiser", ""),
            2 => app.borrow_mut().open("settings", ""),
            3 => in_front(&app, true),
            4 => in_front(&app, false),
            5 => act(&app, Action::Home),
            6 => act(&app, Action::Back),
            _ => {
                // Keys faster than a frame.
                for _ in 0..5 {
                    app.borrow_mut().action(keys[next(keys.len() as u32) as usize]);
                }
                slint::platform::update_timers_and_animations();
            }
        }
        if round % 3 == 0 {
            common::settle();
        }
        let (kind, shown, scene) = now(&app);
        let a = app.borrow();
        let on_home = a.current_screen() == home && a.visible();
        let drawn = kind == "dream" || kind == "canyon" || kind == "cat";
        assert_eq!(shown, on_home, "round {round}: moves only on home with no app in front");
        assert_eq!(scene, drawn && shown, "round {round}: a scene only while it moves");
        drop(a);
        let wanted = scene || app.borrow().current_screen() == "visualiser";
        assert_eq!(listening(&app), wanted, "round {round}: listening exactly when needed");
    }
}

// ----- Pictures -----

fn out_dir() -> PathBuf {
    let dir = std::env::var_os("TENFOOT_SHOTS_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../shots/slint/moving"));
    std::fs::create_dir_all(&dir).expect("the pictures folder");
    dir
}

fn save(app: &AppRc, out: &Path, name: &str) {
    let buf = app.borrow().ui().window().take_snapshot().expect("a snapshot");
    let file = std::fs::File::create(out.join(format!("{name}.png"))).expect("the picture file");
    let mut enc = png::Encoder::new(std::io::BufWriter::new(file), buf.width(), buf.height());
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header().and_then(|mut w| w.write_image_data(buf.as_bytes())).expect("the picture is written");
}

#[test]
#[ignore = "writes pictures; run with --ignored"]
fn moving_pictures() {
    common::init();
    let out = out_dir();
    let app = common::app();
    for shell in ["living-room", "crossbar", "nebula", "blue-bar", "pop-sticker"] {
        app.borrow_mut().set_home(shell);
        common::settle();
        act(&app, Action::Home);
        let home = app.borrow().home_screen();
        for kind in ["dream", "canyon", "rain", "cat"] {
            set_background(&app, home, kind);
            for _ in 0..6 {
                common::settle();
            }
            save(&app, &out, &format!("{shell}-{kind}"));
        }
        set_background(&app, home, "picture");
    }
    // The screensaver, a few moments in.
    let home = app.borrow().home_screen();
    set_option(&app, home, "screensaver", "logo-2");
    wait_minutes(3);
    for _ in 0..8 {
        common::settle();
    }
    save(&app, &out, "screensaver");
    act(&app, Action::Right);
    set_option(&app, home, "screensaver", "bunchie-2");
    wait_minutes(3);
    for _ in 0..8 {
        common::settle();
    }
    save(&app, &out, "screensaver-bunchie");
    // A short film of it, picture by picture: TENFOOT_SAVER_FILM names the folder.
    if let Some(film) = std::env::var_os("TENFOOT_SAVER_FILM").map(PathBuf::from) {
        std::fs::create_dir_all(&film).expect("the film's folder");
        for frame in 0..360 {
            i_slint_backend_testing::mock_elapsed_time(std::time::Duration::from_millis(33));
            slint::platform::update_timers_and_animations();
            save(&app, &film, &format!("{frame:04}"));
        }
    }
}
