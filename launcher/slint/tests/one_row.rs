//! Living Room, one row (the owner's images 15 and 16, 8 December 2026) with
//! the remote: apps only (no Settings or "Add an app" tile, no "Make it
//! yours" row), every tile one size, three apps leaving the wallpaper free
//! on the right, a long row keeping the focused app in view, Settings
//! reachable with the arrows, the focus back on the last app after Settings
//! (the first app when that app is gone), and Home on the first app. The
//! shell contract test covers the rest (every item reachable, one ring,
//! Lite, text sizes, the mouse).
//!
//!   cargo test -p tenfoot-ui --test one_row
//!
//! `one_row_pictures` (ignored) draws it for comparing with image 16: three
//! apps at 1x, Lite, 1.5x and 2x, a long row slid sideways, three rows, and
//! no apps. Pictures go to shots/slint/one-row/ or `TENFOOT_SHOTS_DIR`.
//!
//!   cargo test -p tenfoot-ui --test one_row -- --ignored

mod common;

use std::path::{Path, PathBuf};

use launcher_core::protocol::{Action, UiMessage};
use slint::ComponentHandle;
use tenfoot_ui::app::AppRc;
use tenfoot_ui::core::focus::Item;
use tenfoot_ui::data::{Row, Tile, TileAction, TileColors, build_rows, monogram, sample_rows};

const SHELL: &str = "one-row";
const SETTINGS: &str = "one-row-settings";

fn act(app: &AppRc, action: Action) {
    app.borrow_mut().action(action);
    common::settle();
    app.borrow_mut().refresh_focus(false);
}

fn focused(app: &AppRc) -> String {
    app.borrow().focused().unwrap_or_default()
}

fn on_one_row(app: &AppRc, text: f64, lite: bool) {
    {
        let mut a = app.borrow_mut();
        a.set_display(common::display(lite, text));
        a.set_home(SHELL);
    }
    common::settle();
    app.borrow_mut().refresh_focus(false);
    act(app, Action::Home);
}

fn app_tile(id: &str, name: &str) -> Tile {
    Tile {
        id: id.into(),
        name: name.into(),
        icon: monogram(name),
        colors: TileColors::Plain,
        action: TileAction::App,
        running: false,
    }
}

fn row(id: &str, title: &str, names: &[&str]) -> Row {
    let tiles = names.iter().map(|n| app_tile(&format!("{id}-{}", n.to_lowercase().replace(' ', "-")), n)).collect();
    Row { id: id.into(), title: title.into(), tiles, most_used: false }
}

const LONG: [&str; 12] = [
    "YouTube",
    "Jellyfin",
    "Stremio",
    "The Roku Channel",
    "Netflix",
    "Plex",
    "Kodi",
    "Pluto TV",
    "Tubi",
    "Crunchyroll",
    "Disney+",
    "Prime Video",
];

fn three_rows() -> Vec<Row> {
    vec![
        row("watch", "Watch", &["YouTube", "Jellyfin", "Stremio", "The Roku Channel"]),
        row("listen", "Listen", &["Spotify", "Bandcamp"]),
        row("play", "Play", &["Steam"]),
    ]
}

fn tiles(app: &AppRc) -> Vec<Item> {
    app.borrow().items().into_iter().filter(|i| i.id.starts_with("tile-")).collect()
}

fn rect_of(app: &AppRc, id: &str) -> Item {
    app.borrow().items().into_iter().find(|i| i.id == id).unwrap_or_else(|| panic!("{id} is on screen"))
}

/// From a tile of the first row to Settings with the arrows: Up to the
/// header (it comes back if a large first row sent it away), then Right.
fn to_settings(app: &AppRc, what: &str) {
    act(app, Action::Up);
    let mut steps = 0;
    while focused(app) != SETTINGS && steps < 4 {
        act(app, Action::Right);
        steps += 1;
    }
    assert_eq!(focused(app), SETTINGS, "{what}: Settings is reachable with the arrows");
}

