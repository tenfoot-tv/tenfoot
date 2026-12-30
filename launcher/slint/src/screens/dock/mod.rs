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
//! No Dock (`no_dock`) and App Grid (`app_grid`) are this home screen drawn
//! another way: a [`Kind`] each, with the same rows, corner, forecast, player
//! and [`DockState`].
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
use crate::data::{Row, TileAction, bare_logo, card_ink, home_rows_model, logo_rows_model, logo_says_name, plates};
use crate::{AppGridState, DockApp, DockRow, DockState, Focus, HomeData, NowPlaying, Tokens};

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

/// How a home screen made of the Dock's parts differs from it.
pub struct Kind {
    pub id: &'static str,
    pub slots: &'static ShellSlots,
    /// The places left to right as the arrows go through them; [`SONG`] also
    /// stands for a network warning, and [`SETTINGS`] for itself.
    pub order: &'static [&'static str],
    /// How the apps are drawn.
    pub icons: Icons,
    /// Up and Down go line by line through each row, as many apps a line as
    /// this says; otherwise a row is one line.
    pub across: Option<fn(&Ctx) -> usize>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icons {
    /// The person's own pictures.
    Own,
    /// Bare logos on the picture.
    Bare,
    /// Logos on cards in the apps' own colours.
    Cards,
}

static KIND: Kind = Kind {
    id: ID,
    slots: &SLOTS,
    order: &[SONG, "left", "middle", "right", SETTINGS],
    icons: Icons::Own,
    across: None,
};

pub fn make() -> Box<dyn Screen> {
    make_kind(&KIND)
}

