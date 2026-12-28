//! Rainy Window: the owner's Rainy Window design (Stitch, final HTML re-sent
//! 13 December 2026) on the owner's dusk city picture. Owns
//! ui/screens/rainy-window/ and this folder.
//!
//! The picture fills the screen; the clock and the weather line sit at the
//! top left; the person's apps are one dock at the bottom, five across
//! (every app once, in the order of the rows; more apps slide); Settings
//! sits under the dock at the right. The shell's setting "Falling rain"
//! (off by default) moves the owner's rain over the picture.
//!
//! Focus ids: "tile-0-<n>" (the n-th app of the dock), [`SETTINGS`] and
//! [`NETWORK`] (when the network status is placed in a slot). Views: "" only.
//!
//! Back on top after Settings, the app library or an app, the focus returns
//! to the app it was on, if that app is still there (`return_focus`); Home
//! goes to the first app, as on every shell.

use launcher_core::protocol::Action;
use slint::{ComponentHandle, Model};

use super::living_room::fallback_rows;
use super::{Ctx, Screen};
use crate::RainyWindowState;
use crate::core::widgets::{Layout, ShellSlots, Size, Slot};
use crate::data::{Row, Tile, TileAction, home_rows_model, on_app_shelf};

pub const ID: &str = "rainy-window";
pub const SETTINGS: &str = "rainy-window-settings";
pub const NETWORK: &str = "rainy-window-network";

/// The top left's two places. The defaults are the owner's design: the time,
/// and the weather under it; the date and the network status are off.
pub static SLOTS: ShellSlots = ShellSlots {
    slots: &[
        Slot { id: "clock", name: "Top left, big", size: Size::Large },
        Slot { id: "line", name: "Under it, small", size: Size::Small },
    ],
    defaults: &[("clock", "clock"), ("weather", "line")],
};

pub fn make() -> Box<dyn Screen> {
    Box::new(RainyWindow::default())
}

#[derive(Default)]
struct RainyWindow {
    /// The dock as shown, with each app's row.
    apps: Vec<(Tile, String)>,
    /// The app that had the focus last, by its id.
    last_app: Option<String>,
}

/// Every app once, in the order of the rows (with the row it comes from).
/// Settings and the other launcher tiles have their own places or none; no
/// apps at all: the Living Room's one "Add an app" tile.
fn placed(rows: &[Row]) -> Vec<(Tile, String)> {
    let mut apps: Vec<(Tile, String)> = Vec::new();
    for row in rows {
        for tile in row.tiles.iter().filter(|t| on_app_shelf(row, t)) {
            if !apps.iter().any(|(t, _)| t.id == tile.id) {
                apps.push((tile.clone(), row.id.clone()));
            }
        }
    }
    if apps.is_empty() {
        apps = fallback_rows().into_iter().flat_map(|r| r.tiles).map(|t| (t, String::new())).collect();
    }
    apps
}

/// "tile-0-4" -> 4.
fn tile_index(item: &str) -> Option<usize> {
    item.strip_prefix("tile-0-")?.parse().ok()
}

fn tile_id(index: usize) -> String {
    format!("tile-0-{index}")
}

impl RainyWindow {
    fn show(&mut self, ctx: &mut Ctx) {
        self.apps = placed(&ctx.shared.lasting_rows());
        let row = Row {
            id: ID.into(),
            title: String::new(),
            tiles: self.apps.iter().map(|(t, _)| t.clone()).collect(),
            most_used: false,
        };
        let state = ctx.ui.global::<RainyWindowState>();
        let tiles = home_rows_model(ctx, ID, std::slice::from_ref(&row));
        state.set_tiles(tiles.row_data(0).map(|r| r.tiles).unwrap_or_default());
        if let Some(w) = &ctx.shared.weather {
            state.set_weather_label(format!("Weather in {}", w.place).into());
            state.set_weather_words(w.now.description.as_str().into());
        }
        state.set_rain(ctx.shared.shell_option(ID, "rain") == "on");
        let layout = Layout::resolve(&SLOTS, ctx.shared.home_widgets.get(ID).map(Vec::as_slice));
        state.set_slot_clock(layout.in_slot("clock").into());
        state.set_slot_line(layout.in_slot("line").into());
        let focused = ctx.ui.global::<crate::Focus>().get_focused();
        self.point_at(ctx, &focused);
    }

    fn point_at(&self, ctx: &Ctx, item: &str) {
        let state = ctx.ui.global::<RainyWindowState>();
        match tile_index(item).filter(|i| *i < self.apps.len()) {
            Some(i) => state.set_active(i as i32),
            None if item == SETTINGS || item == NETWORK => state.set_active(-1),
            None => {}
        }
    }

