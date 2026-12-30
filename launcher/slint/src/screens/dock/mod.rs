//! The Dock (the owner's picks of 29 December 2026), the home screen a new
//! install starts with: the picture, one dock of apps along the bottom, and a
//! small corner at the top right with what plays, the weather, the time and
//! Settings. Owns ui/screens/dock/ and this folder.
//!
//! Focus ids: "tile-<row>-<n>" (rows as shown: apps only, no empty rows),
//! [`SONG`] while something plays, [`WEATHER`], [`NETWORK`], [`SETTINGS`], and
//! the buttons of the card under the song (`now_playing`). Views: "", offline
//! only the card with sample data, and "weather" with the forecast open.
//!
//! OK on the song or the weather opens it and closes it again; so do Back,
//! Home and moving on. Every arrow is decided here, not by the core's walk:
//! the dock's apps change width as the focus moves.

use launcher_core::protocol::Action;
use slint::{ComponentHandle, ModelRc, VecModel};

use super::living_room;
use super::one_row::{shown_rows, tile_in, tile_position};
use super::{Ctx, Screen, now_playing};
use crate::core::widgets::{Layout, ShellSlots, Size, Slot};
use crate::data::{Row, TileAction, home_rows_model, plates};
use crate::{DockApp, DockRow, DockState, HomeData, NowPlaying};

pub const ID: &str = "dock";
pub const SONG: &str = "dock-song";
pub const WEATHER: &str = "dock-weather";
pub const NETWORK: &str = "dock-network";
pub const SETTINGS: &str = "dock-settings";

/// The view with the forecast open.
pub const WEATHER_VIEW: &str = "weather";

/// The back handler while the forecast or the player is open.
const OPEN_KEY: &str = "dock-open";

pub static SLOTS: ShellSlots = ShellSlots {
    slots: &[
        Slot { id: "left", name: "Top right, first", size: Size::Small },
        Slot { id: "middle", name: "Top right, second", size: Size::Small },
        Slot { id: "right", name: "Top right, third", size: Size::Small },
    ],
    defaults: &[("weather", "left"), ("clock", "right")],
};

pub fn make() -> Box<dyn Screen> {
    Box::new(Dock::default())
}

/// What is open besides the dock.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Open {
    #[default]
    Nothing,
    Weather,
    Song,
}

impl Open {
    fn id(self) -> &'static str {
        match self {
            Open::Nothing => "",
            Open::Weather => "weather",
            Open::Song => "song",
        }
    }

    /// The corner's item it belongs to.
    fn item(self) -> Option<&'static str> {
        match self {
            Open::Nothing => None,
            Open::Weather => Some(WEATHER),
            Open::Song => Some(SONG),
        }
    }

    /// The focus on `item` leaves it open.
    fn keeps(self, item: &str) -> bool {
        self.item() == Some(item) || (self == Open::Song && now_playing::is_button(item))
    }
}

#[derive(Default)]
struct Dock {
    /// The rows as shown.
    rows: Vec<Row>,
    /// The widget in each place of the corner.
    slots: [String; 3],
    open: Open,
    /// The row and the app that had the focus last.
    last_app: Option<(String, String)>,
}

