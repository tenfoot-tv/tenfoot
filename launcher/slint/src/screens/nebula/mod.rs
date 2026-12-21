//! Nebula: the owner's Nebula design (`round-3-13dec/nebula`, 13 December
//! 2026). Owns ui/screens/nebula/ and this folder.
//!
//! The glass menu on the left is the person's rows, with Settings at its
//! foot; the tiles along the bottom are the chosen row's apps. While
//! something plays, its title and artist stand in the header.
//!
//! Keys: Left and Right go along the tiles, Left from the first one goes to
//! the menu. On the menu Up and Down choose a row (the tiles follow), Right
//! or OK goes to its tiles. Back from a tile goes to the menu. Up from a
//! tile goes to the network status when it is placed in a slot. Home goes to
//! the first tile of the first row.
//!
//! Focus ids: "tile-<row>-<col>" (rows as shown: the Recently used row when
//! it is on, then the person's rows, without the Settings tile; the first of
//! the person's rows ends in "Add an app"), [`menu_id`], [`SETTINGS`] and
//! [`NETWORK`].

use launcher_core::protocol::Action;
use slint::{ComponentHandle, Model, ModelRc, VecModel};

use super::discover_rail::rail_icon;
use super::living_room::shown_rows;
use super::{Ctx, Screen, now_playing};
use crate::core::widgets::{Layout, ShellSlots, Size, Slot};
use crate::data::{Row, TileAction, home_rows_model};
use crate::{NebulaEntry, NebulaState, NebulaTile};

pub const ID: &str = "nebula";
pub const SETTINGS: &str = "nebula-settings";
pub const NETWORK: &str = "nebula-network";
const MENU: &str = "nebula-row-";
/// Back from a tile goes to the menu.
const BACK_KEY: &str = "nebula";

/// The clock over the date and the weather beside them (the owner's
/// design); the network status is off.
pub static SLOTS: ShellSlots = ShellSlots {
    slots: &[
        Slot { id: "clock", name: "Top left, big", size: Size::Large },
        Slot { id: "under", name: "Top left, under the clock", size: Size::Small },
        Slot { id: "side", name: "Top, beside the clock", size: Size::Small },
    ],
    defaults: &[("clock", "clock"), ("date", "under"), ("weather", "side")],
};

pub fn make() -> Box<dyn Screen> {
    Box::new(Nebula::default())
}

/// The menu entry of row `r`.
pub fn menu_id(r: usize) -> String {
    format!("{MENU}{r}")
}

fn tile_id(r: usize, c: usize) -> String {
    format!("tile-{r}-{c}")
}

/// What a focus id names on Nebula.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Target {
    Tile(usize, usize),
    Menu(usize),
    Settings,
    Network,
    #[default]
    Other,
}

fn target(item: &str) -> Target {
    match item {
        SETTINGS => Target::Settings,
        NETWORK => Target::Network,
        _ => {
            if let Some(r) = item.strip_prefix(MENU).and_then(|r| r.parse().ok()) {
                return Target::Menu(r);
            }
            item.strip_prefix("tile-")
                .and_then(|rest| rest.split_once('-'))
                .and_then(|(r, c)| Some(Target::Tile(r.parse().ok()?, c.parse().ok()?)))
                .unwrap_or(Target::Other)
        }
    }
}

#[derive(Default)]
struct Nebula {
    /// The rows as shown.
    rows: Vec<Row>,
    /// The row whose apps the tiles are.
    chosen: usize,
    /// The tile each row's focus was last on.
    last_col: Vec<usize>,
    /// Where the focus is.
    at: Target,
    /// Another screen or an app is on top: the item to come back to. While
    /// it is set, the focus the core moves meanwhile is not remembered.
    away: Option<String>,
    /// Back is taken while the focus is on a tile.
    back_taken: bool,
}

impl Nebula {
    fn layout(ctx: &Ctx) -> Layout {
        Layout::resolve(&SLOTS, ctx.shared.home_widgets.get(ID).map(Vec::as_slice))
    }

    fn is_home(ctx: &Ctx) -> bool {
        ctx.shared.home == ID
    }

    fn last(&self) -> usize {
        self.rows.len().saturating_sub(1)
    }

