//! The Estuary home screen (Kodi's Estuary 1:1) with the remote: Home lands
//! on the first card; Left from it goes to the side menu, where Up and Down
//! choose a row and its shelf comes to the top; Up and Down on the cards go
//! between the rows' shelves; Right, OK and Back go between menu and cards;
//! the power, settings and search buttons above the menu; many rows and apps
//! slide into view. The shell contract test covers the rest.
//!
//!   cargo test -p tenfoot-ui --test estuary
//!
//! `estuary_pictures` (ignored) draws it, to shots/slint/estuary/ or
//! `TENFOOT_SHOTS_DIR`.
//!
//!   cargo test -p tenfoot-ui --test estuary -- --ignored

mod common;
mod random;

use std::path::{Path, PathBuf};

use launcher_core::protocol::{Action, UiMessage};
use slint::{ComponentHandle, Model};
use tenfoot_ui::app::{AppRc, Options};
use tenfoot_ui::{EstuaryState, HomeData};

const SHELL: &str = "estuary";
const POWER: &str = "estuary-power";
const SETTINGS: &str = "estuary-settings";
const SEARCH: &str = "estuary-search";

fn entry(r: usize) -> String {
    format!("estuary-row-{r}")
}

const ROWS: &[(&str, &[&str])] = &[
    ("Watch", &["YouTube", "Jellyfin", "Stremio", "Netflix", "Plex"]),
    ("Listen", &["Spotify", "Bandcamp"]),
    ("Play", &["Steam"]),
    ("Browse", &["Brave", "Wikipedia", "Maps"]),
];

const MANY_ROWS: &[(&str, &[&str])] = &[
    ("Watch", &["YouTube", "Jellyfin", "Stremio", "The Roku Channel", "Netflix", "Plex", "Kodi", "Pluto TV", "Tubi"]),
    ("Listen", &["Spotify", "Aleksandra Wiśniewska-Kowalczyk's Films", "Bandcamp", "Tidal", "SoundCloud"]),
    ("A row with a very long name for one card", &["Steam"]),
    ("Four", &["One"]),
    ("Five", &["One"]),
    ("Six", &["One"]),
    ("Seven", &["One"]),
    ("Eight", &["One"]),
    ("Nine", &["One"]),
];

fn act(app: &AppRc, action: Action) {
    app.borrow_mut().action(action);
    common::settle();
    app.borrow_mut().refresh_focus(false);
}

fn focused(app: &AppRc) -> String {
    app.borrow().focused().unwrap_or_default()
}

fn state<T>(app: &AppRc, read: impl Fn(&EstuaryState) -> T) -> T {
    let a = app.borrow();
    read(&a.ui().global::<EstuaryState>())
}

/// How many cards row `r` has.
fn cards(app: &AppRc, r: usize) -> usize {
    state(app, |s| s.get_shelves().row_data(r).map_or(0, |shelf| shelf.tiles.row_count()))
}

fn on_estuary(app: &AppRc, text: f64, lite: bool) {
    {
        let mut a = app.borrow_mut();
        a.set_display(common::display(lite, text));
        a.set_home(SHELL);
    }
    common::settle();
    app.borrow_mut().refresh_focus(false);
    act(app, Action::Home);
}

fn rect_of(app: &AppRc, id: &str) -> (f32, f32, f32, f32) {
    let a = app.borrow();
    let r = a.items().iter().find(|i| i.id == id).map(|i| i.rect).unwrap_or_else(|| panic!("{id} is on the screen"));
    (r.x, r.y, r.width, r.height)
}

fn focused_in_view(app: &AppRc, (w, h): (u32, u32)) -> bool {
    let (x, y, iw, ih) = rect_of(app, &focused(app));
    x >= -0.5 && y >= -0.5 && x + iw <= w as f32 + 0.5 && y + ih <= h as f32 + 0.5
}