/// The item beside `from` in a line of items; its ends stay put.
fn beside(line: &[&'static str], from: &str, action: Action) -> Option<String> {
    let at = line.iter().position(|i| *i == from)?;
    let to = match action {
        Action::Left => at.saturating_sub(1),
        Action::Right => (at + 1).min(line.len() - 1),
        _ => return None,
    };
    Some(line[to].to_string())
}

impl Dock {
    fn show(&mut self, ctx: &mut Ctx) {
        self.rows = shown_rows(&ctx.shared.home_rows());
        let state = ctx.ui.global::<DockState>();
        use slint::Model as _;
        let rows: Vec<DockRow> = home_rows_model(ctx, ID, &self.rows)
            .iter()
            .zip(&self.rows)
            .map(|(drawn, row)| {
                let apps: Vec<DockApp> = drawn
                    .tiles
                    .iter()
                    .zip(&row.tiles)
                    .map(|(data, tile)| {
                        let [plate, lit_plate] = plates(ctx.ui, tile, &data);
                        DockApp { data, plate, lit_plate }
                    })
                    .collect();
                DockRow { title: drawn.title, apps: ModelRc::from(std::rc::Rc::new(VecModel::from(apps))) }
            })
            .collect();
        state.set_longest(self.rows.iter().map(|r| r.tiles.len()).max().unwrap_or(1) as i32);
        // The app it was on may have moved, or its row be shorter now.
        let (row, col) = self
            .last_app
            .as_ref()
            .and_then(|(row, app)| tile_in(&self.rows, row, app))
            .and_then(|item| tile_position(&item))
            .unwrap_or((0, 0));
        state.set_row(row as i32);
        state.set_col(col as i32);
        state.set_rows(ModelRc::from(std::rc::Rc::new(VecModel::from(rows))));
        state.set_empty(living_room::is_empty_home(&self.rows));
        let layout = Layout::resolve(&SLOTS, ctx.shared.home_widgets.get(ID).map(Vec::as_slice));
        self.slots = ["left", "middle", "right"].map(|slot| layout.in_slot(slot).to_string());
        state.set_slot_left(self.slots[0].as_str().into());
        state.set_slot_middle(self.slots[1].as_str().into());
        state.set_slot_right(self.slots[2].as_str().into());
        // The shell's own settings (shell.json `options`, chosen in Themes).
        state.set_solid(ctx.shared.shell_option(ID, "panels") == "solid");
        state.set_same_size(ctx.shared.shell_option(ID, "selected-app") == "same");
        if self.open == Open::Weather && !self.slots.iter().any(|w| w == "weather") {
            self.set_open(ctx, Open::Nothing);
        }
        self.show_source(ctx);
    }

    /// The picture of the app that plays, when it is one of the person's own.
    fn show_source(&self, ctx: &Ctx) {
        let state = ctx.ui.global::<DockState>();
        let name = ctx.ui.global::<NowPlaying>().get_source().to_lowercase();
        let at = self
            .rows
            .iter()
            .enumerate()
            .find_map(|(r, row)| row.tiles.iter().position(|t| t.name.to_lowercase() == name).map(|c| (r, c)));
        use slint::Model as _;
        let data = at.and_then(|(r, c)| Some(state.get_rows().row_data(r)?.apps.row_data(c)?.data));
        // Only a picture: letters beside the artist would say nothing.
        let data = data.filter(|d| d.kind == 2);
        state.set_has_source(data.is_some());
        if let Some(data) = data {
            state.set_source(data);
        }
    }

    fn set_open(&mut self, ctx: &mut Ctx, open: Open) {
        if self.open == open {
            return;
        }
        if self.open != Open::Nothing {
            ctx.pop_back(OPEN_KEY);
        }
        if open != Open::Nothing {
            ctx.push_back(OPEN_KEY);
        }
        if open == Open::Song {
            self.show_source(ctx);
            crate::data::catch_up_position(ctx.ui);
        }
        self.open = open;
        ctx.ui.global::<DockState>().set_open(open.id().into());
    }

    /// The corner's items, left to right (ui/screens/dock/screen.slint `Corner`).
    fn corner(&self, ctx: &Ctx) -> Vec<&'static str> {
        let mut items = Vec::new();
        if ctx.ui.global::<NowPlaying>().get_shown() {
            items.push(SONG);
        }
        if ctx.ui.global::<HomeData>().get_network_warning() && !self.slots.iter().any(|w| w == "network") {
            items.push(NETWORK);
        }
        items.extend(self.slots.iter().filter_map(|w| match w.as_str() {
            "weather" => Some(WEATHER),
            "network" => Some(NETWORK),
            _ => None,
        }));
        items.push(SETTINGS);
        items
    }

    /// The player's buttons as the card shows them, left to right.
    fn buttons(ctx: &Ctx) -> Vec<&'static str> {
        let playing = ctx.ui.global::<NowPlaying>();
        [
            (playing.get_can_previous(), now_playing::PREVIOUS),
            (playing.get_can_play_pause(), now_playing::PLAY_PAUSE),
            (playing.get_can_next(), now_playing::NEXT),
            (playing.get_visualiser(), now_playing::VISUALISER),
        ]
        .into_iter()
        .filter_map(|(shown, id)| shown.then_some(id))
        .collect()
    }

    /// The app the focus was on last, in the dock.
    fn dock_item(&self, ctx: &Ctx) -> String {
        let state = ctx.ui.global::<DockState>();
        format!("tile-{}-{}", state.get_row(), state.get_col())
    }

    /// From the corner or the player down to the dock, which may still be
    /// behind the forecast: that closes first.
    fn back_to_dock(&mut self, ctx: &mut Ctx) {
        self.set_open(ctx, Open::Nothing);
        let item = self.dock_item(ctx);
        ctx.focus_item(&item);
    }

    /// Into the player: Play, or its first button.
    fn first_button(ctx: &Ctx) -> Option<&'static str> {
        let buttons = Self::buttons(ctx);
        buttons.iter().find(|b| **b == now_playing::PLAY_PAUSE).or(buttons.first()).copied()
    }

    fn is_home(ctx: &Ctx) -> bool {
        ctx.shared.home == ID
    }
}

impl Screen for Dock {
    fn enter(&mut self, ctx: &mut Ctx, view: &str) {
        now_playing::enter(ctx, view);
        self.last_app = None;
        self.set_open(ctx, Open::Nothing);
        self.show(ctx);
        ctx.ui.global::<DockState>().set_in_dock(true);
        let start = match view {
            WEATHER_VIEW => Open::Weather,
            "" => Open::Nothing,
            _ => Open::Song,
        };
        self.set_open(ctx, start);
        if let Some(item) = start.item() {
            ctx.focus_item(item);
        }
    }

