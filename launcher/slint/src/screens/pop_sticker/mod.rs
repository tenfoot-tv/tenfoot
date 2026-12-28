//! Pop Sticker: the owner's Pop Sticker design (stitch-later/01, sent
//! 8 December 2026). Owns ui/screens/pop-sticker/ and this folder.
//!
//! Yellow dotted paper, the person's apps as one row of ink-outlined
//! stickers (every app once, in the order of the rows), the focused one
//! larger with its row's name under it; a clock card and the weather at the
//! top left, Settings at the top right, the remote's keys and the number of
//! apps at the bottom.
//!
//! Focus ids: "tile-0-<n>" (the n-th app of the row), [`SETTINGS`] and
//! [`NETWORK`] (when the network status is placed in a slot). Views: "" only
//! (the design has no place for what plays).
//!
//! Back on top after Settings, the app library or an app, the focus returns
//! to the app it was on, if that app is still there (`return_focus`); Home
//! goes to the first app, as on every shell.

use launcher_core::protocol::Action;
use slint::{ComponentHandle, Model, ModelRc, SharedString, VecModel};
use std::rc::Rc;

use super::living_room::fallback_rows;
use super::{Ctx, Screen};
use crate::PopStickerState;
use crate::core::widgets::{Layout, ShellSlots, Size, Slot};
use crate::data::{Row, Tile, TileAction, home_rows_model, on_app_shelf};

pub const ID: &str = "pop-sticker";
pub const SETTINGS: &str = "pop-sticker-settings";
pub const NETWORK: &str = "pop-sticker-network";

/// The top line's two places. The defaults are the owner's design: the time
/// on the card at the left, the weather on the pill beside it; the date and
/// the network status are off.
pub static SLOTS: ShellSlots = ShellSlots {
    slots: &[
        Slot { id: "card", name: "Top left, big", size: Size::Large },
        Slot { id: "pill", name: "Beside it, small", size: Size::Small },
    ],
    defaults: &[("clock", "card"), ("weather", "pill")],
};

pub fn make() -> Box<dyn Screen> {
    Box::new(PopSticker::default())
}

/// One app on the row, with the row it comes from.
#[derive(Clone, Debug, PartialEq)]
struct Placed {
    tile: Tile,
    row_id: String,
    row_title: String,
}

#[derive(Default)]
struct PopSticker {
    /// The row as shown.
    apps: Vec<Placed>,
    /// No apps: the one tile is "Add an app".
    empty: bool,
    /// The app that had the focus last, by its id.
    last_app: Option<String>,
}

/// Every app once, in the order of the rows (the first row an app is in
/// names it). Settings and the other launcher tiles have their own places or
/// none; no apps at all: the Living Room's one "Add an app" tile.
fn placed(rows: &[Row]) -> (Vec<Placed>, bool) {
    let mut apps: Vec<Placed> = Vec::new();
    for row in rows {
        for tile in row.tiles.iter().filter(|t| on_app_shelf(row, t)) {
            if !apps.iter().any(|p| p.tile.id == tile.id) {
                apps.push(Placed { tile: tile.clone(), row_id: row.id.clone(), row_title: row.title.clone() });
            }
        }
    }
    if !apps.is_empty() {
        return (apps, false);
    }
    let fallback = fallback_rows().into_iter().flat_map(|r| r.tiles).map(|tile| Placed {
        tile,
        row_id: String::new(),
        row_title: String::new(),
    });
    (fallback.collect(), true)
}

/// "tile-0-4" -> 4.
fn tile_index(item: &str) -> Option<usize> {
    item.strip_prefix("tile-0-")?.parse().ok()
}

fn tile_id(index: usize) -> String {
    format!("tile-0-{index}")
}

/// "6 apps pinned".
fn count_text(apps: usize, empty: bool) -> String {
    match (apps, empty) {
        (_, true) | (0, _) => "No apps yet".into(),
        (1, _) => "1 app pinned".into(),
        (n, _) => format!("{n} apps pinned"),
    }
}

/// What OK does on the focused item: "Open YouTube"; "Add an app" says itself.
fn ok_hint(name: &str, add: bool) -> String {
    if add { name.to_string() } else { format!("Open {name}") }
}

impl PopSticker {
    fn show(&mut self, ctx: &mut Ctx) {
        let (apps, empty) = placed(&ctx.shared.lasting_rows());
        self.apps = apps;
        self.empty = empty;
        let row = Row {
            id: ID.into(),
            title: String::new(),
            tiles: self.apps.iter().map(|p| p.tile.clone()).collect(),
            most_used: false,
        };
        let state = ctx.ui.global::<PopStickerState>();
        // "Add an app" is not a pinned app (in a browser).
        let count = self.apps.iter().filter(|p| p.tile.action == TileAction::App).count();
        let tiles = home_rows_model(ctx, ID, std::slice::from_ref(&row));
        let tiles = tiles.row_data(0).map(|r| r.tiles).unwrap_or_default();
        state.set_tiles(tiles);
        let kinds: Vec<SharedString> = self.apps.iter().map(|p| p.row_title.as_str().into()).collect();
        state.set_kinds(ModelRc::from(Rc::new(VecModel::from(kinds))));
        state.set_empty(empty);
        state.set_count_text(count_text(count, empty).into());
        if let Some(w) = &ctx.shared.weather {
            state.set_weather_label(format!("Weather in {}", w.place).into());
            state.set_weather_words(w.now.description.as_str().into());
        }
        let layout = Layout::resolve(&SLOTS, ctx.shared.home_widgets.get(ID).map(Vec::as_slice));
        state.set_slot_card(layout.in_slot("card").into());
        state.set_slot_pill(layout.in_slot("pill").into());
        let focused = ctx.ui.global::<crate::Focus>().get_focused();
        self.point_at(ctx, &focused);
    }