    /// The tile of the chosen row its focus was last on.
    fn tile(&self) -> String {
        let most = self.rows.get(self.chosen).map_or(0, |row| row.tiles.len().saturating_sub(1));
        tile_id(self.chosen, self.last_col.get(self.chosen).map_or(0, |c| (*c).min(most)))
    }

    fn show(&mut self, ctx: &mut Ctx) {
        self.rows = shown_rows(&ctx.shared.home_rows());
        self.last_col.resize(self.rows.len(), 0);
        self.chosen = self.chosen.min(self.last());
        let menu: Vec<NebulaEntry> = self
            .rows
            .iter()
            .enumerate()
            .map(|(r, row)| NebulaEntry {
                fid: menu_id(r).into(),
                title: row.title.as_str().into(),
                icon: rail_icon(&row.title),
            })
            .collect();
        let state = ctx.ui.global::<NebulaState>();
        state.set_menu(ModelRc::new(VecModel::from(menu)));
        if let Some(w) = &ctx.shared.weather {
            state.set_weather_label(format!("Weather in {}", w.place).into());
            state.set_weather_words(w.now.description.as_str().into());
            state.set_weather_unit(w.unit.as_str().into());
        }
        let layout = Self::layout(ctx);
        state.set_slot_clock(layout.in_slot("clock").into());
        state.set_slot_under(layout.in_slot("under").into());
        state.set_slot_side(layout.in_slot("side").into());
        self.show_tiles(ctx);
    }

    /// The chosen row's apps.
    fn show_tiles(&self, ctx: &Ctx) {
        let state = ctx.ui.global::<NebulaState>();
        let Some(row) = self.rows.get(self.chosen) else { return };
        let model = home_rows_model(ctx, ID, std::slice::from_ref(row));
        let data = model.row_data(0).map(|d| d.tiles).unwrap_or_default();
        let tiles: Vec<NebulaTile> = row
            .tiles
            .iter()
            .enumerate()
            .map(|(c, t)| NebulaTile {
                fid: tile_id(self.chosen, c).into(),
                label: if t.running { format!("{}, still open", t.name) } else { t.name.clone() }.into(),
                data: data.row_data(c).unwrap_or_default(),
            })
            .collect();
        state.set_tiles(ModelRc::new(VecModel::from(tiles)));
        state.set_chosen(self.chosen as i32);
        self.point_at(ctx);
    }

    fn point_at(&self, ctx: &Ctx) {
        ctx.ui.global::<NebulaState>().set_active(match self.at {
            Target::Tile(_, c) => c as i32,
            _ => -1,
        });
    }

    /// Shows row `r`'s apps if they are not shown already.
    fn choose(&mut self, ctx: &Ctx, r: usize) {
        let r = r.min(self.last());
        if r != self.chosen {
            self.chosen = r;
            self.show_tiles(ctx);
        }
    }

    fn release_back(&mut self, ctx: &mut Ctx) {
        if self.back_taken {
            self.back_taken = false;
            ctx.pop_back(BACK_KEY);
        }
    }
}

impl Screen for Nebula {
    fn enter(&mut self, ctx: &mut Ctx, view: &str) {
        now_playing::enter(ctx, view);
        self.chosen = 0;
        self.last_col.clear();
        self.at = Target::Tile(0, 0);
        self.away = None;
        self.show(ctx);
    }

    fn leave(&mut self, ctx: &mut Ctx) {
        self.release_back(ctx);
    }

    fn data_changed(&mut self, ctx: &mut Ctx) {
        if Self::is_home(ctx) {
            self.show(ctx);
        }
    }

    fn skin_changed(&mut self, ctx: &mut Ctx, _look: &crate::skin::Look) {
        // The apps' pictures carry colours that depend on the skin.
        if Self::is_home(ctx) {
            self.show(ctx);
        }
    }

    /// Home: the first tile of the first row.
    fn home(&mut self, ctx: &mut Ctx) -> bool {
        self.release_back(ctx);
        self.away = None;
        self.last_col.fill(0);
        self.at = Target::Tile(0, 0);
        self.choose(ctx, 0);
        self.point_at(ctx);
        false
    }

