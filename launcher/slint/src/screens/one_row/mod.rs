//! Living Room, one row (the owner's images 15 and 16, 8 December 2026): the
//! Living Room's header and wallpaper, the family's rows without a panel,
//! apps only. Owns ui/screens/one-row/ and this folder; the
//! header pieces and the tiles are the Living Room's.
//!
//! Focus ids: [`SETTINGS`], [`NETWORK`] (the network widget, shared with the
//! Living Room), "tile-<row>-<col>" (rows as shown: apps only, empty rows
//! left out) and, while something plays, the now-playing card's buttons
//! (`now_playing`). Views: "" and, offline only, the card with sample data.
//!
//! Back on top after Settings, the app library or an app, the focus returns
//! to the app it was on, if that app is still there (`return_focus`); Home
//! goes to the first app, as on every shell.

use launcher_core::protocol::Action;
use slint::ComponentHandle;

use super::living_room::{self, fallback_rows};
use super::{Ctx, Screen, now_playing};
use crate::OneRowState;
use crate::core::widgets::Layout;
use crate::data::{Row, TileAction, home_rows_model};

pub const ID: &str = "one-row";
pub const SETTINGS: &str = "one-row-settings";
pub const NETWORK: &str = living_room::NETWORK;

pub fn make() -> Box<dyn Screen> {
    Box::new(OneRow::default())
}

#[derive(Default)]
struct OneRow {
    /// The rows as shown.
    rows: Vec<Row>,
    /// The row and the app that had the focus last (the same app can be in
    /// Recently used and in its own row).
    last_app: Option<(String, String)>,
}

/// The rows as this shell shows them: apps only (Settings has its own
/// button; "Add an app", "Add a row", Wallpaper and Themes tiles are left
/// out, so the sample's "Make it yours" row goes), and no empty rows. No
/// apps at all: the Living Room's one "Add an app" tile, so something can
/// take the focus.
pub(crate) fn shown_rows(rows: &[Row]) -> Vec<Row> {
    let shown: Vec<Row> = rows
        .iter()
        .map(|r| Row { tiles: r.tiles.iter().filter(|t| t.action == TileAction::App).cloned().collect(), ..r.clone() })
        .filter(|r| !r.tiles.is_empty())
        .collect();
    if shown.is_empty() { fallback_rows() } else { shown }
}

/// "tile-1-2" -> (1, 2).
pub(crate) fn tile_position(item: &str) -> Option<(usize, usize)> {
    let (r, c) = item.strip_prefix("tile-")?.split_once('-')?;
    Some((r.parse().ok()?, c.parse().ok()?))
}

/// Where an app is shown, by its id: "tile-<row>-<col>".
fn tile_of(rows: &[Row], app: &str) -> Option<String> {
    rows.iter()
        .enumerate()
        .find_map(|(r, row)| row.tiles.iter().position(|t| t.id == app).map(|c| format!("tile-{r}-{c}")))
}

/// Where an app is shown in the row it was on (`row_id`), else its first copy.
pub(crate) fn tile_in(rows: &[Row], row_id: &str, app: &str) -> Option<String> {
    rows.iter()
        .enumerate()
        .filter(|(_, row)| row.id == row_id)
        .find_map(|(r, row)| row.tiles.iter().position(|t| t.id == app).map(|c| format!("tile-{r}-{c}")))
        .or_else(|| tile_of(rows, app))
}

impl OneRow {
    fn show(&mut self, ctx: &mut Ctx) {
        self.rows = shown_rows(&ctx.shared.home_rows());
        let state = ctx.ui.global::<OneRowState>();
        state.set_rows(home_rows_model(ctx, ID, &self.rows));
        state.set_empty(living_room::is_empty_home(&self.rows));
        // The weather card's credit and label are the Living Room's (it keeps them up to date).
        let layout = Layout::resolve(&living_room::SLOTS, ctx.shared.home_widgets.get(ID).map(Vec::as_slice));
        state.set_slot_main(layout.in_slot("main").into());
        state.set_slot_under(layout.in_slot("under").into());
        state.set_slot_chips(layout.in_slot("chips").into());
        state.set_slot_side(layout.in_slot("side").into());
        // The shell's own setting (shell.json `options`, chosen in Themes).
        state.set_row_names(ctx.shared.shell_option(ID, "row-names") != "hide");
        state.set_weather_plain(ctx.shared.shell_option(ID, "weather") == "plain");
        let (bottom, across) = living_room::apps_layout(ctx, ID);
        state.set_apps_bottom(bottom);
        state.set_apps_across(across);
    }

    fn is_home(ctx: &Ctx) -> bool {
        ctx.shared.home == ID
    }
}

impl Screen for OneRow {
    fn enter(&mut self, ctx: &mut Ctx, view: &str) {
        now_playing::enter(ctx, view);
        self.show(ctx);
        self.last_app = None;
        let state = ctx.ui.global::<OneRowState>();
        state.set_active_row(0);
        state.set_active_col(0);
    }