    /// A key was pressed: the rain (when on) runs again for five minutes.
    fn wake(ctx: &Ctx) {
        let state = ctx.ui.global::<RainyWindowState>();
        state.set_wake(state.get_wake().wrapping_add(1));
    }

    fn is_home(ctx: &Ctx) -> bool {
        ctx.shared.home == ID
    }
}

impl Screen for RainyWindow {
    fn enter(&mut self, ctx: &mut Ctx, _view: &str) {
        self.last_app = None;
        ctx.ui.global::<RainyWindowState>().set_active(0);
        self.show(ctx);
        self.point_at(ctx, &tile_id(0));
        Self::wake(ctx);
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
        if let Some((t, _)) = tile_index(item).and_then(|i| self.apps.get(i)) {
            self.last_app = Some(t.id.clone());
        }
        self.point_at(ctx, item);
        Self::wake(ctx);
    }

    /// Left and Right go along the dock (its ends stay put: the dock may run
    /// off the screen, where the core's walk cannot see); Down from an app
    /// goes to Settings under the dock, Up from Settings back to the app it
    /// came from; Up from an app reaches the network status when it is shown.
    fn arrow(&mut self, ctx: &mut Ctx, from: &str, action: Action) -> Option<String> {
        Self::wake(ctx);
        if let Some(i) = tile_index(from) {
            let last = self.apps.len().checked_sub(1)?;
            let network = ctx.shared.home_widgets.get(ID).map(Vec::as_slice);
            let network_shown = Layout::resolve(&SLOTS, network).get("network").is_some_and(|p| p.on);
            return match action {
                Action::Left => Some(tile_id(i.saturating_sub(1))),
                Action::Right => Some(tile_id((i + 1).min(last))),
                Action::Down => Some(SETTINGS.to_string()),
                Action::Up => Some(if network_shown { NETWORK.to_string() } else { from.to_string() }),
                _ => None,
            };
        }
        let back = |me: &mut Self, ctx: &mut Ctx| me.return_focus(ctx).or_else(|| Some(tile_id(0)));
        match (from, action) {
            (SETTINGS, Action::Up) | (NETWORK, Action::Down) if !self.apps.is_empty() => back(self, ctx),
            (SETTINGS, Action::Down | Action::Left | Action::Right) => Some(SETTINGS.to_string()),
            _ => None,
        }
    }

    fn return_focus(&mut self, _ctx: &mut Ctx) -> Option<String> {
        let app = self.last_app.as_ref()?;
        self.apps.iter().position(|(t, _)| &t.id == app).map(tile_id)
    }

    fn menu(&mut self, ctx: &mut Ctx, focused: &str) {
        Self::wake(ctx);
        if let Some((tile, row)) = tile_index(focused).and_then(|i| self.apps.get(i))
            && tile.action == TileAction::App
        {
            ctx.open_tile_menu(&tile.id, row);
        }
    }

    fn select(&mut self, ctx: &mut Ctx, item: &str) {
        Self::wake(ctx);
        match item {
            SETTINGS => return ctx.open("settings", ""),
            NETWORK => return ctx.open("network", ""),
            _ => {}
        }
        if let Some(tile) = tile_index(item).and_then(|i| self.apps.get(i)).map(|(t, _)| t.clone()) {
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
        rows.push(Row { id: "more".into(), title: "More".into(), tiles: rows[0].tiles.clone(), most_used: false });
        let apps = placed(&rows);
        let names: Vec<&str> = apps.iter().map(|(t, _)| t.name.as_str()).collect();
        assert_eq!(names, ["Stremio", "The Roku Channel", "YouTube"]);
        assert!(apps.iter().all(|(t, row)| t.action == TileAction::App && *row == rows[0].id));
    }

    #[test]
    fn no_apps_offers_one_add_an_app_tile() {
        let apps = placed(&build_rows(&[], &[], std::path::Path::new(".")));
        assert_eq!(apps.len(), 1);
        assert!(super::super::living_room::is_add_app_tile(&apps[0].0));
    }

    #[test]
    fn ids_and_the_top_left() {
        assert_eq!(tile_index("tile-0-12"), Some(12));
        assert_eq!(tile_index("tile-1-0"), None);
        assert_eq!(tile_index(SETTINGS), None);
        for (widget, slot) in SLOTS.defaults {
            assert!(SLOTS.slots.iter().any(|s| s.id == *slot), "{widget} in {slot}");
        }
        let layout = Layout::resolve(&SLOTS, None);
        assert_eq!(["clock", "line"].map(|s| layout.in_slot(s)), ["clock", "weather"], "the owner's design");
    }
}
