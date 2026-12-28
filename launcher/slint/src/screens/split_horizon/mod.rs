//! Split Horizon: the owner's Split Horizon design (Stitch,
//! `4._split_horizon`), the main family in two versions (the owner, 13
//! December 2026). Owns ui/screens/split-horizon/ and this folder.
//!
//! - Standard ([`ID`]): a large thin clock and the weather line at the top
//!   left, the gear at the top right, the person's apps as one row of tall
//!   tiles with drawn pictures along the bottom (every app once, in the
//!   order of the rows; more apps slide).
//! - Minimal ([`MINIMAL_ID`]): the same layout with only the clock, the row
//!   (plain tiles) and a quiet background.
//!
//! Focus ids: "tile-0-<n>" (the n-th app of the row), [`SETTINGS`] and
//! [`NETWORK`] (when the network status is placed in a slot). Views: "" only.
//!
//! Back on top after Settings, the app library or an app, the focus returns
//! to the app it was on, if that app is still there (`return_focus`); Home
//! goes to the first app, as on every shell.

use launcher_core::protocol::Action;
use slint::{ComponentHandle, Model, ModelRc, VecModel};

use super::living_room::fallback_rows;
use super::{Ctx, Screen};
use crate::SplitHorizonState;
use crate::core::widgets::{Layout, ShellSlots, Size, Slot};
use crate::data::{Row, Tile, TileAction, home_rows_model, on_app_shelf};

pub const ID: &str = "split-horizon";
pub const MINIMAL_ID: &str = "horizon-minimal";
pub const SETTINGS: &str = "split-horizon-settings";
pub const NETWORK: &str = "split-horizon-network";

/// Standard's top left: the time, and the weather under it (the owner's
/// design); the date and the network status are off.
pub static SLOTS: ShellSlots = ShellSlots {
    slots: &[
        Slot { id: "clock", name: "Top left, big", size: Size::Large },
        Slot { id: "line", name: "Under it, small", size: Size::Small },
    ],
    defaults: &[("clock", "clock"), ("weather", "line")],
};

/// Minimal's one place: the time.
pub static MINIMAL_SLOTS: ShellSlots = ShellSlots {
    slots: &[Slot { id: "clock", name: "Top left, big", size: Size::Large }],
    defaults: &[("clock", "clock")],
};

pub fn make() -> Box<dyn Screen> {
    Box::new(SplitHorizon { id: ID, ..SplitHorizon::default() })
}

pub fn make_minimal() -> Box<dyn Screen> {
    Box::new(SplitHorizon { id: MINIMAL_ID, ..SplitHorizon::default() })
}

#[derive(Default)]
struct SplitHorizon {
    /// [`ID`] or [`MINIMAL_ID`].
    id: &'static str,
    /// The row as shown, with each app's row.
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

/// The design's symbol for an app without a picture, from the words of its
/// name (SplitHorizonTokens.symbols): 0 film, 1 music, 2 games, 3 photos,
/// 4 web; -1 for any other name (the tile shows its letters).
fn symbol(name: &str) -> i32 {
    const WORDS: [&[&str]; 5] = [
        &["movie", "movies", "film", "films", "video", "videos", "cinema"],
        &["music", "songs", "radio", "podcast", "podcasts"],
        &["arcade", "game", "games", "gaming"],
        &["gallery", "photo", "photos", "picture", "pictures"],
        &["web", "browser", "internet"],
    ];
    let name = name.to_lowercase();
    let has = |list: &[&str]| name.split(|c: char| !c.is_alphanumeric()).any(|w| list.contains(&w));
    WORDS.iter().position(|list| has(list)).map_or(-1, |i| i as i32)
}

/// "tile-0-4" -> 4.
fn tile_index(item: &str) -> Option<usize> {
    item.strip_prefix("tile-0-")?.parse().ok()
}

fn tile_id(index: usize) -> String {
    format!("tile-0-{index}")
}

impl SplitHorizon {
    fn minimal(&self) -> bool {
        self.id == MINIMAL_ID
    }

    fn slots(&self) -> &'static ShellSlots {
        if self.minimal() { &MINIMAL_SLOTS } else { &SLOTS }
    }

    fn layout(&self, ctx: &Ctx) -> Layout {
        Layout::resolve(self.slots(), ctx.shared.home_widgets.get(self.id).map(Vec::as_slice))
    }

    fn show(&mut self, ctx: &mut Ctx) {
        self.apps = placed(&ctx.shared.lasting_rows());
        let row = Row {
            id: self.id.into(),
            title: String::new(),
            tiles: self.apps.iter().map(|(t, _)| t.clone()).collect(),
            most_used: false,
        };
        let state = ctx.ui.global::<SplitHorizonState>();
        let tiles = home_rows_model(ctx, self.id, std::slice::from_ref(&row));
        state.set_tiles(tiles.row_data(0).map(|r| r.tiles).unwrap_or_default());
        let symbols: Vec<i32> = self.apps.iter().map(|(t, _)| symbol(&t.name)).collect();
        state.set_symbols(ModelRc::new(VecModel::from(symbols)));
        state.set_minimal(self.minimal());
        if let Some(w) = &ctx.shared.weather {
            state.set_weather_label(format!("Weather in {}", w.place).into());
            state.set_weather_words(w.now.description.as_str().into());
        }
        let layout = self.layout(ctx);
        state.set_slot_clock(layout.in_slot("clock").into());
        state.set_slot_line(if self.minimal() { "".into() } else { layout.in_slot("line").into() });
        let focused = ctx.ui.global::<crate::Focus>().get_focused();
        self.point_at(ctx, &focused);
    }