#[test]
fn one_row_with_the_remote() {
    common::init();
    let app = common::app();
    let width = common::SIZE.0 as f32;
    for (text, lite) in [(1.0, false), (1.0, true), (1.5, false), (2.0, false)] {
        app.borrow_mut().set_rows_for_test(sample_rows());
        on_one_row(&app, text, lite);
        let what = format!("{text}x{}", if lite { " lite" } else { "" });
        assert_eq!(focused(&app), "tile-0-0", "{what}: Home lands on the first app");

        // The sample: Stremio, The Roku Channel and YouTube; its Settings tile
        // and its "Make it yours" row are not shown.
        let shown: Vec<String> = tiles(&app).into_iter().map(|i| i.id).collect();
        assert_eq!(shown, ["tile-0-0", "tile-0-1", "tile-0-2"], "{what}: apps only");
        // One size: every tile but the focused (grown) one is as wide as the others.
        let rest: Vec<Item> = tiles(&app).into_iter().filter(|i| i.id != "tile-0-0").collect();
        assert!((rest[0].rect.width - rest[1].rect.width).abs() < 0.5, "{what}: one size");
        assert!((rest[0].rect.height - rest[1].rect.height).abs() < 0.5, "{what}: one size");
        // Three apps leave the wallpaper free on the right.
        let last = rect_of(&app, "tile-0-2").rect;
        assert!(last.x + last.width < width * 0.75, "{what}: three apps end at {}", last.x + last.width);

        // Along the row and back.
        act(&app, Action::Right);
        act(&app, Action::Right);
        assert_eq!(focused(&app), "tile-0-2", "{what}");
        act(&app, Action::Right);
        assert_eq!(focused(&app), "tile-0-2", "{what}: the end of the row");

        // Up reaches the header; Settings with the arrows, OK opens it.
        to_settings(&app, &what);
        act(&app, Action::Down);
        assert!(focused(&app).starts_with("tile-0-"), "{what}: Down from Settings: {}", focused(&app));

        // Back from Settings: the focus is on the app it was on.
        assert!(common::focus(&app, "tile-0-1"));
        to_settings(&app, &what);
        act(&app, Action::Ok);
        assert_eq!(app.borrow().current_screen(), "settings", "{what}");
        act(&app, Action::Back);
        assert_eq!(app.borrow().current_screen(), SHELL, "{what}");
        assert_eq!(focused(&app), "tile-0-1", "{what}: back on the last app");

        // That app gone while Settings was open: the first app.
        to_settings(&app, &what);
        act(&app, Action::Ok);
        assert_eq!(app.borrow().current_screen(), "settings", "{what}");
        let mut rows = sample_rows();
        rows[0].tiles.retain(|t| t.id != "roku");
        app.borrow_mut().set_rows_for_test(rows);
        common::settle();
        act(&app, Action::Back);
        assert_eq!(app.borrow().current_screen(), SHELL, "{what}");
        assert_eq!(focused(&app), "tile-0-0", "{what}: the last app is gone: the first");

        // Home always lands on the first app and tells the daemon.
        app.borrow_mut().set_rows_for_test(sample_rows());
        common::settle();
        assert!(common::focus(&app, "tile-0-2"));
        act(&app, Action::Home);
        assert_eq!(focused(&app), "tile-0-0", "{what}: Home");
        assert!(app.borrow().sent().iter().any(|m| matches!(m, UiMessage::Home)), "{what}: Home tells the daemon");
    }

    // A long row: every app reachable with Right, the focused one wholly on screen.
    app.borrow_mut().set_rows_for_test(vec![row("watch", "Watch", &LONG), row("listen", "Listen", &["Spotify"])]);
    for text in [1.0, 2.0] {
        on_one_row(&app, text, false);
        let steps =
            (1..LONG.len()).map(|c| (Action::Right, c)).chain((0..LONG.len() - 1).rev().map(|c| (Action::Left, c)));
        for (key, c) in steps {
            act(&app, key);
            let id = format!("tile-0-{c}");
            assert_eq!(focused(&app), id, "{text}x: {key:?} along the long row");
            let r = rect_of(&app, &id).rect;
            assert!(r.x >= 0.0 && r.x + r.width <= width, "{text}x: {id} is in view ({} to {})", r.x, r.x + r.width);
        }
        // Down to the next row and back up.
        act(&app, Action::Down);
        assert_eq!(focused(&app), "tile-1-0", "{text}x: Down");
        act(&app, Action::Up);
        assert!(focused(&app).starts_with("tile-0-"), "{text}x: Up");
    }

    // No apps at all: one "Add an app" tile takes the focus.
    app.borrow_mut().set_rows_for_test(build_rows(&[], &[], Path::new(".")));
    on_one_row(&app, 1.0, false);
    assert_eq!(focused(&app), "tile-0-0");
    assert_eq!(tiles(&app).len(), 1, "one Add an app tile");
}

fn out_dir() -> PathBuf {
    let dir = std::env::var_os("TENFOOT_SHOTS_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../shots/slint/one-row"));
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
fn one_row_pictures() {
    common::init();
    let out = out_dir();
    let app = common::app();
    for (name, text, lite) in [("1x", 1.0, false), ("lite-1x", 1.0, true), ("1.5x", 1.5, false), ("2x", 2.0, false)] {
        app.borrow_mut().set_rows_for_test(sample_rows());
        on_one_row(&app, text, lite);
        save(&app, &out, &format!("one-row-3-apps-{name}"));
        to_settings(&app, name);
        save(&app, &out, &format!("one-row-settings-{name}"));
    }

    // A long row, slid so the eighth app is in view, then back one.
    app.borrow_mut().set_rows_for_test(vec![row("watch", "Watch", &LONG)]);
    for (name, text) in [("1x", 1.0), ("1.5x", 1.5)] {
        on_one_row(&app, text, false);
        for _ in 0..7 {
            act(&app, Action::Right);
        }
        save(&app, &out, &format!("one-row-long-{name}"));
        act(&app, Action::Left);
        save(&app, &out, &format!("one-row-long-back-{name}"));
    }

    // Three rows: the first, then Down to the second.
    app.borrow_mut().set_rows_for_test(three_rows());
    for (name, text) in [("1x", 1.0), ("1.5x", 1.5)] {
        on_one_row(&app, text, false);
        save(&app, &out, &format!("one-row-rows-{name}"));
        act(&app, Action::Down);
        save(&app, &out, &format!("one-row-rows-second-{name}"));
    }

    // No apps at all.
    app.borrow_mut().set_rows_for_test(build_rows(&[], &[], Path::new(".")));
    on_one_row(&app, 1.0, false);
    save(&app, &out, "one-row-no-apps-1x");
}
