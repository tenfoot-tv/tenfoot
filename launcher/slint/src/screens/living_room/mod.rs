//! The Living Room home (launcher/ui/src/shells/living-room/Home.tsx). Owns
//! ui/screens/living-room/ and this folder.
//!
//! Focus ids: "living-room-network", "living-room-settings",
//! "tile-<row>-<col>" (rows as shown: without the Settings tile, empty rows
//! left out) and, while something plays, the now-playing card's buttons
//! under the clock (`now_playing`).
//!
//! Views: "" and, offline only, the card with sample data (`now_playing::VIEWS`).

use launcher_core::weather::UiWeather;
use slint::{Color, ComponentHandle};

use super::{Ctx, Screen, now_playing};
use crate::core::widgets::{Layout, ShellSlots, Size, Slot};
use crate::data::{Row, Tile, TileAction, TileColors, TileIcon, home_rows_model};
use crate::skin::{Look, token_color, token_rem};
use crate::{LivingRoomState, LivingRoomTokens};

pub const SETTINGS: &str = "living-room-settings";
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

pub fn make() -> Box<dyn Screen> {
    Box::new(LivingRoom::default())
}

#[derive(Default)]
struct LivingRoom {
    /// The rows as shown.
    rows: Vec<Row>,
    /// The shell's own colours (tokens.slint), kept before a skin overrides them.
    own_colors: Option<[Color; 4]>,
    /// tokens.slint's sizes, read once before a skin overrides any of them.
    own_sizes: Option<[f32; 8]>,
}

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

/// The rows as the Living Room shows them: the header has its own Settings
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

/// "tile-1-2" -> (1, 2).
fn tile_position(item: &str) -> Option<(usize, usize)> {
    let (r, c) = item.strip_prefix("tile-")?.split_once('-')?;
    Some((r.parse().ok()?, c.parse().ok()?))
}

impl LivingRoom {
    fn show(&mut self, ctx: &mut Ctx) {
        self.rows = shown_rows(&ctx.shared.home_rows());
        let state = ctx.ui.global::<LivingRoomState>();
        state.set_rows(home_rows_model(ctx, "living-room", &self.rows));
        state.set_empty(is_empty_home(&self.rows));
        if let Some(w) = &ctx.shared.weather {
            state.set_credit(credit(w).into());
            state.set_weather_label(format!("Weather in {}", w.place).into());
        }
        let layout = Layout::resolve(&SLOTS, ctx.shared.home_widgets.get("living-room").map(Vec::as_slice));
        state.set_slot_main(layout.in_slot("main").into());
        state.set_slot_under(layout.in_slot("under").into());
        state.set_slot_chips(layout.in_slot("chips").into());
        state.set_slot_side(layout.in_slot("side").into());
        // The shell's own setting (shell.json `options`, chosen in Themes).
        state.set_row_names(ctx.shared.shell_option("living-room", "row-names") != "hide");
        state.set_weather_plain(ctx.shared.shell_option("living-room", "weather") == "plain");
        let (bottom, across) = apps_layout(ctx, "living-room");
        state.set_apps_bottom(bottom);
        state.set_apps_across(across);
    }
}

/// The shell's "Where the apps sit" and "Apps per row" settings (Saturday
/// item 10): at the bottom or not, and how many tiles across (0: the shell's
/// own tile size). Shared with One row.
pub(crate) fn apps_layout(ctx: &Ctx, shell: &str) -> (bool, i32) {
    let bottom = ctx.shared.shell_option(shell, "apps-place") == "bottom";
    let across = ctx.shared.shell_option(shell, "apps-across").parse().unwrap_or(0);
    (bottom, across)
}

impl Screen for LivingRoom {
    fn enter(&mut self, ctx: &mut Ctx, view: &str) {
        now_playing::enter(ctx, view);
        self.show(ctx);
        let state = ctx.ui.global::<LivingRoomState>();
        state.set_active_row(0);
        state.set_active_col(0);
    }

    fn data_changed(&mut self, ctx: &mut Ctx) {
        self.show(ctx);
    }

    fn focus_changed(&mut self, ctx: &mut Ctx, item: &str) {
        let state = ctx.ui.global::<LivingRoomState>();
        if item == SETTINGS || item == NETWORK || now_playing::is_button(item) {
            state.set_active_row(-1);
        } else if let Some((r, c)) = tile_position(item) {
            state.set_active_row(r as i32);
            state.set_active_col(c as i32);
        }
    }

    fn menu(&mut self, ctx: &mut Ctx, focused: &str) {
        if let Some(at) = tile_position(focused) {
            super::tile_menu(ctx, &self.rows, at);
        }
    }

    fn select(&mut self, ctx: &mut Ctx, item: &str) {
        if now_playing::select(ctx, item) {
            return;
        }
        match item {
            SETTINGS => return ctx.open("settings", ""),
            NETWORK => return ctx.open("network", ""),
            _ => {}
        }
        let tile = tile_position(item).and_then(|(r, c)| self.rows.get(r)?.tiles.get(c)).cloned();
        if let Some(tile) = tile {
            ctx.open_tile(&tile);
        }
    }

    fn skin_changed(&mut self, ctx: &mut Ctx, look: &Look) {
        let t = ctx.ui.global::<LivingRoomTokens>();
        let skin = &look.skin;
        let rem = |name: &str, default: f32| token_rem(skin, name).unwrap_or(default);
        // A skin without a size gets tokens.slint's (smaller than React's, at the owner's request).
        let [dock_top, dock_inset, row_gap, tile_gap, tile_height, icon_size, weather_width, tile_width] =
            *self.own_sizes.get_or_insert_with(|| {
                [
                    t.get_dock_top_rem(),
                    t.get_dock_inset_rem(),
                    t.get_row_gap_rem(),
                    t.get_tile_gap_rem(),
                    t.get_tile_height_rem(),
                    t.get_icon_size_rem(),
                    t.get_weather_width_rem(),
                    t.get_tile_width_rem(),
                ]
            });
        t.set_dock_top_rem(rem("dockTop", dock_top));
        t.set_dock_inset_rem(rem("dockInset", dock_inset));
        t.set_row_gap_rem(rem("rowGap", row_gap));
        t.set_tile_gap_rem(rem("tileGap", tile_gap));
        t.set_tile_height_rem(rem("tileHeight", tile_height));
        t.set_icon_size_rem(rem("iconSize", icon_size));
        t.set_weather_width_rem(rem("weatherWidth", weather_width));
        t.set_tile_width_rem(rem("tileWidth", tile_width));
        let own =
            *self.own_colors.get_or_insert_with(|| [t.get_hairline(), t.get_sun(), t.get_rain(), t.get_running()]);
        t.set_hairline(token_color(skin, "hairline").unwrap_or(own[0]));
        t.set_sun(token_color(skin, "sun").unwrap_or(own[1]));
        t.set_rain(token_color(skin, "rain").unwrap_or(own[2]));
        t.set_running(token_color(skin, "running").unwrap_or(own[3]));
        // Rows carry tile colours that depend on the skin (plain tiles).
        self.show(ctx);
    }
}

#[cfg(test)]
mod states;

#[cfg(test)]
mod contrast;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tile_ids_carry_row_and_column() {
        assert_eq!(tile_position("tile-1-2"), Some((1, 2)));
        assert_eq!(tile_position(SETTINGS), None);
        assert_eq!(tile_position("tile-x-2"), None);
    }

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
