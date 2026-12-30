//! "Apps at the bottom" (owner, 9 December 2026, Saturday item 10): the
//! Living Room and One row home screens' own settings "Where the apps sit"
//! (middle, as they come, or bottom) and "Apps per row" (as they come, or 5 to
//! 8). At the bottom the first row rests on the screen's bottom edge and the
//! next rows stack above it; Up goes to the row above. With 8 across, every
//! tile of a row fits on the screen, and no text is cut at 1x or 1.5x, full
//! or Lite. The defaults leave the home screens as they were.
//!
//!   cargo test -p tenfoot-ui --test apps_bottom

mod common;

use std::collections::BTreeMap;

use common::checks;
use launcher_core::protocol::{Action, DaemonMessage, UiMessage};
use tenfoot_ui::app::AppRc;
use tenfoot_ui::core::navigation::Rect;
use tenfoot_ui::data::{Row, Tile, TileAction, TileColors, monogram};

const HEIGHT: f32 = common::SIZE.1 as f32;
const WIDTH: f32 = common::SIZE.0 as f32;

#[test]
fn apps_bottom() {
    common::init();
    let app = common::one_row_app();
    app.borrow_mut().set_rows_for_test(three_rows());
    let shell = "one-row";
    let middle = the_first_row_by_default(&app, shell);
    at_the_bottom_rows_stack_upwards(&app, shell, middle);
    eight_across_fit_without_cut_text(&app, shell);
    set_options(&app, shell, &[]);
    the_setting_is_chosen_in_themes(&app);
}

// ----- Helpers -----

fn row(id: &str, title: &str, names: &[&str]) -> Row {
    let tiles = names
        .iter()
        .map(|n| Tile {
            id: format!("{id}-{}", n.to_lowercase().replace(' ', "-")),
            name: (*n).into(),
            icon: monogram(n),
            colors: TileColors::Plain,
            action: TileAction::App,
            running: false,
        })
        .collect();
    Row { id: id.into(), title: title.into(), tiles, most_used: false }
}

/// A full first row (more than 8 apps), then two short ones.
fn three_rows() -> Vec<Row> {
    let watch = [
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
    vec![
        row("watch", "Watch", &watch),
        row("listen", "Listen", &["Spotify", "Bandcamp"]),
        row("play", "Play", &["Steam"]),
    ]
}

/// What the daemon says after storing the shell's settings.
fn set_options(app: &AppRc, shell: &str, pairs: &[(&str, &str)]) {
    let list: BTreeMap<String, String> = pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
    let options = if list.is_empty() { BTreeMap::new() } else { BTreeMap::from([(shell.to_string(), list)]) };
    app.borrow_mut().receive(DaemonMessage::ShellSettings { options, skins: BTreeMap::new() });
    common::settle();
}

fn show(app: &AppRc, shell: &str, scale: f64) {
    common::show(app, shell, "", common::display(false, scale));
}

fn rect(app: &AppRc, id: &str) -> Rect {
    app.borrow().items().into_iter().find(|i| i.id == id).unwrap_or_else(|| panic!("{id} on screen")).rect
}

fn focused(app: &AppRc) -> String {
    app.borrow().focused().unwrap_or_default()
}

fn choose(app: &AppRc, id: &str) {
    assert!(common::focus(app, id), "{id} can take the focus");
    act(app, Action::Ok);
}

fn act(app: &AppRc, action: Action) {
    app.borrow_mut().action(action);
    common::settle();
}

// ----- The parts -----

/// The first tile with the settings as they come ("middle", "standard"); the
/// next row is below it (on One row, off the screen until Down).
fn the_first_row_by_default(app: &AppRc, shell: &str) -> Rect {
    set_options(app, shell, &[]);
    show(app, shell, 1.0);
    rect(app, "tile-0-0")
}

fn at_the_bottom_rows_stack_upwards(app: &AppRc, shell: &str, middle: Rect) {
    set_options(app, shell, &[("apps-place", "bottom")]);
    for scale in [1.0, 1.5] {
        show(app, shell, scale);
        let name = format!("{shell} at the bottom ({scale}x)");
        let first = rect(app, "tile-0-0");
        let gap = HEIGHT - (first.y + first.height);
        assert!(gap > 0.0 && gap < HEIGHT * 0.15, "{name}: the first row rests on the bottom edge: {first:?}");
        if scale == 1.0 {
            assert!(first.y > middle.y, "{name}: lower than in the middle: {first:?} {middle:?}");
        }
        let second = rect(app, "tile-1-0");
        assert!(second.y + second.height <= first.y, "{name}: the next row is above the first: {second:?} {first:?}");
        // Home lands on the first row; Up goes to the row above, Down back.
        assert_eq!(focused(app), "tile-0-0", "{name}");
        act(app, Action::Up);
        assert_eq!(focused(app), "tile-1-0", "{name}: Up goes to the row above");
        let above = rect(app, "tile-1-0");
        assert!(above.y >= 0.0 && above.y + above.height <= HEIGHT, "{name}: the focused row is on screen: {above:?}");
        act(app, Action::Down);
        assert_eq!(focused(app), "tile-0-0", "{name}: Down comes back");
        let mut failures = Vec::new();
        for lite in [false, true] {
            common::show(app, shell, "", common::display(lite, scale));
            checks::check_view(app, &name, shell, "", lite, &mut failures);
        }
        assert!(failures.is_empty(), "{}", failures.join("\n"));
    }
}

fn eight_across_fit_without_cut_text(app: &AppRc, shell: &str) {
    set_options(app, shell, &[]);
    show(app, shell, 1.0);
    let standard = rect(app, "tile-0-0").width;
    for place in ["middle", "bottom"] {
        set_options(app, shell, &[("apps-place", place), ("apps-across", "8")]);
        show(app, shell, 1.0);
        let first = rect(app, "tile-0-0");
        let eighth = rect(app, "tile-0-7");
        assert!(first.width < standard, "{shell} ({place}): 8 across makes tiles smaller");
        assert!(
            first.x > 0.0 && eighth.x + eighth.width <= WIDTH,
            "{shell} ({place}): the 8th tile is on the screen: {first:?} {eighth:?}"
        );
        let mut failures = Vec::new();
        for scale in [1.0, 1.5] {
            checks::no_clipped_text(app, shell, "", scale, &mut failures);
        }
        assert!(failures.is_empty(), "{}", failures.join("\n"));
    }
}

/// The settings are the shell's own (shell.json `options`): chosen in Themes,
/// sent to the daemon (the only writer) and shown at once.
fn the_setting_is_chosen_in_themes(app: &AppRc) {
    set_options(app, "one-row", &[]);
    common::show(app, "themes", "options", common::display(false, 1.0));
    choose(app, "themes-opt-apps-place-bottom");
    choose(app, "themes-opt-apps-across-8");
    let last = app.borrow().sent().into_iter().rev().find_map(|m| match m {
        UiMessage::ShellSettings { shell, options } => Some((shell, options)),
        _ => None,
    });
    let (shell, options) = last.expect("shellSettings sent");
    assert_eq!(shell, "one-row");
    assert_eq!(options.get("apps-place").map(String::as_str), Some("bottom"));
    assert_eq!(options.get("apps-across").map(String::as_str), Some("8"));
}
