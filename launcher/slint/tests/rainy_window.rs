//! The Rainy Window home screen (the owner's design, final HTML re-sent 13
//! December 2026) with the remote: Home lands on the first app, Left and
//! Right go along the dock and stop at its ends, Down reaches Settings under
//! the dock and Up comes back to the app, many apps slide to keep the focused
//! one in view; and the rain: on by default, off with the shell's setting,
//! never in Lite mode or with movement off. The shell contract test covers
//! the rest (every item reachable, one ring, Lite, text sizes, the mouse).
//!
//!   cargo test -p tenfoot-ui --test rainy_window
//!
//! `rainy_window_pictures` (ignored) draws the design with its app names
//! (DEMO data): the default, Lite, 1.5x and 2x text, Settings focused, every
//! focus style, the rain on, and many apps. Pictures go to
//! shots/slint/rainy-window/ or `TENFOOT_SHOTS_DIR`.
//!
//!   cargo test -p tenfoot-ui --test rainy_window -- --ignored

mod common;
mod random;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use i_slint_backend_testing::ElementHandle;
use launcher_core::protocol::{Action, DaemonMessage, UiMessage};
use slint::{ComponentHandle, Model};
use tenfoot_ui::app::{AppRc, Options};
use tenfoot_ui::{HomeData, RainyWindowState};

const ID: &str = "rainy-window";
const SETTINGS: &str = "rainy-window-settings";

/// Six apps in three rows: more than the dock's five across.
const ROWS: &[(&str, &[&str])] =
    &[("Watch", &["YouTube", "Jellyfin", "Stremio"]), ("Listen", &["Spotify", "Bandcamp"]), ("Play", &["Steam"])];

/// The design's five, as app names.
const OWNER_ROWS: &[(&str, &[&str])] = &[("Home", &["Movies", "Music", "Games", "Photos", "Web"])];

/// Many apps, and a name too long for a tile.
const MANY_ROWS: &[(&str, &[&str])] = &[
    ("Watch", &["YouTube", "Jellyfin", "Stremio", "The Roku Channel", "Netflix", "Plex", "Kodi", "Pluto TV", "Tubi"]),
    ("Listen", &["Spotify", "Aleksandra Wiśniewska-Kowalczyk's Films", "Bandcamp"]),
];

fn act(app: &AppRc, action: Action) {
    app.borrow_mut().action(action);
    common::settle();
    app.borrow_mut().refresh_focus(false);
}

fn focused(app: &AppRc) -> String {
    app.borrow().focused().unwrap_or_default()
}

fn state<T>(app: &AppRc, read: impl Fn(&RainyWindowState) -> T) -> T {
    let a = app.borrow();
    read(&a.ui().global::<RainyWindowState>())
}

fn on_rainy_window(app: &AppRc, text: f64, lite: bool) {
    {
        let mut a = app.borrow_mut();
        a.set_display(common::display(lite, text));
        a.set_home(ID);
    }
    common::settle();
    app.borrow_mut().refresh_focus(false);
    act(app, Action::Home);
}

/// What the daemon says after storing the shell's settings.
fn set_rain(app: &AppRc, on: bool) {
    let list = BTreeMap::from([("rain".to_string(), if on { "on" } else { "off" }.to_string())]);
    let options = BTreeMap::from([(ID.to_string(), list)]);
    app.borrow_mut().receive(DaemonMessage::ShellSettings { options, skins: BTreeMap::new() });
    common::settle();
}

/// Is the focused item wholly on the screen?
fn focused_in_view(app: &AppRc) -> bool {
    let id = focused(app);
    app.borrow().items().iter().find(|i| i.id == id).is_some_and(|i| {
        let (w, h) = (common::SIZE.0 as f32, common::SIZE.1 as f32);
        i.rect.x >= 0.0 && i.rect.x + i.rect.width <= w && i.rect.y >= 0.0 && i.rect.y + i.rect.height <= h
    })
}

fn rect_of(app: &AppRc, id: &str) -> (f32, f32, f32, f32) {
    let a = app.borrow();
    let r = a.items().iter().find(|i| i.id == id).map(|i| i.rect).expect("the item is on the screen");
    (r.x, r.y, r.width, r.height)
}