    fn data_changed(&mut self, ctx: &mut Ctx) {
        if Self::is_home(ctx) {
            self.show(ctx);
        }
    }

    fn skin_changed(&mut self, ctx: &mut Ctx, _look: &crate::skin::Look) {
        // Rows carry tile colours that depend on the skin (plain tiles). The
        // shared Living Room tokens follow the skin in the Living Room's own
        // `skin_changed`, which runs for every skin.
        if Self::is_home(ctx) {
            self.show(ctx);
        }
    }

    fn focus_changed(&mut self, ctx: &mut Ctx, item: &str) {
        let state = ctx.ui.global::<OneRowState>();
        if item == SETTINGS || item == NETWORK || now_playing::is_button(item) {
            state.set_active_row(-1);
        } else if let Some((r, c)) = tile_position(item) {
            state.set_active_row(r as i32);
            state.set_active_col(c as i32);
            let row = self.rows.get(r);
            let tile = row.and_then(|row| row.tiles.get(c)).filter(|t| t.action == TileAction::App);
            self.last_app = row.zip(tile).map(|(row, t)| (row.id.clone(), t.id.clone()));
        }
    }

    /// The ends of a row stay put: with the wallpaper free beside a short
    /// row, the core's walk would otherwise jump from the last app up to the
    /// header's chips. Up reaches the header and Settings; everything else is
    /// the core's walk.
    fn arrow(&mut self, ctx: &mut Ctx, from: &str, action: Action) -> Option<String> {
        let (r, c) = tile_position(from)?;
        let last = self.rows.get(r)?.tiles.len().checked_sub(1)?;
        let state = ctx.ui.global::<OneRowState>();
        // The row nearest the header: the first, or the last when the apps sit at the bottom.
        let top = if state.get_apps_bottom() { self.rows.len().saturating_sub(1) } else { 0 };
        match action {
            Action::Right if c == last => Some(from.to_string()),
            Action::Left if c == 0 => Some(from.to_string()),
            // A row too tall for the room under the header (large text) has
            // sent the header away, and the walk finds nothing above it: Up
            // brings the header back and goes to Settings.
            Action::Up if r == top && state.get_header_away() => {
                state.set_active_row(-1);
                ctx.focus_item(SETTINGS);
                Some(from.to_string())
            }
            _ => None,
        }
    }

    fn return_focus(&mut self, _ctx: &mut Ctx) -> Option<String> {
        self.last_app.as_ref().and_then(|(row, app)| tile_in(&self.rows, row, app))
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
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::{build_rows, sample_rows};

    #[test]
    fn only_apps_show_and_empty_rows_go() {
        let rows = shown_rows(&sample_rows());
        assert_eq!(rows.len(), 1, "the sample's \"Make it yours\" row has no apps");
        let names: Vec<&str> = rows[0].tiles.iter().map(|t| t.name.as_str()).collect();
        assert_eq!(names, ["Stremio", "The Roku Channel", "YouTube"]);
        assert!(rows.iter().flat_map(|r| &r.tiles).all(|t| t.action == TileAction::App));
    }

    #[test]
    fn no_apps_offers_one_add_an_app_tile() {
        let rows = shown_rows(&build_rows(&[], &[], std::path::Path::new(".")));
        assert!(living_room::is_empty_home(&rows));
        assert_eq!(rows[0].tiles.len(), 1);
        assert!(living_room::is_add_app_tile(&rows[0].tiles[0]));
    }

    #[test]
    fn an_app_is_found_where_it_is_shown() {
        let mut rows = sample_rows();
        rows.push(Row {
            id: "more".into(),
            title: "More".into(),
            tiles: rows[0].tiles[1..3].to_vec(),
            most_used: false,
        });
        rows[2].tiles[0].id = "roku-2".into();
        let shown = shown_rows(&rows);
        assert_eq!(tile_of(&shown, "youtube").as_deref(), Some("tile-0-2"));
        assert_eq!(tile_of(&shown, "roku-2").as_deref(), Some("tile-1-0"));
        assert_eq!(tile_of(&shown, "gone"), None);
        // The same app in Recently used and in its own row: back to the row it was opened from.
        let recent = Row {
            id: crate::data::RECENT_ROW.into(),
            title: "Recently used".into(),
            tiles: vec![shown[0].tiles[2].clone()],
            most_used: false,
        };
        let mut with_recent = vec![recent];
        with_recent.extend(shown.iter().cloned());
        let watch = with_recent[1].id.clone();
        assert_eq!(tile_in(&with_recent, &watch, "youtube").as_deref(), Some("tile-1-2"), "its own row");
        assert_eq!(tile_in(&with_recent, crate::data::RECENT_ROW, "youtube").as_deref(), Some("tile-0-0"));
        assert_eq!(tile_in(&with_recent, "gone-row", "youtube").as_deref(), Some("tile-0-0"), "row gone: first copy");
        assert_eq!(tile_position("tile-1-0"), Some((1, 0)));
        assert_eq!(tile_position(SETTINGS), None);
    }
}
