//! The Split Horizon home screens (the owner's design, Standard and Minimal)
//! with the remote: Home lands on the first app, Left and Right go along the
//! row and stop at its ends, Up reaches the gear and Down comes back to the
//! app, many apps slide to keep the focused one in view; the row's sizes at
//! 1920 x 1080; Minimal shows no weather line and no drawn pictures. The
//! shell contract test covers the rest (every item reachable, one ring,
//! Lite, text sizes, the mouse).
//!
//!   cargo test -p tenfoot-ui --test split_horizon
//!
//! `split_horizon_pictures` (ignored) draws both versions with the design's
//! app names (DEMO data): the default, Lite, 1.5x and 2x text, the gear
//! focused, every focus style, and many apps. Pictures go to
//! shots/slint/split-horizon/ or `TENFOOT_SHOTS_DIR`.
//!
//!   cargo test -p tenfoot-ui --test split_horizon -- --ignored

mod common;
mod random;

use std::path::{Path, PathBuf};

use launcher_core::protocol::{Action, UiMessage};
use launcher_core::weather::WeatherKind;
use slint::{ComponentHandle, Model};
use tenfoot_ui::app::{AppRc, Options};
use tenfoot_ui::icons::{self, WeatherInk};
use tenfoot_ui::{HomeData, SplitHorizonState};

const STANDARD: &str = "split-horizon";
const MINIMAL: &str = "horizon-minimal";
const SETTINGS: &str = "split-horizon-settings";

/// Six apps in three rows: more than the row's five across.
const ROWS: &[(&str, &[&str])] =
    &[("Watch", &["YouTube", "Jellyfin", "Stremio"]), ("Listen", &["Spotify", "Bandcamp"]), ("Play", &["Steam"])];

/// The design's five, as app names.
const OWNER_ROWS: &[(&str, &[&str])] = &[("Home", &["Movies", "Music", "Arcade", "Gallery", "Web"])];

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

fn state<T>(app: &AppRc, read: impl Fn(&SplitHorizonState) -> T) -> T {
    let a = app.borrow();
    read(&a.ui().global::<SplitHorizonState>())
}