    fn point_at(&self, ctx: &Ctx, item: &str) {
        let state = ctx.ui.global::<SplitHorizonState>();
        match tile_index(item).filter(|i| *i < self.apps.len()) {
            Some(i) => state.set_active(i as i32),
            None if item == SETTINGS || item == NETWORK => state.set_active(-1),
            None => {}
        }
    }

    fn is_home(&self, ctx: &Ctx) -> bool {
        ctx.shared.home == self.id
    }
}

impl Screen for SplitHorizon {
    fn enter(&mut self, ctx: &mut Ctx, _view: &str) {
        self.last_app = None;
        ctx.ui.global::<SplitHorizonState>().set_active(0);
        self.show(ctx);
        self.point_at(ctx, &tile_id(0));
    }

    fn data_changed(&mut self, ctx: &mut Ctx) {
        if self.is_home(ctx) {
            self.show(ctx);
        }
    }

    fn skin_changed(&mut self, ctx: &mut Ctx, _look: &crate::skin::Look) {
        // The tiles carry colours that depend on the skin (plain tiles).
        if self.is_home(ctx) {
            self.show(ctx);
        }
    }

    fn focus_changed(&mut self, ctx: &mut Ctx, item: &str) {
        if let Some((t, _)) = tile_index(item).and_then(|i| self.apps.get(i)) {
            self.last_app = Some(t.id.clone());
        }
        self.point_at(ctx, item);
    }

    /// Left and Right go along the row (its ends stay put: the row may run
    /// off the screen, where the core's walk cannot see); Up from an app goes
    /// to the gear at the top right, Down from the top back to the app it
    /// came from; Left from the gear reaches the network status when it is
    /// shown.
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
        let network_shown = self.layout(ctx).get("network").is_some_and(|p| p.on);
        let back = |me: &mut Self, ctx: &mut Ctx| me.return_focus(ctx).or_else(|| Some(tile_id(0)));
        match (from, action) {
            (SETTINGS | NETWORK, Action::Down) if !self.apps.is_empty() => back(self, ctx),
            (SETTINGS, Action::Left) if network_shown => Some(NETWORK.to_string()),
            (SETTINGS, _) => Some(SETTINGS.to_string()),
            (NETWORK, Action::Right) => Some(SETTINGS.to_string()),
            (NETWORK, _) => Some(NETWORK.to_string()),
            _ => None,
        }
    }

    fn return_focus(&mut self, _ctx: &mut Ctx) -> Option<String> {
        let app = self.last_app.as_ref()?;
        self.apps.iter().position(|(t, _)| &t.id == app).map(tile_id)
    }

    fn menu(&mut self, ctx: &mut Ctx, focused: &str) {
        if let Some((tile, row)) = tile_index(focused).and_then(|i| self.apps.get(i))
            && tile.action == TileAction::App
        {
            ctx.open_tile_menu(&tile.id, row);
        }
    }

    fn select(&mut self, ctx: &mut Ctx, item: &str) {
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
    fn an_app_without_a_picture_gets_a_symbol_from_its_name() {
        assert_eq!(["Movies", "Music", "Arcade", "Gallery", "Web"].map(symbol), [0, 1, 2, 3, 4], "the design's five");
        assert_eq!(symbol("Aleksandra's Films"), 0, "a word inside the name");
        assert_eq!(symbol("Webex"), -1, "whole words only");
        assert_eq!(symbol("Jellyfin"), -1);
    }

    #[test]
    fn ids_and_the_top_left() {
        assert_eq!(tile_index("tile-0-12"), Some(12));
        assert_eq!(tile_index("tile-1-0"), None);
        assert_eq!(tile_index(SETTINGS), None);
        for slots in [&SLOTS, &MINIMAL_SLOTS] {
            for (widget, slot) in slots.defaults {
                assert!(slots.slots.iter().any(|s| s.id == *slot), "{widget} in {slot}");
            }
        }
        let layout = Layout::resolve(&SLOTS, None);
        assert_eq!(["clock", "line"].map(|s| layout.in_slot(s)), ["clock", "weather"], "the owner's design");
        let minimal = Layout::resolve(&MINIMAL_SLOTS, None);
        assert_eq!(minimal.in_slot("clock"), "clock", "Minimal: only the clock");
        assert!(!minimal.get("weather").is_some_and(|p| p.on), "Minimal: no weather line");
    }
}