    /// The large tile and the OK hint for the item that has the focus.
    fn point_at(&self, ctx: &Ctx, item: &str) {
        let state = ctx.ui.global::<PopStickerState>();
        if let Some(p) = tile_index(item).and_then(|i| self.apps.get(i).map(|p| (i, p))) {
            state.set_active(p.0 as i32);
            state.set_ok_hint(ok_hint(&p.1.tile.name, p.1.tile.action != TileAction::App).into());
        } else if item == SETTINGS || item == NETWORK {
            state.set_active(-1);
            state.set_ok_hint(ok_hint(if item == SETTINGS { "Settings" } else { "Network" }, false).into());
        }
    }

    fn is_home(ctx: &Ctx) -> bool {
        ctx.shared.home == ID
    }
}

impl Screen for PopSticker {
    fn enter(&mut self, ctx: &mut Ctx, _view: &str) {
        self.last_app = None;
        ctx.ui.global::<PopStickerState>().set_active(0);
        self.show(ctx);
        self.point_at(ctx, &tile_id(0));
    }

    fn data_changed(&mut self, ctx: &mut Ctx) {
        if Self::is_home(ctx) {
            self.show(ctx);
        }
    }

    fn skin_changed(&mut self, ctx: &mut Ctx, _look: &crate::skin::Look) {
        // The tiles carry colours that depend on the skin (plain tiles).
        if Self::is_home(ctx) {
            self.show(ctx);
        }
    }

    fn focus_changed(&mut self, ctx: &mut Ctx, item: &str) {
        if let Some(p) = tile_index(item).and_then(|i| self.apps.get(i)) {
            self.last_app = Some(p.tile.id.clone());
        }
        self.point_at(ctx, item);
    }

    /// Left and Right go along the row (its ends stay put: the row may run
    /// off the screen, where the core's walk cannot see); Up from an app goes
    /// to Settings, Down from the top line back to the app it came from.
    fn arrow(&mut self, ctx: &mut Ctx, from: &str, action: Action) -> Option<String> {
        if let Some(i) = tile_index(from) {
            let last = self.apps.len().checked_sub(1)?;
            return match action {
                Action::Left => Some(tile_id(i.saturating_sub(1))),
                Action::Right => Some(tile_id((i + 1).min(last))),
                Action::Up => Some(SETTINGS.to_string()),
                Action::Down => Some(from.to_string()),
                _ => None,
            };
        }
        if (from == SETTINGS || from == NETWORK) && action == Action::Down && !self.apps.is_empty() {
            return self.return_focus(ctx).or_else(|| Some(tile_id(0)));
        }
        None
    }

    fn return_focus(&mut self, _ctx: &mut Ctx) -> Option<String> {
        let app = self.last_app.as_ref()?;
        self.apps.iter().position(|p| &p.tile.id == app).map(tile_id)
    }

    fn menu(&mut self, ctx: &mut Ctx, focused: &str) {
        if let Some(p) = tile_index(focused).and_then(|i| self.apps.get(i))
            && p.tile.action == TileAction::App
        {
            ctx.open_tile_menu(&p.tile.id, &p.row_id);
        }
    }

    fn select(&mut self, ctx: &mut Ctx, item: &str) {
        match item {
            SETTINGS => return ctx.open("settings", ""),
            NETWORK => return ctx.open("network", ""),
            _ => {}
        }
        if let Some(tile) = tile_index(item).and_then(|i| self.apps.get(i)).map(|p| p.tile.clone()) {
            ctx.open_tile(&tile);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::{build_rows, sample_rows};

    #[test]
    fn every_app_shows_once_in_the_order_of_the_rows() {
        let mut rows = sample_rows();
        // The same app in a second row: shown once, named by its first row.
        rows.push(Row { id: "more".into(), title: "More".into(), tiles: rows[0].tiles.clone(), most_used: false });
        let (apps, empty) = placed(&rows);
        assert!(!empty);
        let names: Vec<&str> = apps.iter().map(|p| p.tile.name.as_str()).collect();
        assert_eq!(names, ["Stremio", "The Roku Channel", "YouTube"]);
        assert!(apps.iter().all(|p| p.tile.action == TileAction::App && p.row_id == rows[0].id));
        assert_eq!(apps[0].row_title, rows[0].title);
    }

    #[test]
    fn no_apps_offers_one_add_an_app_tile() {
        let (apps, empty) = placed(&build_rows(&[], &[], std::path::Path::new(".")));
        assert!(empty);
        assert_eq!(apps.len(), 1);
        assert!(super::super::living_room::is_add_app_tile(&apps[0].tile));
        assert_eq!(count_text(apps.len(), empty), "No apps yet");
        assert_eq!(ok_hint(&apps[0].tile.name, true), "Add an app");
    }

    #[test]
    fn words_for_the_count_and_ok() {
        assert_eq!(count_text(1, false), "1 app pinned");
        assert_eq!(count_text(6, false), "6 apps pinned");
        assert_eq!(ok_hint("Reel", false), "Open Reel");
        assert_eq!(tile_index("tile-0-12"), Some(12));
        assert_eq!(tile_index("tile-1-0"), None);
        assert_eq!(tile_index(SETTINGS), None);
    }

    #[test]
    fn the_top_line_offers_every_widget_a_place() {
        for (widget, slot) in SLOTS.defaults {
            assert!(SLOTS.slots.iter().any(|s| s.id == *slot), "{widget} in {slot}");
        }
        let layout = Layout::resolve(&SLOTS, None);
        assert_eq!(["card", "pill"].map(|s| layout.in_slot(s)), ["clock", "weather"], "the owner's design");
    }
}