#[test]
fn estuary_with_the_remote() {
    common::init();
    let rig = random::Rig::named(ROWS, Options::default());
    let app = &rig.app;
    for (text, lite) in [(1.0, false), (1.0, true), (1.5, false), (2.0, false)] {
        on_estuary(app, text, lite);
        let what = format!("{text}x{}", if lite { " lite" } else { "" });
        assert_eq!(focused(app), "tile-0-0", "{what}: Home lands on the first card");
        assert_eq!(state(app, |s| s.get_menu().row_count()), 4, "{what}: one entry per row");
        assert_eq!(state(app, |s| s.get_shelves().row_count()), 4, "{what}: a shelf per row");
        assert_eq!(cards(app, 0), 6, "{what}: five apps and Add an app");
        assert!(!state(app, |s| s.get_in_menu()), "{what}: no menu bar while on a card");

        for c in 1..6 {
            act(app, Action::Right);
            assert_eq!(focused(app), format!("tile-0-{c}"), "{what}: Right");
            assert!(focused_in_view(app, common::SIZE), "{what}: card {c} is in view");
        }
        for stay in [Action::Right, Action::Up] {
            act(app, stay);
            assert_eq!(focused(app), "tile-0-5", "{what}: {stay:?} stays");
        }
        // Down to the next row's shelf, which comes to the top; Up back to
        // the card it was on.
        act(app, Action::Down);
        assert_eq!(focused(app), "tile-1-0", "{what}: Down to the next row");
        assert_eq!(state(app, |s| s.get_chosen()), 1, "{what}: its shelf at the top");
        assert!(focused_in_view(app, common::SIZE), "{what}: the next row is in view");
        act(app, Action::Up);
        assert_eq!(focused(app), "tile-0-5", "{what}: Up to where it was");

        for _ in 0..6 {
            act(app, Action::Left);
        }
        assert_eq!(focused(app), entry(0), "{what}: Left from the first card");
        assert!(state(app, |s| s.get_in_menu()), "{what}: the menu bar shows");
        act(app, Action::Down);
        assert_eq!(focused(app), entry(1), "{what}");
        assert_eq!(state(app, |s| s.get_chosen()), 1, "{what}: Listen's shelf at the top");
        act(app, Action::Right);
        assert_eq!(focused(app), "tile-1-0", "{what}: Right to its cards");
        act(app, Action::Right);
        act(app, Action::Back);
        assert_eq!(focused(app), entry(1), "{what}: Back to the menu");
        act(app, Action::Ok);
        assert_eq!(focused(app), "tile-1-1", "{what}: OK goes to the card it was on");

        // The buttons: Up from the first row, Down from the last.
        act(app, Action::Back);
        act(app, Action::Up);
        act(app, Action::Up);
        assert_eq!(focused(app), SETTINGS, "{what}: Up from the first row");
        act(app, Action::Left);
        assert_eq!(focused(app), POWER, "{what}");
        act(app, Action::Left);
        assert_eq!(focused(app), POWER, "{what}: Left stays");
        act(app, Action::Right);
        act(app, Action::Right);
        assert_eq!(focused(app), SEARCH, "{what}");
        act(app, Action::Down);
        assert_eq!(focused(app), entry(0), "{what}: Down to the chosen row");
        for _ in 0..4 {
            act(app, Action::Down);
        }
        assert_eq!(focused(app), SETTINGS, "{what}: Down from the last row");

        act(app, Action::Home);
        assert_eq!(focused(app), "tile-0-0", "{what}: Home");
        assert!(app.borrow().sent().iter().any(|m| matches!(m, UiMessage::Home)), "{what}: Home tells the daemon");
        assert!(common::focus(app, SETTINGS));
        act(app, Action::Ok);
        assert_eq!(app.borrow().current_screen(), "settings", "{what}");
        act(app, Action::Home);
        assert_eq!(focused(app), "tile-0-0", "{what}: Home from Settings");
        assert!(common::focus(app, SEARCH));
        act(app, Action::Ok);
        assert_eq!(app.borrow().current_screen(), "add-app", "{what}: Search adds an app");
        act(app, Action::Home);
    }
}

#[test]
fn no_apps_offers_add_an_app() {
    common::init();
    let rig = random::Rig::named(&[], Options::default());
    let app = &rig.app;
    on_estuary(app, 1.0, false);
    assert_eq!(focused(app), "tile-0-0", "Add an app is the only card");
    assert_eq!(cards(app, 0), 1);
    act(app, Action::Ok);
    assert_eq!(app.borrow().current_screen(), "add-app");
    act(app, Action::Home);
    assert_eq!(focused(app), "tile-0-0");
}

