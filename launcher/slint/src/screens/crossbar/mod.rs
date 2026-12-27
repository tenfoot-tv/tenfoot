//! Crossbar: the owner's Crossbar design (16 December 2026). Owns
//! ui/screens/crossbar/ and this folder; paint.rs draws what lies behind.
//!
//! The columns, left to right: Settings, Files, Music, the person's rows, and
//! Games (the games on this PC). A row for music or games takes what belongs
//! to it at its end instead of a second column. Each of the person's rows
//! ends in "Edit this row".
//!
//! Keys: Left and Right change the column, Up and Down go along its items;
//! both stay at the ends. Up from the first item goes to what plays, then to
//! the network status when it is placed in a slot; Down comes back. Each
//! column remembers its item. Menu opens an app's or a row's menu. Home goes
//! to the first app of the first row.
//!
//! Focus ids: "tile-<row>-<n>" for apps (rows as shown), [`other_id`] for
//! everything else, the now-playing card's own, and [`NETWORK`].

mod paint;

use std::collections::HashMap;
use std::rc::Rc;

use launcher_core::admin::Guarded;
use launcher_core::protocol::{Action, DaemonMessage, GameTile, GamesReply, GamesRequest, UiMessage};
use slint::{ComponentHandle, Image, Model, ModelRc, VecModel};

use super::blue_bar::bar_rows;
use super::discover_rail::rail_icon;
use super::living_room::is_add_app_tile;
use super::{Ctx, Screen, icons, now_playing};
use crate::core::pictures;
use crate::core::widgets::{Layout, ShellSlots, Size, Slot};
use crate::data::{Row, Tile, TileAction, TileColors, TileIcon, rows_model};
use crate::{AppWindow, CrossbarColumn, CrossbarEntry, CrossbarState, Focus, NowPlaying};

pub const ID: &str = "crossbar";
pub const NETWORK: &str = "crossbar-network";
/// A game's cover is this high at most (its place is about 120 px at 1080p).
const COVER: u32 = 240;
/// Covers are read this far from the chosen game.
const NEAR: usize = 6;
/// The column shows this many games, the last played first; the rest are on
/// the Games wall.
const GAMES: usize = 30;

/// The pictures of CrossbarTokens.icons; 0 to 6 are `rail_icon`'s.
mod icon {
    pub const MUSIC: i32 = 5;
    pub const GAMES: i32 = 6;
    pub const SETTINGS: i32 = 7;
    pub const FILES: i32 = 8;
    pub const THEME: i32 = 9;
    pub const ADD: i32 = 10;
    pub const EDIT: i32 = 11;
    pub const WIDGETS: i32 = 12;
    pub const NETWORK: i32 = 13;
    pub const VISUALISER: i32 = 14;
    pub const RADIO: i32 = 15;
    pub const HEART: i32 = 16;
    pub const FOLDER: i32 = 17;
}

/// The weather, the date and the clock in the frame at the top right (the
/// owner's design); the network status is off.
pub static SLOTS: ShellSlots = ShellSlots {
    slots: &[
        Slot { id: "first", name: "Top right, first", size: Size::Small },
        Slot { id: "second", name: "Top right, in the middle", size: Size::Small },
        Slot { id: "third", name: "Top right, last", size: Size::Small },
    ],
    defaults: &[("weather", "first"), ("date", "second"), ("clock", "third")],
};

pub fn make() -> Box<dyn Screen> {
    Box::new(Crossbar::default())
}

/// A click on an icon turns the columns as the keys do.
pub fn wire(ui: &AppWindow, act: impl Fn(Action) + 'static) {
    paint::wire(ui);
    let weak = ui.as_weak();
    ui.global::<CrossbarState>().on_jump(move |to| {
        let Some(ui) = weak.upgrade() else { return };
        let by = to - ui.global::<CrossbarState>().get_column();
        for _ in 0..by.abs() {
            act(if by < 0 { Action::Left } else { Action::Right });
        }
    });
}

