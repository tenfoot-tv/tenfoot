//! What One row and other home screens share, from the Living Room they grew
//! out of (that home screen was removed on 30 December 2026): the rows with
//! their "Add an app" tile, the header's widget slots, the weather's words and
//! the tokens a skin may change. Owns ui/screens/living-room/ and this folder.

use launcher_core::weather::UiWeather;
use slint::{Color, ComponentHandle};

use super::Ctx;
use crate::core::widgets::{ShellSlots, Size, Slot};
use crate::data::{Row, Tile, TileAction, TileColors, TileIcon};
use crate::skin::{Look, token_color, token_rem};
use crate::{LivingRoomState, LivingRoomTokens};

pub const NETWORK: &str = "living-room-network";

/// The home screen's widget slots (`core::widgets`): the clock's place top
/// left and the line under it, the chip row and the space under it top right.
/// The defaults draw the home screen as it always was.
pub static SLOTS: ShellSlots = ShellSlots {
    slots: &[
        Slot { id: "main", name: "Top left, big", size: Size::Large },
        Slot { id: "under", name: "Below it, small", size: Size::Small },
        Slot { id: "chips", name: "Top right, small", size: Size::Small },
        Slot { id: "side", name: "Right side, big", size: Size::Large },
    ],
    defaults: &[("clock", "main"), ("date", "under"), ("network", "chips"), ("weather", "side")],
};

fn is_settings_tile(t: &Tile) -> bool {
    t.action == TileAction::Screen("settings".into())
}

/// The id of the row shown when there are no apps at all.
pub(crate) const EMPTY_ROW: &str = "living-room-empty";
/// The id of the one "Add an app" tile at the end of the first row (visual
/// redesign §3.8: one quiet affordance, never more than one on the screen).
pub(crate) const ADD_APP_TILE: &str = "home-add-app";

/// An "Add an app" tile: it opens the app library (behind the settings code
/// when the family asked for that).
pub(crate) fn add_app_tile(id: &str) -> Tile {
    Tile {
        id: id.into(),
        name: "Add an app".into(),
        icon: TileIcon::Symbol("add".into()),
        colors: TileColors::Plain,
        action: TileAction::Screen("addApp".into()),
        running: false,
    }
}

pub(crate) fn is_add_app_tile(t: &Tile) -> bool {
    t.action == TileAction::Screen("addApp".into())
}

/// Shown when there are no rows yet, so one item is always focusable (Home.tsx `FALLBACK_ROWS`).
pub(crate) fn fallback_rows() -> Vec<Row> {
    vec![Row {
        id: EMPTY_ROW.into(),
        title: "Your apps".into(),
        tiles: vec![add_app_tile("living-room-add-app")],
        most_used: false,
    }]
}

/// The rows with their "Add an app" tile: the header has its own Settings
/// button, so the Settings tile is left out, and so are rows left empty. The
/// first row ends in one "Add an app" tile unless a row already offers it.
pub(crate) fn shown_rows(rows: &[Row]) -> Vec<Row> {
    let mut shown: Vec<Row> = rows
        .iter()
        .map(|r| Row { tiles: r.tiles.iter().filter(|t| !is_settings_tile(t)).cloned().collect(), ..r.clone() })
        .filter(|r| !r.tiles.is_empty())
        .collect();
    if shown.is_empty() {
        return fallback_rows();
    }
    if !shown.iter().flat_map(|r| &r.tiles).any(is_add_app_tile) {
        // The first of the person's own rows: never the automatic Recently used row.
        let first_own = shown.iter().position(|r| r.id != crate::data::RECENT_ROW).unwrap_or(0);
        shown[first_own].tiles.push(add_app_tile(ADD_APP_TILE));
    }
    shown
}

/// No apps at all: the home screen shows its composed empty state.
pub(crate) fn is_empty_home(rows: &[Row]) -> bool {
    matches!(rows, [only] if only.id == EMPTY_ROW)
}

/// The weather card's last line: "Last checked at 7:05 PM. " while the
/// forecast is stale, then the credit (Header.tsx `Forecast`).
pub(crate) fn credit(weather: &UiWeather) -> String {
    let checked = chrono::DateTime::parse_from_rfc3339(&weather.fetched_at)
        .ok()
        .map(|t| t.with_timezone(&chrono::Local).format("%-I:%M %p").to_string());
    match checked {
        Some(at) if weather.stale => format!("Last checked at {at}. {}", weather.attribution),
        _ => weather.attribution.clone(),
    }
}