    fn focus_changed(&mut self, ctx: &mut Ctx, item: &str) {
        // Moved by the core while something else is on top.
        if self.away.is_some() {
            return;
        }
        self.at = target(item);
        match self.at {
            Target::Tile(r, c) => {
                if let Some(col) = self.last_col.get_mut(r) {
                    *col = c;
                }
                if !self.back_taken {
                    self.back_taken = true;
                    ctx.push_back(BACK_KEY);
                }
            }
            // The tiles follow the menu.
            Target::Menu(r) => {
                self.choose(ctx, r);
                self.release_back(ctx);
            }
            _ => self.release_back(ctx),
        }
        self.point_at(ctx);
    }

    fn back(&mut self, ctx: &mut Ctx, key: &str) {
        if key == BACK_KEY {
            self.release_back(ctx);
            ctx.focus_item(&menu_id(self.chosen));
        }
    }

    fn arrow(&mut self, ctx: &mut Ctx, from: &str, action: Action) -> Option<String> {
        // A key: the viewer is back on this page.
        self.away = None;
        let network = Self::layout(ctx).get("network").is_some_and(|p| p.on);
        Some(match (target(from), action) {
            (Target::Tile(r, 0), Action::Left) => menu_id(r),
            (Target::Tile(r, c), Action::Left) => tile_id(r, c - 1),
            (Target::Tile(r, c), Action::Right) => {
                let most = self.rows.get(r).map_or(0, |row| row.tiles.len().saturating_sub(1));
                tile_id(r, (c + 1).min(most))
            }
            (Target::Tile(..), Action::Up) if network => NETWORK.to_string(),
            (Target::Menu(r), Action::Up) => menu_id(r.saturating_sub(1)),
            (Target::Menu(r), Action::Down) if r < self.last() => menu_id(r + 1),
            (Target::Menu(_), Action::Down) => SETTINGS.to_string(),
            // Settings is under the last row, whichever was chosen.
            (Target::Settings, Action::Up) => menu_id(self.last()),
            (Target::Menu(_) | Target::Settings, Action::Right) | (Target::Network, Action::Down) => self.tile(),
            (Target::Network, Action::Left) => menu_id(self.chosen),
            (Target::Other, _) => return None,
            _ => from.to_string(),
        })
    }

    fn return_focus(&mut self, _ctx: &mut Ctx) -> Option<String> {
        self.away.take()
    }

    fn menu(&mut self, ctx: &mut Ctx, focused: &str) {
        match target(focused) {
            // One of the person's own rows, not the automatic one.
            Target::Menu(r) => {
                let Some(id) = self.rows.get(r).map(|row| row.id.clone()) else { return };
                if !ctx.shared.rows.iter().any(|row| row.id == id) {
                    return;
                }
                ctx.open_row_menu(&id);
            }
            Target::Tile(r, c)
                if self.rows.get(r).and_then(|row| row.tiles.get(c)).is_some_and(|t| t.action == TileAction::App) =>
            {
                super::tile_menu(ctx, &self.rows, (r, c));
            }
            _ => return,
        }
        self.away = Some(focused.to_string());
    }

    fn select(&mut self, ctx: &mut Ctx, item: &str) {
        self.away = None;
        match target(item) {
            Target::Menu(r) => {
                self.choose(ctx, r);
                ctx.focus_item(&self.tile());
                return;
            }
            Target::Tile(r, c) => {
                let Some(tile) = self.rows.get(r).and_then(|row| row.tiles.get(c)).cloned() else { return };
                ctx.open_tile(&tile);
            }
            Target::Settings => ctx.open("settings", ""),
            Target::Network => ctx.open("network", ""),
            Target::Other => return,
        }
        self.away = Some(item.to_string());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn focus_ids_name_tiles_the_menu_and_the_buttons() {
        assert_eq!(target("tile-2-5"), Target::Tile(2, 5));
        assert_eq!(target(&menu_id(3)), Target::Menu(3));
        assert_eq!(target(SETTINGS), Target::Settings);
        assert_eq!(target(NETWORK), Target::Network);
        assert_eq!(target("tile-x-1"), Target::Other);
        assert_eq!(target("nebula-row-x"), Target::Other);
    }

    #[test]
    fn the_header_is_the_owners() {
        let layout = Layout::resolve(&SLOTS, None);
        assert_eq!(["clock", "under", "side"].map(|s| layout.in_slot(s)), ["clock", "date", "weather"]);
    }
}