#[test]
fn rainy_window_with_the_remote() {
    common::init();
    let rig = random::Rig::named(ROWS, Options::default());
    let app = &rig.app;
    for (text, lite) in [(1.0, false), (1.0, true), (1.5, false), (2.0, false)] {
        on_rainy_window(app, text, lite);
        let what = format!("{text}x{}", if lite { " lite" } else { "" });
        assert_eq!(focused(app), "tile-0-0", "{what}: Home lands on the first app");
        assert_eq!(state(app, |s| s.get_tiles().row_count()), 6, "{what}: every app once");
        // Left at the start stays; Right goes along the dock.
        act(app, Action::Left);
        assert_eq!(focused(app), "tile-0-0", "{what}: Left from the first app");
        for (i, name) in ["Jellyfin", "Stremio", "Spotify", "Bandcamp", "Steam"].iter().enumerate() {
            act(app, Action::Right);
            assert_eq!(focused(app), format!("tile-0-{}", i + 1), "{what}: Right to {name}");
            assert_eq!(state(app, |s| s.get_active()), i as i32 + 1, "{what}: {name}");
            assert!(focused_in_view(app), "{what}: {name} is in view");
        }
        act(app, Action::Right);
        assert_eq!(focused(app), "tile-0-5", "{what}: Right from the last app stays");
        // Down to Settings under the dock, Up back to the app.
        act(app, Action::Down);
        assert_eq!(focused(app), SETTINGS, "{what}: Down from an app");
        assert_eq!(state(app, |s| s.get_active()), -1, "{what}: no app focused");
        let (_, sy, _, _) = rect_of(app, SETTINGS);
        act(app, Action::Up);
        assert_eq!(focused(app), "tile-0-5", "{what}: Up from Settings");
        let (_, ty, _, th) = rect_of(app, "tile-0-5");
        assert!(sy >= ty + th, "{what}: Settings sits under the dock");
        // Home from Settings.
        assert!(common::focus(app, SETTINGS));
        act(app, Action::Home);
        assert_eq!(focused(app), "tile-0-0", "{what}: Home");
        assert!(app.borrow().sent().iter().any(|m| matches!(m, UiMessage::Home)), "{what}: Home tells the daemon");
        // OK on Settings opens it.
        assert!(common::focus(app, SETTINGS));
        act(app, Action::Ok);
        assert_eq!(app.borrow().current_screen(), "settings", "{what}");
        act(app, Action::Home);
    }

    // Many apps: every one reachable going right, and the focused one in view.
    let rig = random::Rig::named(MANY_ROWS, Options::default());
    let app = &rig.app;
    for text in [1.0, 2.0] {
        on_rainy_window(app, text, false);
        let count = state(app, |s| s.get_tiles().row_count());
        assert_eq!(count, 12, "{text}x");
        for i in 1..count {
            act(app, Action::Right);
            assert_eq!(focused(app), format!("tile-0-{i}"), "{text}x");
            assert!(focused_in_view(app), "{text}x: tile-0-{i} is in view");
        }
        act(app, Action::Home);
        assert!(focused_in_view(app), "{text}x: back at the start, in view");
    }
}

#[test]
fn the_dock_is_five_across_at_the_bottom() {
    common::init();
    let rig = random::Rig::named(OWNER_ROWS, Options::default());
    let app = &rig.app;
    on_rainy_window(app, 1.0, false);
    let (x0, y0, w, h) = rect_of(app, "tile-0-0");
    let (x4, y4, w4, _) = rect_of(app, "tile-0-4");
    // The design at 1920 x 1080: 64 px margins, 24 px apart, 160 px tall.
    assert!((x0 - 64.0).abs() < 1.0, "the first tile at the left margin: {x0}");
    assert!((x4 + w4 - (1920.0 - 64.0)).abs() < 1.0, "the fifth at the right margin: {}", x4 + w4);
    assert!((h - 160.0).abs() < 1.0, "160 px tall: {h}");
    assert!((w - (1920.0 - 128.0 - 4.0 * 24.0) / 5.0).abs() < 1.0, "five across: {w}");
    assert_eq!(y0, y4, "one line");
    assert!(y0 + h > 1080.0 * 0.8, "at the bottom: {y0}");
}