/// Every card and every row is reached and shown whole, at every size and
/// text size.
#[test]
fn many_rows_and_apps_stay_in_view() {
    common::init();
    for size in [(1920, 1080), (1024, 768), (640, 480), (2560, 1080), (3840, 2160)] {
        let rig = random::Rig::named(MANY_ROWS, Options::default());
        let app = &rig.app;
        app.borrow().ui().window().set_size(slint::PhysicalSize::new(size.0, size.1));
        common::settle();
        for text in [1.0, 2.0] {
            on_estuary(app, text, false);
            for c in 0..10 {
                assert_eq!(focused(app), format!("tile-0-{c}"), "{size:?} {text}x");
                assert!(focused_in_view(app, size), "{size:?} {text}x: card {c} in view");
                act(app, Action::Right);
            }
            act(app, Action::Back);
            for r in 0..9 {
                assert_eq!(focused(app), entry(r), "{size:?} {text}x");
                assert!(focused_in_view(app, size), "{size:?} {text}x: row {r} in view");
                act(app, Action::Down);
            }
        }
    }
}

/// A long row name or large text widens the menu panel; the shelves move
/// with it, so no card sits under the menu (layout review, 18 December).
#[test]
fn the_menu_never_covers_the_cards() {
    common::init();
    for (rows, size, text) in [
        (MANY_ROWS, (1920, 1080), 1.0),
        (MANY_ROWS, (640, 480), 1.0),
        (ROWS, (1920, 1080), 2.0),
        (MANY_ROWS, (1920, 1080), 2.0),
    ] {
        let rig = random::Rig::named(rows, Options::default());
        let app = &rig.app;
        app.borrow().ui().window().set_size(slint::PhysicalSize::new(size.0, size.1));
        common::settle();
        on_estuary(app, text, false);
        let what = format!("{} rows at {size:?} {text}x", rows.len());
        let menu_right = (0..rows.len().min(4))
            .map(|r| {
                let (x, _, w, _) = rect_of(app, &entry(r));
                x + w
            })
            .fold(0.0_f32, f32::max);
        let (card_x, ..) = rect_of(app, "tile-0-0");
        assert!(card_x >= menu_right - 0.5, "{what}: the first card ({card_x}) starts under the menu ({menu_right})");
        assert!(
            menu_right <= size.0 as f32 * 0.4 + 0.5,
            "{what}: the menu ({menu_right}) takes at most 40 % of the width"
        );
    }
}

fn out_dir() -> PathBuf {
    let dir = std::env::var_os("TENFOOT_SHOTS_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../shots/slint/estuary"));
    std::fs::create_dir_all(&dir).expect("the pictures folder");
    dir
}

fn save(app: &AppRc, out: &Path, name: &str) {
    let buf = app.borrow().ui().window().take_snapshot().expect("a snapshot");
    let file = std::fs::File::create(out.join(format!("estuary-{name}.png"))).expect("the picture file");
    let mut enc = png::Encoder::new(std::io::BufWriter::new(file), buf.width(), buf.height());
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header().and_then(|mut w| w.write_image_data(buf.as_bytes())).expect("the picture is written");
}

fn clock(app: &AppRc) {
    let a = app.borrow();
    let home = a.ui().global::<HomeData>();
    home.set_time("8:42".into());
    home.set_period("PM".into());
}