fn on_split_horizon(app: &AppRc, shell: &str, text: f64, lite: bool) {
    {
        let mut a = app.borrow_mut();
        a.set_display(common::display(lite, text));
        a.set_home(shell);
    }
    common::settle();
    app.borrow_mut().refresh_focus(false);
    act(app, Action::Home);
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
fn split_horizon_with_the_remote() {
    common::init();
    let rig = random::Rig::named(ROWS, Options::default());
    let app = &rig.app;
    for shell in [STANDARD, MINIMAL] {
        for (text, lite) in [(1.0, false), (1.0, true), (1.5, false), (2.0, false)] {
            on_split_horizon(app, shell, text, lite);
            let what = format!("{shell} {text}x{}", if lite { " lite" } else { "" });
            assert_eq!(focused(app), "tile-0-0", "{what}: Home lands on the first app");
            assert_eq!(state(app, |s| s.get_tiles().row_count()), 6, "{what}: every app once");
            assert_eq!(state(app, |s| s.get_minimal()), shell == MINIMAL, "{what}");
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
            // Up to the gear at the top right, Down back to the app.
            act(app, Action::Up);
            assert_eq!(focused(app), SETTINGS, "{what}: Up from an app");
            assert_eq!(state(app, |s| s.get_active()), -1, "{what}: no app focused");
            let (_, sy, _, sh) = rect_of(app, SETTINGS);
            for key in [Action::Up, Action::Right, Action::Left] {
                act(app, key);
                assert_eq!(focused(app), SETTINGS, "{what}: {key:?} from the gear stays");
            }
            act(app, Action::Down);
            assert_eq!(focused(app), "tile-0-5", "{what}: Down from the gear");
            let (_, ty, _, _) = rect_of(app, "tile-0-5");
            assert!(sy + sh <= ty, "{what}: the gear sits above the row");
            // Home from the gear.
            assert!(common::focus(app, SETTINGS));
            act(app, Action::Home);
            assert_eq!(focused(app), "tile-0-0", "{what}: Home");
            assert!(app.borrow().sent().iter().any(|m| matches!(m, UiMessage::Home)), "{what}: Home tells the daemon");
            // OK on the gear opens Settings.
            assert!(common::focus(app, SETTINGS));
            act(app, Action::Ok);
            assert_eq!(app.borrow().current_screen(), "settings", "{what}");
            act(app, Action::Home);
        }
    }

    // Many apps: every one reachable going right, and the focused one in view.
    let rig = random::Rig::named(MANY_ROWS, Options::default());
    let app = &rig.app;
    for text in [1.0, 2.0] {
        on_split_horizon(app, STANDARD, text, false);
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
fn the_row_is_five_tall_tiles_across() {
    common::init();
    let rig = random::Rig::named(OWNER_ROWS, Options::default());
    let app = &rig.app;
    on_split_horizon(app, STANDARD, 1.0, false);
    // The focused first tile grows 5 %; the second shows the resting size.
    let (x1, y1, w, h) = rect_of(app, "tile-0-1");
    let (x4, y4, w4, _) = rect_of(app, "tile-0-4");
    let (x0, _, w0, _) = rect_of(app, "tile-0-0");
    // The design at 1920 x 1080: 100 px margins, 64 px apart, 1.52 times as
    // tall as wide.
    let rest = (1920.0 - 200.0 - 4.0 * 64.0) / 5.0;
    assert!((w - rest).abs() < 1.0, "five across: {w}");
    assert!((h - rest * 1.52).abs() < 1.5, "tall: {h}");
    assert!((x4 + w4 - (1920.0 - 100.0)).abs() < 1.0, "the fifth at the right margin: {}", x4 + w4);
    assert!((x1 - (100.0 + rest + 64.0)).abs() < 1.0, "64 px apart: {x1}");
    assert_eq!(y1, y4, "one line");
    // (The names have room for two lines at every size, so the row sits a
    // line higher than the design's one-line names put it.)
    assert!(y1 > 1080.0 * 0.38 && y1 + h < 1080.0 * 0.9, "in the lower half, names under it: {y1}");
    assert!((w0 / w - 1.05).abs() < 0.01, "the focused tile grows 5 %: {}", w0 / w);
    assert!((x0 + w0 / 2.0 - (100.0 + rest / 2.0)).abs() < 1.0, "around its middle");
}

#[test]
fn minimal_has_only_the_clock_and_the_row() {
    common::init();
    let rig = random::Rig::named(OWNER_ROWS, Options::default());
    let app = &rig.app;
    {
        let a = app.borrow();
        let home = a.ui().global::<HomeData>();
        home.set_has_weather(true);
        home.set_temperature("64°F".into());
    }
    on_split_horizon(app, STANDARD, 1.0, false);
    assert_eq!(state(app, |s| s.get_slot_clock()), "clock");
    assert_eq!(state(app, |s| s.get_slot_line()), "weather", "Standard: the weather line");
    on_split_horizon(app, MINIMAL, 1.0, false);
    assert_eq!(state(app, |s| s.get_slot_clock()), "clock");
    assert_eq!(state(app, |s| s.get_slot_line()), "", "Minimal: no weather line");
    assert!(state(app, |s| s.get_minimal()), "Minimal: plain tiles");
}

// ----- Pictures -----

fn out_dir() -> PathBuf {
    let dir = std::env::var_os("TENFOOT_SHOTS_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../shots/slint/split-horizon"));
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
    home.set_temperature("64°F".into());
    home.set_time("8:10".into());
    home.set_period("PM".into());
    let ink = WeatherInk { text: "#ffffff", sun: "#ffffff", rain: "#ffffff" };
    home.set_now_icon(icons::image(&icons::weather(WeatherKind::Clear, &ink)));
    a.ui().global::<SplitHorizonState>().set_weather_words("Clear sky".into());
}

#[test]
#[ignore = "writes pictures; run with --ignored"]
fn split_horizon_pictures() {
    common::init();
    let out = out_dir();
    let rig = random::Rig::named(OWNER_ROWS, Options::default());
    let app = &rig.app;
    for shell in [STANDARD, MINIMAL] {
        for (name, text, lite) in [("1x", 1.0, false), ("lite-1x", 1.0, true), ("1.5x", 1.5, false), ("2x", 2.0, false)]
        {
            on_split_horizon(app, shell, text, lite);
            owners_top_line(app);
            common::settle();
            save(app, &out, &format!("{shell}-DEMO-{name}"));
            assert!(common::focus(app, SETTINGS));
            save(app, &out, &format!("{shell}-DEMO-settings-{name}"));
        }
        for (style_name, style) in common::FOCUS_STYLES {
            on_split_horizon(app, shell, 1.0, false);
            owners_top_line(app);
            common::set_focus_style(app, style);
            assert!(common::focus(app, "tile-0-1"));
            save(app, &out, &format!("{shell}-DEMO-focus-{style_name}"));
        }
        common::set_focus_style(app, tenfoot_ui::FocusStyle::Lift);
    }

    // Many apps: the row slides.
    let rig = random::Rig::named(MANY_ROWS, Options::default());
    let app = &rig.app;
    on_split_horizon(app, STANDARD, 1.0, false);
    owners_top_line(app);
    assert!(common::focus(app, "tile-0-9"));
    save(app, &out, "split-horizon-DEMO-many-1x");
}
