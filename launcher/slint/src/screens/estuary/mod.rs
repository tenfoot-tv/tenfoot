//! Estuary: Kodi's Estuary home screen 1:1 (the owner, 18 December 2026).
//! Owns ui/screens/estuary/ and this folder.
//!
//! The side menu on the left is the person's rows; the power, settings and
//! search buttons sit above it. Beside it every row is a shelf of square
//! cards under its name, as Estuary stacks its widgets: the chosen row's at
//! the top, the next ones below it.
//!
//! Keys, as in Estuary: on the menu Up and Down choose a row (the cards
//! follow), Up from the first row goes to the buttons and Down from the last
//! one too; Right or OK goes to the row's cards. Left and Right go along the
//! cards, Left from the first one goes back to the menu, as does Back. Up and
//! Down on a card go to the row above and below, where its focus last was. On the buttons Left and Right go along them, Down
//! goes to the menu. Home goes to the first card of the first row.
//!
//! Focus ids: "tile-<row>-<col>" (rows as shown: the Recently used row when
//! it is on, then the person's rows; the first of the person's rows ends in
//! "Add an app"), [`menu_id`], [`POWER`], [`SETTINGS`] and [`SEARCH`].

use launcher_core::protocol::Action;
use slint::{ComponentHandle, Model, ModelRc, VecModel};

use super::discover_rail::rail_icon;
use super::living_room::{ADD_APP_TILE, add_app_tile, shown_rows};
use super::{Ctx, Guarded, Screen, now_playing};
use crate::core::widgets::{Layout, ShellSlots, Size, Slot};
use crate::data::{Row, TileAction, rows_model};
use crate::{EstuaryEntry, EstuaryShelf, EstuaryState, EstuaryTile};

pub const ID: &str = "estuary";
pub const POWER: &str = "estuary-power";
pub const SETTINGS: &str = "estuary-settings";
pub const SEARCH: &str = "estuary-search";
const MENU: &str = "estuary-row-";
/// The buttons above the menu, left to right.
const BUTTONS: [&str; 3] = [POWER, SETTINGS, SEARCH];
/// Back from a card goes to the menu.
const BACK_KEY: &str = "estuary";

/// The clock top right, as in Estuary.
pub static SLOTS: ShellSlots = ShellSlots {
    slots: &[Slot { id: "clock", name: "Top right", size: Size::Large }],
    defaults: &[("clock", "clock")],
};

pub fn make() -> Box<dyn Screen> {
    Box::new(Estuary::default())
}

/// The menu entry of row `r`.
pub fn menu_id(r: usize) -> String {
    format!("{MENU}{r}")
}

fn tile_id(r: usize, c: usize) -> String {
    format!("tile-{r}-{c}")
}

/// What a focus id names on Estuary.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Target {
    Tile(usize, usize),
    Menu(usize),
    /// A button above the menu (BUTTONS).
    Button(usize),
    #[default]
    Other,
}