fn tile_id(r: usize, c: usize) -> String {
    format!("tile-{r}-{c}")
}

/// Item `i` of a column that is not an app of a row.
pub fn other_id(column: &str, i: usize) -> String {
    format!("{ID}-{column}-{i}")
}

/// What an item does.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Does {
    /// App `c` of row `r`.
    Tile(usize, usize),
    /// A game, by its place in `games`.
    Game(usize),
    EditRow(String),
    Open(&'static str, &'static str),
    /// A part of Settings, behind the settings code when it asks.
    Settings(&'static str),
    /// A screen of Tenfoot's own, as its tile opens it.
    Screen(&'static str),
    AddApp,
    AddRow,
    /// The visualizer, or pause where it is off.
    Song,
}

#[derive(Clone, Debug)]
struct Item {
    fid: String,
    name: String,
    note: String,
    icon: i32,
    does: Does,
}

#[derive(Clone, Debug)]
struct Column {
    /// "settings", "row-<row id>", ...
    id: String,
    title: String,
    icon: i32,
    items: Vec<Item>,
}

impl Column {
    fn push(&mut self, name: &str, note: &str, icon: i32, does: Does) {
        let key = if self.id.starts_with(ROW) { format!("more-{}", self.icon) } else { self.id.clone() };
        self.items.push(Item {
            fid: other_id(&key, self.items.len()),
            name: name.into(),
            note: note.into(),
            icon,
            does,
        });
    }
}

const ROW: &str = "row-";
const ANDROID: bool = cfg!(target_os = "android");

#[derive(Default)]
struct Crossbar {
    rows: Vec<Row>,
    columns: Vec<Column>,
    /// The chosen column, and each column's item by the column's id.
    column: usize,
    items: HashMap<String, usize>,
    entries: Rc<VecModel<CrossbarEntry>>,
    /// The games on the wall, the last played first.
    games: Vec<GameTile>,
    covers: HashMap<String, Image>,
    /// The item to come back to from another screen or an app. While it is
    /// set, the focus the core moves meanwhile is not remembered.
    away: Option<String>,
}

impl Crossbar {
    fn is_home(ctx: &Ctx) -> bool {
        ctx.shared.home == ID
    }

    fn layout(ctx: &Ctx) -> Layout {
        Layout::resolve(&SLOTS, ctx.shared.home_widgets.get(ID).map(Vec::as_slice))
    }

    /// The column Home goes to: the person's first row.
    fn first_row(&self) -> usize {
        self.columns.iter().position(|c| c.id.starts_with(ROW)).unwrap_or(0)
    }

    fn item(&self) -> usize {
        let Some(column) = self.columns.get(self.column) else { return 0 };
        self.items.get(&column.id).copied().unwrap_or(0).min(column.items.len().saturating_sub(1))
    }

    fn here(&self) -> String {
        self.columns.get(self.column).and_then(|c| c.items.get(self.item())).map(|i| i.fid.clone()).unwrap_or_default()
    }

    fn find(&self, fid: &str) -> Option<(usize, usize)> {
        self.columns.iter().enumerate().find_map(|(c, column)| {
            let i = column.items.iter().position(|i| i.fid == fid)?;
            Some((c, i))
        })
    }

    fn columns(&self, ctx: &Ctx) -> Vec<Column> {
        let column =
            |id: &str, title: &str, icon: i32| Column { id: id.into(), title: title.into(), icon, items: Vec::new() };
        let mut settings = column("settings", "Settings", icon::SETTINGS);
        settings.push("All settings", "Everything in one place", icon::SETTINGS, Does::Settings(""));
        settings.push("Look and colors", "Looks, colors and pictures", icon::THEME, Does::Screen("themes"));
        settings.push("Add an app", "Streaming, games, websites and programs", icon::ADD, Does::AddApp);
        settings.push("Add a row", "A new column for your apps", icon::ADD, Does::AddRow);
        settings.push("Widgets", "The clock, the date and the weather", icon::WIDGETS, Does::Settings("widgets"));
        settings.push("Network", "Wi-Fi and cable", icon::NETWORK, Does::Open("network", ""));
        let mut columns = vec![settings];
        // Android TV has no player of Tenfoot's own, so no files and no music.
        if !ANDROID {
            let mut files = column("files", "Files", icon::FILES);
            files.push("Files", "Videos, pictures and music on this PC", icon::FOLDER, Does::Open("files", ""));
            columns.push(files);
        }

        let music = |to: &mut Column| {
            let player = ctx.ui.global::<NowPlaying>();
            if player.get_shown() {
                let name = if player.get_title().is_empty() { player.get_source() } else { player.get_title() };
                let note = match (player.get_playing(), player.get_visualiser()) {
                    (true, true) => "Now playing · open for the visualizer",
                    (false, true) => "Paused · open for the visualizer",
                    (true, false) => "Now playing",
                    (false, false) => "Paused",
                };
                to.push(&name, note, icon::VISUALISER, Does::Song);
            }
            to.push("Radio", "Stations from everywhere", icon::RADIO, Does::Open("music", "radio"));
            to.push("Favorites", "The stations you kept", icon::HEART, Does::Open("music", "favorites"));
            to.push("My music", "The songs on this PC", icon::FOLDER, Does::Open("music", "library"));
        };
        let games = |to: &mut Column| {
            for (g, game) in self.games.iter().take(GAMES).enumerate() {
                let open = ctx.shared.background.contains(&game.id);
                let note = if open { "Still open".to_string() } else { format!("On {}", game.store.title()) };
                to.push(&game.name, &note, -1, Does::Game(g));
            }
            if !self.games.is_empty() {
                to.push("All games", "The wall of covers", icon::GAMES, Does::Open("games", ""));
            }
        };
        let has = |kind: i32| self.rows.iter().position(|r| rail_icon(&r.title) == kind);
        let (music_row, games_row) = (has(icon::MUSIC), has(icon::GAMES));
        if music_row.is_none() && !ANDROID {
            let mut own = column("music", "Music", icon::MUSIC);
            music(&mut own);
            columns.push(own);
        }
        for (r, row) in self.rows.iter().enumerate() {
            let mut own = column(&format!("{ROW}{}", row.id), &row.title, rail_icon(&row.title));
            for (c, tile) in row.tiles.iter().enumerate() {
                let adds = is_add_app_tile(tile);
                let note = match () {
                    () if tile.running => "Still open",
                    () if adds => "Streaming, games, websites and programs",
                    () => "",
                };
                own.items.push(Item {
                    fid: tile_id(r, c),
                    name: tile.name.clone(),
                    note: note.into(),
                    icon: if adds { icon::ADD } else { -1 },
                    does: Does::Tile(r, c),
                });
            }
            if music_row == Some(r) && !ANDROID {
                music(&mut own);
            }
            if games_row == Some(r) {
                games(&mut own);
            }
            // One of the person's own, not the automatic one.
            if ctx.shared.rows.iter().any(|mine| mine.id == row.id) {
                own.items.push(Item {
                    fid: other_id("edit", r),
                    name: "Edit this row".into(),
                    note: "Add apps, change its name or its place".into(),
                    icon: icon::EDIT,
                    does: Does::EditRow(row.id.clone()),
                });
            }
            columns.push(own);
        }
        if games_row.is_none() && !self.games.is_empty() {
            let mut own = column("games", "Games", icon::GAMES);
            games(&mut own);
            columns.push(own);
        }
        columns
    }

    fn show(&mut self, ctx: &mut Ctx) {
        let was = self.columns.get(self.column).map(|c| c.id.clone());
        self.rows = bar_rows(&ctx.shared.home_rows());
        self.columns = self.columns(ctx);
        // The chosen column may have moved, or be gone.
        self.column = was
            .and_then(|id| self.columns.iter().position(|c| c.id == id))
            .unwrap_or_else(|| self.first_row())
            .min(self.columns.len().saturating_sub(1));
        let state = ctx.ui.global::<CrossbarState>();
        if let Some(w) = &ctx.shared.weather {
            state.set_weather_label(format!("Weather in {}", w.place).into());
            state.set_weather_words(w.now.description.as_str().into());
        }
        let layout = Self::layout(ctx);
        state.set_slot_first(layout.in_slot("first").into());
        state.set_slot_second(layout.in_slot("second").into());
        state.set_slot_third(layout.in_slot("third").into());
        state.set_waves(ctx.shared.shell_option(ID, "waves").into());
        let columns: Vec<CrossbarColumn> =
            self.columns.iter().map(|c| CrossbarColumn { title: c.title.as_str().into(), icon: c.icon }).collect();
        state.set_columns(ModelRc::new(VecModel::from(columns)));
        self.show_column(ctx);
        // 0: the size it already has.
        state.invoke_paint(0, 0);
    }

    /// The chosen column's items.
    fn show_column(&mut self, ctx: &Ctx) {
        let Some(column) = self.columns.get(self.column) else { return };
        let tiles: Vec<Tile> = column
            .items
            .iter()
            .filter_map(|i| match i.does {
                Does::Tile(r, c) => self.rows.get(r)?.tiles.get(c).cloned(),
                _ => None,
            })
            .collect();
        let row = Row { id: column.id.clone(), title: column.title.clone(), tiles, most_used: false };
        let model = rows_model(ctx.ui, std::slice::from_ref(&row));
        let drawn = model.row_data(0).map(|d| d.tiles).unwrap_or_default();
        let mut next = 0;
        let entries: Vec<CrossbarEntry> = column
            .items
            .iter()
            .map(|i| {
                let data = matches!(i.does, Does::Tile(..)).then(|| {
                    next += 1;
                    drawn.row_data(next - 1).unwrap_or_default()
                });
                CrossbarEntry {
                    fid: i.fid.as_str().into(),
                    name: i.name.as_str().into(),
                    note: i.note.as_str().into(),
                    label: format!("{}, {}", i.name, column.title).into(),
                    // A game without a cover yet has the controller.
                    icon: if matches!(i.does, Does::Game(_)) { icon::GAMES } else { i.icon },
                    data: data.unwrap_or_default(),
                    ..CrossbarEntry::default()
                }
            })
            .collect();
        self.entries = Rc::new(VecModel::from(entries));
        let state = ctx.ui.global::<CrossbarState>();
        state.set_active(self.item() as i32);
        state.set_column(self.column as i32);
        state.set_entries(ModelRc::from(self.entries.clone()));
        self.show_covers(ctx);
    }

    /// Reads the covers near the chosen game, once each.
    fn show_covers(&mut self, ctx: &Ctx) {
        let at = self.item();
        let Some(column) = self.columns.get(self.column) else { return };
        for (i, item) in column.items.iter().enumerate() {
            let Does::Game(g) = item.does else { continue };
            let Some(game) = self.games.get(g) else { continue };
            if i.abs_diff(at) > NEAR || (game.cover.is_none() && !ctx.shared.offline) {
                continue;
            }
            if !self.covers.contains_key(&game.id) {
                let file = game.cover.as_deref().unwrap_or_default();
                let cover = pictures::load_cover(ctx.shared, &game.name, file).and_then(|c| pictures::small(&c, COVER));
                let Some(cover) = cover else { continue };
                self.covers.insert(game.id.clone(), cover);
            }
            let (Some(mut entry), Some(cover)) = (self.entries.row_data(i), self.covers.get(&game.id)) else {
                continue;
            };
            if !entry.has_cover {
                entry.has_cover = true;
                entry.icon = -1;
                entry.cover = cover.clone();
                self.entries.set_row_data(i, entry);
            }
        }
    }

    /// Chooses item `i` of column `c` and takes the focus there. The items
    /// move first: the one to focus is then in its place.
    fn go(&mut self, ctx: &mut Ctx, c: usize, i: Option<usize>) {
        let c = c.min(self.columns.len().saturating_sub(1));
        let Some(id) = self.columns.get(c).map(|c| c.id.clone()) else { return };
        if let Some(i) = i {
            self.items.insert(id, i);
        }
        let state = ctx.ui.global::<CrossbarState>();
        if c == self.column {
            state.set_active(self.item() as i32);
            self.show_covers(ctx);
        } else {
            state.set_way(if c > self.column { 1 } else { -1 });
            state.set_turns(state.get_turns().wrapping_add(1));
            self.column = c;
            self.show_column(ctx);
        }
        ctx.focus_item(&self.here());
    }

    fn card(ctx: &Ctx) -> Option<&'static str> {
        let player = ctx.ui.global::<NowPlaying>();
        player.get_shown().then(
            || {
                if player.get_visualiser() { now_playing::VISUALISER } else { now_playing::PLAY_PAUSE }
            },
        )
    }

    fn do_it(&mut self, ctx: &mut Ctx, does: &Does) {
        match does {
            Does::Tile(r, c) => {
                if let Some(tile) = self.rows.get(*r).and_then(|row| row.tiles.get(*c)).cloned() {
                    ctx.open_tile(&tile);
                }
            }
            Does::Game(g) => {
                if let Some(game) = self.games.get(*g) {
                    ctx.send(UiMessage::Games(GamesRequest::Open { id: game.id.clone() }));
                }
            }
            Does::EditRow(id) => ctx.open_row_menu(id),
            Does::Open(screen, view) => ctx.open(screen, view),
            Does::Settings(view) if ctx.needs_code(Guarded::Settings) => {
                ctx.open("settings", &format!("code-then-settings/{view}"));
            }
            Does::Settings(view) => ctx.open("settings", view),
            Does::Screen(name) => ctx.open_tile(&Tile {
                id: ID.into(),
                name: String::new(),
                icon: TileIcon::Symbol(String::new()),
                colors: TileColors::Plain,
                action: TileAction::Screen((*name).into()),
                running: false,
            }),
            Does::AddApp => match ctx.shared.rows.first().map(|r| r.id.clone()) {
                Some(row) => ctx.open_add_app(&row),
                None => ctx.open("add-app", ""),
            },
            Does::AddRow => ctx.open_icons(icons::ADD_ROW_VIEW),
            Does::Song => {
                if let Some(card) = Self::card(ctx) {
                    now_playing::select(ctx, card);
                }
            }
        }
    }
}