/// How many layers of rain are drawn now.
fn rain_layers(app: &AppRc) -> usize {
    let a = app.borrow();
    ElementHandle::find_by_element_type_name(a.ui(), "RainLayer").count()
}

#[test]
fn the_rain_falls_unless_it_is_off_or_movement_is() {
    common::init();
    let rig = random::Rig::named(OWNER_ROWS, Options::default());
    let app = &rig.app;
    on_rainy_window(app, 1.0, false);
    assert!(state(app, |s| s.get_rain()), "on by default (owner, 26 December 2026)");
    assert!(rain_layers(app) > 0, "and it falls");
    // A key wakes it (its five minutes start over).
    let before = state(app, |s| s.get_wake());
    act(app, Action::Right);
    assert_ne!(state(app, |s| s.get_wake()), before, "a key wakes the rain");
    // Less movement and Lite mode win over the setting.
    let mut still = common::display(false, 1.0);
    still.reduce_motion = true;
    app.borrow_mut().set_display(still);
    common::settle();
    assert_eq!(rain_layers(app), 0, "no rain with movement off");
    on_rainy_window(app, 1.0, true);
    assert_eq!(rain_layers(app), 0, "no rain in Lite mode");
    // Off stays off.
    on_rainy_window(app, 1.0, false);
    set_rain(app, false);
    assert!(!state(app, |s| s.get_rain()), "off with the shell's setting");
    assert_eq!(rain_layers(app), 0, "nothing falls");
}

// ----- Pictures -----

fn out_dir() -> PathBuf {
    let dir = std::env::var_os("TENFOOT_SHOTS_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../shots/slint/rainy-window"));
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

/// The time and the weather of the owner's picture.
fn owners_top_line(app: &AppRc) {
    let a = app.borrow();
    let home = a.ui().global::<HomeData>();
    home.set_has_weather(true);
    home.set_temperature("12°C".into());
    home.set_time("19:42".into());
    home.set_period("".into());
    a.ui().global::<RainyWindowState>().set_weather_words("Rain".into());
}

#[test]
#[ignore = "writes pictures; run with --ignored"]
fn rainy_window_pictures() {
    common::init();
    let out = out_dir();
    let rig = random::Rig::named(OWNER_ROWS, Options::default());
    let app = &rig.app;
    for (name, text, lite) in
        [("1x", 1.0, false), ("lite-1x", 1.0, true), ("1.5x", 1.0 * 1.5, false), ("2x", 2.0, false)]
    {
        on_rainy_window(app, text, lite);
        owners_top_line(app);
        common::settle();
        save(app, &out, &format!("rainy-window-DEMO-{name}"));
        assert!(common::focus(app, SETTINGS));
        save(app, &out, &format!("rainy-window-DEMO-settings-{name}"));
    }
    for (style_name, style) in common::FOCUS_STYLES {
        on_rainy_window(app, 1.0, false);
        owners_top_line(app);
        common::set_focus_style(app, style);
        assert!(common::focus(app, "tile-0-1"));
        save(app, &out, &format!("rainy-window-DEMO-focus-{style_name}"));
    }
    common::set_focus_style(app, tenfoot_ui::FocusStyle::Lift);

    // The rain on: a frame of it.
    on_rainy_window(app, 1.0, false);
    owners_top_line(app);
    set_rain(app, true);
    std::thread::sleep(std::time::Duration::from_millis(400));
    common::settle();
    save(app, &out, "rainy-window-DEMO-rain");
    set_rain(app, false);

    // Many apps: the dock slides.
    let rig = random::Rig::named(MANY_ROWS, Options::default());
    let app = &rig.app;
    on_rainy_window(app, 1.0, false);
    owners_top_line(app);
    assert!(common::focus(app, "tile-0-9"));
    save(app, &out, "rainy-window-DEMO-many-1x");
}