#[test]
#[ignore = "writes pictures; run with --ignored"]
fn estuary_pictures() {
    common::init();
    let out = out_dir();
    let rig = random::Rig::named(ROWS, Options::default());
    let app = &rig.app;
    for (name, text, lite) in [("1x", 1.0, false), ("lite", 1.0, true), ("2x", 2.0, false)] {
        on_estuary(app, text, lite);
        clock(app);
        act(app, Action::Right);
        save(app, &out, &format!("DEMO-home-{name}"));
        act(app, Action::Left);
        act(app, Action::Left);
        act(app, Action::Down);
        clock(app);
        common::settle();
        save(app, &out, &format!("DEMO-menu-{name}"));
    }
    on_estuary(app, 1.0, false);
    clock(app);
    assert!(common::focus(app, SETTINGS));
    common::settle();
    save(app, &out, "DEMO-buttons");
    for (style_name, style) in common::FOCUS_STYLES {
        on_estuary(app, 1.0, false);
        clock(app);
        common::set_focus_style(app, style);
        assert!(common::focus(app, "tile-0-1"));
        save(app, &out, &format!("DEMO-focus-{style_name}"));
    }
    common::set_focus_style(app, tenfoot_ui::FocusStyle::Lift);
    let many = random::Rig::named(MANY_ROWS, Options::default());
    on_estuary(&many.app, 1.0, false);
    for _ in 0..7 {
        act(&many.app, Action::Right);
    }
    save(&many.app, &out, "many-apps");
    for (w, h) in [(1024, 768), (640, 480), (3840, 2160)] {
        app.borrow().ui().window().set_size(slint::PhysicalSize::new(w, h));
        common::settle();
        on_estuary(app, 1.0, false);
        clock(app);
        common::settle();
        save(app, &out, &format!("DEMO-{w}x{h}"));
    }
}

/// The shell contract's checks on this screen, at the text sizes and in Lite.
#[test]
fn the_shell_contract_holds() {
    common::init();
    let app = common::app();
    let mut failures = Vec::new();
    for (name, text, lite) in [("1x", 1.0, false), ("lite", 1.0, true), ("2x", 2.0, false)] {
        for view in ["", tenfoot_ui::screens::find(SHELL).expect("registered").views[1]] {
            let name = format!("{SHELL}-{view} {name}");
            common::show(&app, SHELL, view, common::display(lite, text));
            common::checks::check_view(&app, &name, SHELL, view, lite, &mut failures);
            common::show(&app, SHELL, view, common::display(lite, text));
            common::checks::reachable(&app, &name, SHELL, view, &mut failures);
            common::show(&app, SHELL, view, common::display(lite, text));
            common::checks::no_clipped_text(&app, SHELL, view, text, &mut failures);
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// Presses 0-20 ms apart end where the same presses end one at a time (the
/// stress test's fast walk, forty apps at 0.75x: once ended on Search).
#[test]
fn fast_presses_end_where_slow_presses_end() {
    use slint::platform::Key;
    use tenfoot_ui::core::input::KeyPress;
    common::init();
    let presses: Vec<(Key, u64)> =
        "U8 D6 R10 PU2 R2 PD14 D2 PU18 PD15 U14 PU2 L16 L0 L11 D18 PU16 L20 PD2 D19 PU13 PD4 L7 L1 R8 \
         PD12 PD10 R3 U1 PD20 L1 U18 R8 L18 D5 PD15 PD12 PU13 PD8 PU3 U15 PD19 L12 U1 U7 U9 PD11 R17 PD5 R8 PU13"
            .split_whitespace()
            .map(|p| {
                let (key, gap) = p.split_at(p.find(|c: char| c.is_ascii_digit()).expect("a gap"));
                let key = match key {
                    "U" => Key::UpArrow,
                    "D" => Key::DownArrow,
                    "L" => Key::LeftArrow,
                    "R" => Key::RightArrow,
                    "PU" => Key::PageUp,
                    _ => Key::PageDown,
                };
                (key, gap.parse().expect("ms"))
            })
            .collect();
    let rig_at = || {
        let rig = random::Rig::new(2, Options::default());
        {
            let mut a = rig.app.borrow_mut();
            a.set_display(common::display(false, 0.75));
            a.set_home(SHELL);
        }
        common::settle();
        rig.app.borrow_mut().refresh_focus(false);
        rig
    };
    let slow = rig_at();
    for (key, _) in &presses {
        slow.app.borrow_mut().key(&KeyPress::key(*key));
        common::settle();
    }
    slow.app.borrow_mut().refresh_focus(false);
    let want = focused(&slow.app);
    drop(slow);
    let fast = rig_at();
    for (key, gap) in &presses {
        fast.app.borrow_mut().key(&KeyPress::key(*key));
        i_slint_backend_testing::mock_elapsed_time(std::time::Duration::from_millis(*gap));
        slint::platform::update_timers_and_animations();
    }
    common::settle();
    fast.app.borrow_mut().refresh_focus(false);
    assert_eq!(focused(&fast.app), want, "fast presses end where slow presses end");
}