impl Screen for Crossbar {
    fn enter(&mut self, ctx: &mut Ctx, view: &str) {
        now_playing::enter(ctx, view);
        self.items.clear();
        self.columns.clear();
        self.away = None;
        ctx.send(UiMessage::Games(GamesRequest::List));
        self.show(ctx);
    }

    fn leave(&mut self, ctx: &mut Ctx) {
        // The pictures go with it.
        self.covers.clear();
        self.entries = Rc::default();
        let state = ctx.ui.global::<CrossbarState>();
        state.set_entries(ModelRc::default());
        state.invoke_paint(-1, -1);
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

    fn message(&mut self, ctx: &mut Ctx, message: &DaemonMessage) {
        if !Self::is_home(ctx) {
            return;
        }
        match message {
            DaemonMessage::Games { reply: GamesReply::List { games, .. } } => {
                let games: Vec<GameTile> = games.iter().filter(|g| g.shown).cloned().collect();
                if games != self.games {
                    self.games = games;
                    self.show(ctx);
                }
            }
            DaemonMessage::NowPlaying { .. } | DaemonMessage::Running { .. } => self.show(ctx),
            _ => {}
        }
    }

    /// Home: the first app of the first row.
    fn home(&mut self, ctx: &mut Ctx) -> bool {
        self.away = None;
        self.items.clear();
        self.go(ctx, self.first_row(), Some(0));
        false
    }

    fn focus_changed(&mut self, ctx: &mut Ctx, item: &str) {
        if self.away.is_some() {
            return;
        }
        // An item under the mouse takes the focus where it is: the list
        // would run away from the pointer.
        if ctx.ui.global::<Focus>().get_pointer() {
            return;
        }
        if let Some((c, i)) = self.find(item)
            && (c, i) != (self.column, self.item())
        {
            self.go(ctx, c, Some(i));
        }
    }

    fn arrow(&mut self, ctx: &mut Ctx, from: &str, action: Action) -> Option<String> {
        // A key: the viewer is back on this page.
        self.away = None;
        let state = ctx.ui.global::<CrossbarState>();
        state.set_wake(state.get_wake().wrapping_add(1));
        let network = Self::layout(ctx).get("network").is_some_and(|p| p.on).then_some(NETWORK);
        let card = Self::card(ctx);
        let Some((c, i)) = self.find(from) else {
            return Some(match (from, action) {
                (NETWORK, Action::Down) => card.map_or_else(|| self.here(), str::to_string),
                (NETWORK, Action::Left) | (_, Action::Down | Action::Left) => self.here(),
                (NETWORK, _) => from.to_string(),
                (_, Action::Up) if now_playing::is_button(from) => network.unwrap_or(from).to_string(),
                _ if now_playing::is_button(from) => from.to_string(),
                _ => return None,
            });
        };
        let last = self.columns[c].items.len().saturating_sub(1);
        match action {
            Action::Left if c > 0 => self.go(ctx, c - 1, None),
            Action::Right if c + 1 < self.columns.len() => self.go(ctx, c + 1, None),
            Action::Down if i < last => self.go(ctx, c, Some(i + 1)),
            Action::Up if i > 0 => self.go(ctx, c, Some(i - 1)),
            Action::Up => return Some(card.or(network).unwrap_or(from).to_string()),
            _ => {}
        }
        Some(from.to_string())
    }

    fn return_focus(&mut self, _ctx: &mut Ctx) -> Option<String> {
        self.away.take()
    }

    fn menu(&mut self, ctx: &mut Ctx, focused: &str) {
        let Some((c, i)) = self.find(focused) else { return };
        match self.columns[c].items[i].does.clone() {
            Does::Tile(r, t)
                if self.rows.get(r).and_then(|row| row.tiles.get(t)).is_some_and(|t| t.action == TileAction::App) =>
            {
                super::tile_menu(ctx, &self.rows, (r, t));
            }
            Does::EditRow(id) => ctx.open_row_menu(&id),
            Does::Game(_) => ctx.open("games", ""),
            _ => return,
        }
        self.away = Some(focused.to_string());
    }

    fn select(&mut self, ctx: &mut Ctx, item: &str) {
        self.away = None;
        if let Some((c, i)) = self.find(item) {
            let does = self.columns[c].items[i].does.clone();
            self.items.insert(self.columns[c].id.clone(), i);
            ctx.ui.global::<CrossbarState>().set_active(self.item() as i32);
            self.do_it(ctx, &does);
        } else if item == NETWORK {
            ctx.open("network", "");
        } else if !now_playing::select(ctx, item) || item != now_playing::VISUALISER {
            return;
        }
        self.away = Some(item.to_string());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_top_is_the_owners() {
        let layout = Layout::resolve(&SLOTS, None);
        assert_eq!(["first", "second", "third"].map(|s| layout.in_slot(s)), ["weather", "date", "clock"]);
    }

    #[test]
    fn what_is_added_to_a_row_has_ids_of_its_own() {
        let mut row = Column { id: "row-listen".into(), title: "Listen".into(), icon: icon::MUSIC, items: Vec::new() };
        let mut music = Column { id: "music".into(), ..row.clone() };
        row.push("Radio", "", icon::RADIO, Does::AddRow);
        music.push("Radio", "", icon::RADIO, Does::AddRow);
        assert_eq!(row.items[0].fid, "crossbar-more-5-0");
        assert_eq!(music.items[0].fid, "crossbar-music-0");
    }
}