pub fn make_kind(kind: &'static Kind) -> Box<dyn Screen> {
    Box::new(Dock { kind, rows: Vec::new(), slots: Default::default(), open: Open::default(), last_app: None })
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

struct Dock {
    kind: &'static Kind,
    /// The rows as shown.
    rows: Vec<Row>,
    /// The widget in each place: [`PLACES`].
    slots: [String; 4],
    open: Open,
    /// The row and the app that had the focus last.
    last_app: Option<(String, String)>,
}

/// The places a home screen of this kind can have.
const PLACES: [&str; 4] = ["left", "middle", "right", "main"];

/// Up or Down from the app at `(r, c)` where rows go on over several lines of
/// `across` apps: the app above or below it, in the next row where this one
/// ends. `None`: there is no line that way.
fn next_line(counts: &[usize], (r, c): (usize, usize), across: usize, down: bool) -> Option<(usize, usize)> {
    let (line, col) = (c / across, c % across);
    let lines = |r: usize| counts[r].div_ceil(across).max(1);
    let (r, line) = match (down, line) {
        (true, l) if l + 1 < lines(r) => (r, l + 1),
        (true, _) if r + 1 < counts.len() => (r + 1, 0),
        (false, l) if l > 0 => (r, l - 1),
        (false, _) if r > 0 => (r - 1, lines(r - 1) - 1),
        _ => return None,
    };
    Some((r, (line * across + col).min(counts[r].saturating_sub(1))))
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
        let id = self.kind.id;
        let themed = ctx.shared.icon_tones(id, ctx.ui.global::<Tokens>().get_skin_color_accent()).is_some();
        let bare = self.kind.icons == Icons::Bare && !themed;
        let model = match self.kind.icons {
            Icons::Cards => logo_rows_model(ctx, id, &self.rows),
            Icons::Own | Icons::Bare => home_rows_model(ctx, id, &self.rows),
        };
        let rows: Vec<DockRow> = model
            .iter()
            .zip(&self.rows)
            .map(|(drawn, row)| {
                let apps: Vec<DockApp> = drawn
                    .tiles
                    .iter()
                    .zip(&row.tiles)
                    .map(|(data, tile)| {
                        let [plate, lit_plate] = plates(ctx.ui, tile, &data);
                        let [quiet, logo] = bare.then(|| bare_logo(ctx.ui, tile)).flatten().unwrap_or_default();
                        let (card, ink) = card_ink(ctx.ui, &data);
                        let named = data.logo && logo_says_name(&tile.name);
                        DockApp { data, plate, lit_plate, quiet, logo, card, ink, named }
                    })
                    .collect();
                DockRow { title: drawn.title, apps: ModelRc::from(std::rc::Rc::new(VecModel::from(apps))) }
            })
            .collect();
        let counts: Vec<i32> = self.rows.iter().map(|r| r.tiles.len() as i32).collect();
        ctx.ui.global::<AppGridState>().set_counts(ModelRc::from(std::rc::Rc::new(VecModel::from(counts))));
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
        living_room::show_weather_words(ctx);
        let layout = Layout::resolve(self.kind.slots, ctx.shared.home_widgets.get(id).map(Vec::as_slice));
        self.slots = PLACES.map(|slot| layout.in_slot(slot).to_string());
        state.set_slot_left(self.slots[0].as_str().into());
        state.set_slot_middle(self.slots[1].as_str().into());
        state.set_slot_right(self.slots[2].as_str().into());
        state.set_slot_main(self.slots[3].as_str().into());
        // The shell's own settings (shell.json `options`, chosen in Themes).
        state.set_solid(ctx.shared.shell_option(id, "panels") == "solid");
        state.set_same_size(ctx.shared.shell_option(id, "selected-app") == "same");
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
        let playing = ctx.ui.global::<NowPlaying>().get_shown();
        let warned = ctx.ui.global::<HomeData>().get_network_warning() && !self.slots.iter().any(|w| w == "network");
        let in_place = |place: &str| PLACES.iter().position(|p| *p == place).map_or("", |i| self.slots[i].as_str());
        let mut items = Vec::new();
        for place in self.kind.order {
            match *place {
                SETTINGS => items.push(SETTINGS),
                SONG => items.extend([playing.then_some(SONG), warned.then_some(NETWORK)].into_iter().flatten()),
                place => match in_place(place) {
                    "weather" => items.push(WEATHER),
                    "network" => items.push(NETWORK),
                    _ => {}
                },
            }
        }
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

    fn is_home(&self, ctx: &Ctx) -> bool {
        ctx.shared.home == self.kind.id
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
        if self.is_home(ctx) {
            self.show(ctx);
            // The selected app may have moved: the focus goes with it.
            let item = self.dock_item(ctx);
            let focused = ctx.ui.global::<Focus>().get_focused();
            if tile_position(&focused).is_some() && focused != item.as_str() {
                ctx.focus_item(&item);
            }
        }
    }

    fn skin_changed(&mut self, ctx: &mut Ctx, _look: &crate::skin::Look) {
        if self.is_home(ctx) {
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
            // What plays first, then the weather.
            let up = || {
                let corner = self.corner(ctx);
                corner.iter().find(|i| **i == SONG).or(corner.first()).map(ToString::to_string)
            };
            if let (Some(across), Action::Up | Action::Down) = (self.kind.across, action) {
                let counts: Vec<usize> = self.rows.iter().map(|r| r.tiles.len()).collect();
                let down = action == Action::Down;
                return match next_line(&counts, (r, c), across(ctx).max(1), down) {
                    Some((r, c)) => tile(r, c),
                    None if down => stay,
                    None => up(),
                };
            }
            return match action {
                Action::Left => tile(r, c.saturating_sub(1)),
                Action::Right => tile(r, (c + 1).min(last)),
                Action::Up if r > 0 => tile(r - 1, c.min(self.rows[r - 1].tiles.len().saturating_sub(1))),
                Action::Up => up(),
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
    fn up_and_down_go_line_by_line_through_long_rows() {
        // Three apps, then fourteen on three lines of six, six and two.
        let next = |at, down| next_line(&[3, 14], at, 6, down);
        assert_eq!(next((0, 1), true), Some((1, 1)));
        assert_eq!(next((1, 1), true), Some((1, 7)));
        assert_eq!(next((1, 10), true), Some((1, 13)), "a short line: its last app");
        assert_eq!(next((1, 13), true), None);
        assert_eq!(next((1, 12), false), Some((1, 6)));
        assert_eq!(next((1, 5), false), Some((0, 2)));
        assert_eq!(next((0, 0), false), None);
    }

    #[test]
    fn what_is_open_stays_open_only_around_its_item() {
        assert!(Open::Song.keeps(SONG) && Open::Song.keeps(now_playing::NEXT));
        assert!(!Open::Song.keeps(WEATHER) && !Open::Weather.keeps(now_playing::NEXT));
        assert!(Open::Weather.keeps(WEATHER) && !Open::Weather.keeps("tile-0-0"));
        assert!(!Open::Nothing.keeps(SETTINGS));
    }
}