/// A shell's "Where the apps sit" and "Apps per row" settings (Saturday
/// item 10): at the bottom or not, and how many tiles across (0: the shell's
/// own tile size).
pub(crate) fn apps_layout(ctx: &Ctx, shell: &str) -> (bool, i32) {
    let bottom = ctx.shared.shell_option(shell, "apps-place") == "bottom";
    let across = ctx.shared.shell_option(shell, "apps-across").parse().unwrap_or(0);
    (bottom, across)
}

/// The weather's credit and its label for screen readers.
pub(crate) fn show_weather_words(ctx: &Ctx) {
    if let Some(w) = &ctx.shared.weather {
        let state = ctx.ui.global::<LivingRoomState>();
        state.set_credit(credit(w).into());
        state.set_weather_label(format!("Weather in {}", w.place).into());
    }
}

/// tokens.slint's own values, kept before a skin overrides any of them.
pub(crate) struct OwnTokens {
    colors: [Color; 4],
    weather_width: f32,
}

/// The skin's shell tokens (One row's `shell.json` lists them), or the
/// tokens' own values. Every home screen that draws with `LivingRoomTokens`
/// needs this for every skin.
pub(crate) fn apply_tokens(ctx: &Ctx, look: &Look, own: &mut Option<OwnTokens>) {
    let t = ctx.ui.global::<LivingRoomTokens>();
    let skin = &look.skin;
    let own = own.get_or_insert_with(|| OwnTokens {
        colors: [t.get_hairline(), t.get_sun(), t.get_rain(), t.get_running()],
        weather_width: t.get_weather_width_rem(),
    });
    t.set_weather_width_rem(token_rem(skin, "weatherWidth").unwrap_or(own.weather_width));
    t.set_hairline(token_color(skin, "hairline").unwrap_or(own.colors[0]));
    t.set_sun(token_color(skin, "sun").unwrap_or(own.colors[1]));
    t.set_rain(token_color(skin, "rain").unwrap_or(own.colors[2]));
    t.set_running(token_color(skin, "running").unwrap_or(own.colors[3]));
}

#[cfg(test)]
mod contrast;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_leaves_the_rows_and_an_empty_home_offers_add_an_app() {
        let rows = shown_rows(&crate::data::sample_rows());
        assert_eq!(rows[0].tiles.len(), 3);
        assert!(rows.iter().flat_map(|r| &r.tiles).all(|t| !is_settings_tile(t)));
        let empty = shown_rows(&crate::data::build_rows(&[], &[], std::path::Path::new(".")));
        assert_eq!(empty.len(), 1);
        assert_eq!(empty[0].tiles[0].id, "living-room-add-app");
        assert!(is_empty_home(&empty));
        assert!(!is_empty_home(&rows));
    }

    #[test]
    fn the_first_row_ends_in_one_add_an_app_tile() {
        // The sample's "Make it yours" row already offers it: nothing is added.
        let sample = shown_rows(&crate::data::sample_rows());
        assert_eq!(sample.iter().flat_map(|r| &r.tiles).filter(|t| is_add_app_tile(t)).count(), 1);
        // Rows of apps only: one tile, at the end of the first row.
        let mut rows = crate::data::sample_rows();
        rows.truncate(1);
        rows.push(Row {
            id: "more".into(),
            title: "More".into(),
            tiles: rows[0].tiles[..2].to_vec(),
            most_used: false,
        });
        let shown = shown_rows(&rows);
        assert_eq!(shown[0].tiles.last().map(|t| t.id.as_str()), Some(ADD_APP_TILE));
        assert_eq!(shown.iter().flat_map(|r| &r.tiles).filter(|t| is_add_app_tile(t)).count(), 1);
        assert_eq!(shown[1].tiles.len(), 2);
    }

    #[test]
    fn add_an_app_never_goes_in_the_recently_used_row() {
        let mut rows = crate::data::sample_rows();
        rows.truncate(1);
        let recent = Row {
            id: crate::data::RECENT_ROW.into(),
            title: "Recently used".into(),
            tiles: rows[0].tiles[..1].to_vec(),
            most_used: false,
        };
        rows.insert(0, recent);
        let shown = shown_rows(&rows);
        assert_eq!(shown[0].id, crate::data::RECENT_ROW);
        assert!(!shown[0].tiles.iter().any(is_add_app_tile), "not in Recently used");
        assert_eq!(shown[1].tiles.last().map(|t| t.id.as_str()), Some(ADD_APP_TILE), "in the first own row");
    }

    #[test]
    fn a_stale_forecast_says_when_it_was_checked() {
        let mut w = crate::data::sample_weather();
        assert_eq!(credit(&w), w.attribution);
        w.stale = true;
        w.fetched_at = "2026-12-06T19:05:00Z".into();
        assert!(credit(&w).starts_with("Last checked at "));
        assert!(credit(&w).ends_with(&w.attribution));
    }
}