fn target(item: &str) -> Target {
    match item {
        _ if BUTTONS.contains(&item) => Target::Button(BUTTONS.iter().position(|b| *b == item).unwrap_or(0)),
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
struct Estuary {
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

impl Estuary {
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
        self.tile_of(self.chosen)
    }

    fn show(&mut self, ctx: &mut Ctx) {
        self.rows = shown_rows(&ctx.shared.home_rows());
        self.last_col.resize(self.rows.len(), 0);
        self.chosen = self.chosen.min(self.last());
        let menu: Vec<EstuaryEntry> = self
            .rows
            .iter()
            .enumerate()
            .map(|(r, row)| EstuaryEntry {
                fid: menu_id(r).into(),
                title: row.title.as_str().into(),
                icon: rail_icon(&row.title),
            })
            .collect();
        let state = ctx.ui.global::<EstuaryState>();
        state.set_menu(ModelRc::new(VecModel::from(menu)));
        state.set_slot_clock(Self::layout(ctx).in_slot("clock").into());
        self.show_tiles(ctx);
    }

    /// Every row's apps, each row a shelf.
    fn show_tiles(&self, ctx: &Ctx) {
        let state = ctx.ui.global::<EstuaryState>();
        let model = rows_model(ctx.ui, &self.rows);
        let shelves: Vec<EstuaryShelf> = self
            .rows
            .iter()
            .enumerate()
            .map(|(r, row)| {
                let data = model.row_data(r).map(|d| d.tiles).unwrap_or_default();
                let tiles: Vec<EstuaryTile> = row
                    .tiles
                    .iter()
                    .enumerate()
                    .map(|(c, t)| EstuaryTile {
                        fid: tile_id(r, c).into(),
                        label: if t.running { format!("{}, still open", t.name) } else { t.name.clone() }.into(),
                        data: data.row_data(c).unwrap_or_default(),
                    })
                    .collect();
                EstuaryShelf {
                    title: row.title.as_str().into(),
                    tiles: ModelRc::new(VecModel::from(tiles)),
                    col: self.last_col.get(r).copied().unwrap_or(0) as i32,
                }
            })
            .collect();
        state.set_shelves(ModelRc::new(VecModel::from(shelves)));
        state.set_chosen(self.chosen as i32);
        self.point_at(ctx);
    }

    fn point_at(&self, ctx: &Ctx) {
        let state = ctx.ui.global::<EstuaryState>();
        state.set_active(match self.at {
            Target::Tile(_, c) => c as i32,
            _ => -1,
        });
        // Each shelf keeps the card its focus was last on in view.
        let shelves = state.get_shelves();
        for (r, col) in self.last_col.iter().enumerate() {
            if let Some(mut shelf) = shelves.row_data(r)
                && shelf.col != *col as i32
            {
                shelf.col = *col as i32;
                shelves.set_row_data(r, shelf);
            }
        }
        state.set_in_menu(matches!(self.at, Target::Menu(_) | Target::Button(_)));
    }

    /// Brings row `r` to the top.
    fn choose(&mut self, ctx: &Ctx, r: usize) {
        let r = r.min(self.last());
        if r != self.chosen {
            self.chosen = r;
            ctx.ui.global::<EstuaryState>().set_chosen(r as i32);
        }
    }

    /// Row `r`'s card its focus was last on.
    fn tile_of(&self, r: usize) -> String {
        let most = self.rows.get(r).map_or(0, |row| row.tiles.len().saturating_sub(1));
        tile_id(r, self.last_col.get(r).map_or(0, |c| (*c).min(most)))
    }

    /// Search: Add an app, into the chosen row when it is one of the
    /// person's own, else into their first.
    fn search(&self, ctx: &mut Ctx) {
        let own = |r: usize| {
            self.rows.get(r).map(|row| row.id.clone()).filter(|id| ctx.shared.rows.iter().any(|row| row.id == *id))
        };
        match own(self.chosen).or_else(|| ctx.shared.rows.first().map(|row| row.id.clone())) {
            Some(id) => ctx.open_add_app(&id),
            None => ctx.open_tile(&add_app_tile(ADD_APP_TILE)),
        }
    }

    fn release_back(&mut self, ctx: &mut Ctx) {
        if self.back_taken {
            self.back_taken = false;
            ctx.pop_back(BACK_KEY);
        }
    }
}

impl Screen for Estuary {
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
        self.show_tiles(ctx);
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
                self.choose(ctx, r);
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

    fn arrow(&mut self, _ctx: &mut Ctx, from: &str, action: Action) -> Option<String> {
        // A key: the viewer is back on this page.
        self.away = None;
        Some(match (target(from), action) {
            (Target::Tile(r, 0), Action::Left) => menu_id(r),
            (Target::Tile(r, c), Action::Left) => tile_id(r, c - 1),
            (Target::Tile(r, c), Action::Right) => {
                let most = self.rows.get(r).map_or(0, |row| row.tiles.len().saturating_sub(1));
                tile_id(r, (c + 1).min(most))
            }
            (Target::Tile(r, _), Action::Up) if r > 0 => self.tile_of(r - 1),
            (Target::Tile(r, _), Action::Down) if r < self.last() => self.tile_of(r + 1),
            (Target::Menu(0), Action::Up) => SETTINGS.to_string(),
            (Target::Menu(r), Action::Up) => menu_id(r - 1),
            (Target::Menu(r), Action::Down) if r < self.last() => menu_id(r + 1),
            (Target::Menu(_), Action::Down) => SETTINGS.to_string(),
            (Target::Menu(_), Action::Right) => self.tile(),
            (Target::Button(b), Action::Left) => BUTTONS[b.saturating_sub(1)].to_string(),
            (Target::Button(b), Action::Right) => BUTTONS[(b + 1).min(BUTTONS.len() - 1)].to_string(),
            (Target::Button(_), Action::Down) => menu_id(self.chosen),
            (Target::Button(_), Action::Up) => menu_id(self.last()),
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
            // Power uses the same settings code gate.
            Target::Button(0) => settings(ctx, "exit"),
            Target::Button(1) => settings(ctx, ""),
            Target::Button(_) => self.search(ctx),
            Target::Other => return,
        }
        self.away = Some(item.to_string());
    }
}

fn settings(ctx: &mut Ctx, view: &str) {
    if ctx.needs_code(Guarded::Settings) {
        ctx.open("settings", &format!("code-then-settings/{view}"));
    } else {
        ctx.open("settings", view);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn focus_ids_name_tiles_the_menu_and_the_buttons() {
        assert_eq!(target("tile-2-5"), Target::Tile(2, 5));
        assert_eq!(target(&menu_id(3)), Target::Menu(3));
        assert_eq!(target(POWER), Target::Button(0));
        assert_eq!(target(SETTINGS), Target::Button(1));
        assert_eq!(target(SEARCH), Target::Button(2));
        assert_eq!(target("tile-x-1"), Target::Other);
        assert_eq!(target("estuary-row-x"), Target::Other);
    }

    #[test]
    fn the_clock_is_top_right() {
        assert_eq!(Layout::resolve(&SLOTS, None).in_slot("clock"), "clock");
    }
}