    fn leave(&mut self, ctx: &mut Ctx) {
        self.set_open(ctx, Open::Nothing);
    }

    fn data_changed(&mut self, ctx: &mut Ctx) {
        if Self::is_home(ctx) {
            self.show(ctx);
        }
    }

    fn skin_changed(&mut self, ctx: &mut Ctx, _look: &crate::skin::Look) {
        if Self::is_home(ctx) {
            self.show(ctx);
        }
    }

    fn focus_changed(&mut self, ctx: &mut Ctx, item: &str) {
        if !self.open.keeps(item) {
            self.set_open(ctx, Open::Nothing);
        }
        let state = ctx.ui.global::<DockState>();
        let at = tile_position(item);
        state.set_in_dock(at.is_some());
        let Some((r, c)) = at else { return };
        state.set_row(r as i32);
        state.set_col(c as i32);
        let row = self.rows.get(r);
        let tile = row.and_then(|row| row.tiles.get(c)).filter(|t| t.action == TileAction::App);
        self.last_app = row.zip(tile).map(|(row, t)| (row.id.clone(), t.id.clone()));
    }

    fn arrow(&mut self, ctx: &mut Ctx, from: &str, action: Action) -> Option<String> {
        let stay = Some(from.to_string());
        if let Some((r, c)) = tile_position(from) {
            let last = self.rows.get(r)?.tiles.len().checked_sub(1)?;
            let tile = |r: usize, c: usize| Some(format!("tile-{r}-{c}"));
            return match action {
                Action::Left => tile(r, c.saturating_sub(1)),
                Action::Right => tile(r, (c + 1).min(last)),
                Action::Up if r > 0 => tile(r - 1, c.min(self.rows[r - 1].tiles.len().saturating_sub(1))),
                // What plays first, then the weather.
                Action::Up => self.corner(ctx).first().map(ToString::to_string),
                Action::Down => match self.rows.get(r + 1) {
                    Some(next) => tile(r + 1, c.min(next.tiles.len().saturating_sub(1))),
                    None => stay,
                },
                _ => None,
            };
        }
        if now_playing::is_button(from) {
            return match action {
                Action::Up => Some(SONG.to_string()),
                Action::Down => {
                    self.back_to_dock(ctx);
                    stay
                }
                _ => beside(&Self::buttons(ctx), from, action),
            };
        }
        match action {
            Action::Up => stay,
            Action::Down if from == SONG && self.open == Open::Song => match Self::first_button(ctx) {
                Some(button) => Some(button.to_string()),
                None => {
                    self.back_to_dock(ctx);
                    stay
                }
            },
            Action::Down => {
                self.back_to_dock(ctx);
                stay
            }
            _ => beside(&self.corner(ctx), from, action),
        }
    }

    fn back(&mut self, ctx: &mut Ctx, key: &str) {
        if key == OPEN_KEY {
            let item = self.open.item();
            self.set_open(ctx, Open::Nothing);
            if let Some(item) = item {
                ctx.focus_item(item);
            }
        }
    }

    fn home(&mut self, ctx: &mut Ctx) -> bool {
        self.set_open(ctx, Open::Nothing);
        false
    }

    fn return_focus(&mut self, _ctx: &mut Ctx) -> Option<String> {
        if self.open == Open::Song {
            return Some(SONG.to_string());
        }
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
            SONG if self.open == Open::Song => return self.set_open(ctx, Open::Nothing),
            WEATHER if self.open == Open::Weather => return self.set_open(ctx, Open::Nothing),
            WEATHER => return self.set_open(ctx, Open::Weather),
            SONG => {
                self.set_open(ctx, Open::Song);
                if let Some(button) = Self::first_button(ctx) {
                    ctx.focus_item(button);
                }
                return;
            }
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

    #[test]
    fn the_ends_of_a_line_stay_put() {
        let line = [WEATHER, SETTINGS];
        assert_eq!(beside(&line, WEATHER, Action::Left).as_deref(), Some(WEATHER));
        assert_eq!(beside(&line, WEATHER, Action::Right).as_deref(), Some(SETTINGS));
        assert_eq!(beside(&line, SETTINGS, Action::Right).as_deref(), Some(SETTINGS));
        assert_eq!(beside(&line, SONG, Action::Right), None);
    }

    #[test]
    fn what_is_open_stays_open_only_around_its_item() {
        assert!(Open::Song.keeps(SONG) && Open::Song.keeps(now_playing::NEXT));
        assert!(!Open::Song.keeps(WEATHER) && !Open::Weather.keeps(now_playing::NEXT));
        assert!(Open::Weather.keeps(WEATHER) && !Open::Weather.keeps("tile-0-0"));
        assert!(!Open::Nothing.keeps(SETTINGS));
    }
}
