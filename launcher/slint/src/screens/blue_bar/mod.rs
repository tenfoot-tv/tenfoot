//! Blue Bar: the classic media-centre home of 2016, 1:1 from its layout
//! numbers with every picture drawn again (the owner, 15 December 2026).
//! Owns ui/screens/blue-bar/ and this folder.
//!
//! The bar's words are the rows' names and SYSTEM; the shelf over it shows
//! the chosen row's apps; the buttons under SYSTEM edit the home screen.
//!
//! Keys, as in the original: Left and Right turn the bar (it goes round);
//! Up goes to Search, then the shelf, then the floor; Down goes to the
//! buttons (SYSTEM has some), then the floor, and from the floor to the shelf; Left and Right
//! go round in every list. OK on a word goes to its shelf (SYSTEM opens
//! Settings). Home goes to the first word.
//!
//! Focus ids: [`menu_id`] for a word, "tile-<row>-<col>" for a card (rows as
//! shown: the Recently used row when it is on, then the person's rows),
//! [`sub_id`] for a button under the bar, [`SEARCH`], [`STAR`], [`POWER`]
//! and [`NETWORK`] (when the network status is placed in a slot).

use launcher_core::admin::Guarded;
use launcher_core::icons::picture;
use launcher_core::icons::tint::{self, Tones};
use launcher_core::protocol::{Action, MediaRequest, UiMessage};
use slint::{Color, ComponentHandle, Image, Model, ModelRc, VecModel};

use super::living_room::{ADD_APP_TILE, add_app_tile, is_add_app_tile, shown_rows};
use super::{Ctx, Screen, Shared, icons, now_playing};
use crate::core::widgets::{Layout, ShellSlots, Size, Slot};
use crate::data::{Row, Tile, TileAction, TileColors, TileIcon, rows_model_in, slint_image, tones_of};
use crate::{BlueBarButton, BlueBarCard, BlueBarState, BlueBarWord, Focus, NowPlaying, Tokens};

pub const ID: &str = "blue-bar";
pub const SEARCH: &str = "blue-bar-search";
pub const STAR: &str = "blue-bar-star";
pub const POWER: &str = "blue-bar-power";
/// The player beside Search, while something plays: left to right.
pub const REWIND: &str = "now-playing-rewind";
pub const STOP: &str = "now-playing-stop";
pub const FORWARD: &str = "now-playing-forward";
/// Brings the app that plays to the front (the original's Fullscreen).
pub const PLAYER: &str = "now-playing-open";
/// What plays, at the left over the bar: opens the visualizer.
pub const SONG: &str = now_playing::VISUALISER;
/// A row with this name has the parts of the Music screen under it.
const MUSIC_ROW: &str = "music";
/// How far Rewind and Forward jump.
const JUMP_MS: f32 = 10_000.0;
pub const NETWORK: &str = "blue-bar-network";
const MENU: &str = "blue-bar-menu-";
const SUB: &str = "blue-bar-sub-";
/// Back from anywhere goes to the chosen word.
const BACK_KEY: &str = "blue-bar";
/// The words drawn: four on each side of the middle (wide screens show more
/// than the original's five).
const DRAWN: i32 = 9;
/// No word is lit (the focus is not on the bar).
const UNLIT: i32 = -1_000_000;

/// The theme's accent now.
fn accent(ctx: &Ctx) -> Color {
    ctx.ui.global::<Tokens>().get_skin_color_accent()
}

/// The tones for the icons, when the person chose icons in the theme's
/// colour (Themes, "Icon colors").
pub(crate) fn icon_tones(shared: &Shared, accent: Color) -> Option<Tones> {
    shared.icon_tones(ID, accent)
}

/// The backdrop in the accent's colour; `None`: the blue one as it is. Half
/// its size (it is all soft shapes), and the last few are kept: the Themes
/// screen draws one for each look.
pub(crate) fn backdrop(accent: Color) -> Option<Image> {
    const KEPT: usize = 3;
    thread_local! {
        static TURNED: std::cell::RefCell<Vec<(Tones, Image)>> = const { std::cell::RefCell::new(Vec::new()) };
    }
    let tones = tones_of(accent);
    if tones.is_blue() {
        return None;
    }
    TURNED.with(|kept| {
        let mut kept = kept.borrow_mut();
        if let Some((_, image)) = kept.iter().find(|(t, _)| *t == tones) {
            return Some(image.clone());
        }
        let blue = picture::decode(include_bytes!("../../../ui/screens/blue-bar/backdrop.jpg")).ok()?;
        let image = slint_image(&tint::turned(&picture::halved(&blue), &tones));
        kept.truncate(KEPT - 1);
        kept.insert(0, (tones, image.clone()));
        Some(image)
    })
}

/// The clock and the date at the top right; the weather can take the
/// name's place at the top left, as in the original.
pub static SLOTS: ShellSlots = ShellSlots {
    slots: &[
        Slot { id: "clock", name: "Top right, big", size: Size::Large },
        Slot { id: "line", name: "Top right, under the clock", size: Size::Small },
        Slot { id: "name", name: "Top left, in place of the name", size: Size::Large },
    ],
    defaults: &[("clock", "clock"), ("date", "line")],
};

pub fn make() -> Box<dyn Screen> {
    Box::new(BlueBar::default())
}

/// The focus id of word `i`.
pub fn menu_id(i: usize) -> String {
    format!("{MENU}{i}")
}

/// The focus id of button `i` under the bar.
pub fn sub_id(i: usize) -> String {
    format!("{SUB}{i}")
}

fn tile_id((r, c): (usize, usize)) -> String {
    format!("tile-{r}-{c}")
}

/// What a focus id names on Blue Bar.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Target {
    Word(usize),
    Card(usize, usize),
    Sub(usize),
    Search,
    /// A button of the player.
    Player,
    Star,
    Power,
    Network,
    #[default]
    Other,
}

fn target(item: &str) -> Target {
    let number = |prefix: &str| item.strip_prefix(prefix).and_then(|n| n.parse().ok());
    match item {
        SEARCH => Target::Search,
        STAR => Target::Star,
        POWER => Target::Power,
        NETWORK => Target::Network,
        REWIND | STOP | FORWARD | PLAYER => Target::Player,
        _ if now_playing::is_button(item) => Target::Player,
        _ => {
            if let Some(i) = number(MENU) {
                return Target::Word(i);
            }
            if let Some(i) = number(SUB) {
                return Target::Sub(i);
            }
            item.strip_prefix("tile-")
                .and_then(|rest| rest.split_once('-'))
                .and_then(|(r, c)| Some(Target::Card(r.parse().ok()?, c.parse().ok()?)))
                .unwrap_or(Target::Other)
        }
    }
}

/// What a button under the bar does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Job {
    AddApp,
    AddRow,
    Tiles,
    Themes,
    Network,
    Widgets,
    /// The Music screen, at one of its views.
    Music(&'static str),
}

/// The rows on the bar: as the other home screens show them, and the person's
/// empty rows too, each with one card that adds an app to it (a new row is
/// there at once, with a way to fill it).
pub(crate) fn bar_rows(rows: &[Row]) -> Vec<Row> {
    let shown = shown_rows(rows);
    let empty = |r: &Row| r.tiles.is_empty() && r.id != crate::data::RECENT_ROW;
    if rows.len() < 2 || !rows.iter().any(empty) {
        return shown;
    }
    rows.iter()
        .filter_map(|row| match shown.iter().find(|s| s.id == row.id) {
            Some(shown) => Some(shown.clone()),
            None if empty(row) => {
                Some(Row { tiles: vec![add_app_tile(&format!("{ADD_APP_TILE}-{}", row.id))], ..row.clone() })
            }
            None => None,
        })
        .collect()
}

/// The buttons under SYSTEM; a row's word has none but Music's, its editing is
/// on its menu (the Menu button). Buttons is in Settings: a seventh button would run
/// off the sides of the bar.
const SYSTEM_JOBS: &[(&str, Job)] = &[
    ("Add an app", Job::AddApp),
    ("Add a row", Job::AddRow),
    ("Tiles", Job::Tiles),
    ("Themes", Job::Themes),
    ("Widgets", Job::Widgets),
    ("Network", Job::Network),
];

/// The buttons under a row called Music, as the original had its music parts.
const MUSIC_JOBS: &[(&str, Job)] = &[
    ("Now playing", Job::Music("")),
    ("Radio", Job::Music("radio")),
    ("Favorites", Job::Music("favorites")),
    ("My music", Job::Music("library")),
];

/// The place on the endless bar of word `i` of `n` nearest to `turn`.
fn nearest(turn: i32, i: usize, n: usize) -> i32 {
    let n = n.max(1) as i32;
    let ahead = (i as i32 - turn).rem_euclid(n);
    if ahead * 2 > n { turn + ahead - n } else { turn + ahead }
}

/// Opens Settings at `view`, behind the settings code when it asks.
fn settings(ctx: &mut Ctx, view: &str) {
    if ctx.needs_code(Guarded::Settings) {
        ctx.open("settings", &format!("code-then-settings/{view}"));
    } else {
        ctx.open("settings", view);
    }
}

/// One step round a list of `n`.
fn step(i: usize, n: usize, action: Action) -> usize {
    let n = n.max(1);
    if action == Action::Left { (i + n - 1) % n } else { (i + 1) % n }
}

#[derive(Default)]
struct BlueBar {
    rows: Vec<Row>,
    /// The chosen word; `rows.len()` is SYSTEM.
    word: usize,
    /// The place in the middle of the endless bar.
    turn: i32,
    at: Target,
    /// The card each row's focus was last on.
    last_col: Vec<usize>,
    /// The item to come back to from another screen or an app.
    away: Option<String>,
    back_taken: bool,
}

impl BlueBar {
    fn is_home(ctx: &Ctx) -> bool {
        ctx.shared.home == ID
    }

    fn layout(ctx: &Ctx) -> Layout {
        Layout::resolve(&SLOTS, ctx.shared.home_widgets.get(ID).map(Vec::as_slice))
    }

    fn words(&self) -> usize {
        self.rows.len() + 1
    }

    fn jobs(&self) -> &'static [(&'static str, Job)] {
        match self.rows.get(self.word) {
            None => SYSTEM_JOBS,
            // Android TV has no player of Tenfoot's own.
            Some(row) if row.title.trim().eq_ignore_ascii_case(MUSIC_ROW) && !cfg!(target_os = "android") => MUSIC_JOBS,
            Some(_) => &[],
        }
    }

    /// The open tile of the app that plays, by its name.
    fn player(&self, ctx: &Ctx) -> Option<&Tile> {
        let source = ctx.ui.global::<NowPlaying>().get_source();
        self.rows
            .iter()
            .flat_map(|r| &r.tiles)
            .find(|t| t.running && !source.is_empty() && t.name.eq_ignore_ascii_case(source.as_str()))
    }

    /// Search and the player's buttons that can be chosen now, left to right.
    fn tools(&self, ctx: &Ctx) -> Vec<&'static str> {
        let p = ctx.ui.global::<NowPlaying>();
        let shown = p.get_shown();
        let picture = shown && p.get_visualiser();
        [
            (SONG, picture),
            (SEARCH, true),
            (now_playing::PREVIOUS, shown && p.get_can_previous()),
            (REWIND, shown && p.get_can_seek()),
            (now_playing::PLAY_PAUSE, shown && p.get_can_play_pause()),
            (STOP, shown && p.get_can_stop()),
            (FORWARD, shown && p.get_can_seek()),
            (now_playing::NEXT, shown && p.get_can_next()),
            (PLAYER, picture || (shown && self.player(ctx).is_some())),
        ]
        .into_iter()
        .filter_map(|(id, can)| can.then_some(id))
        .collect()
    }

    fn control(&self, ctx: &mut Ctx, item: &str) {
        match item {
            REWIND | FORWARD => {
                let p = ctx.ui.global::<NowPlaying>();
                let length = p.get_duration_ms() as f32;
                let by = if item == REWIND { -JUMP_MS } else { JUMP_MS };
                let to = (p.get_progress() * length + by).clamp(0.0, length);
                // Shown at once, so quick presses add up; the player's own word follows.
                p.set_position_ms(to as i32);
                p.set_since_ms(0);
                ctx.send(UiMessage::Media(MediaRequest::Seek { ms: to as u64 }));
            }
            STOP => {
                // The buttons go away with the song: back to the word, as in the original.
                ctx.focus_item(&menu_id(self.word));
                ctx.send(UiMessage::Media(MediaRequest::Stop));
            }
            _ => {
                now_playing::select(ctx, item);
            }
        }
    }

    /// While a menu is on top: its row moved, or Add a row made one. Back then
    /// lands on that row's word, wherever it is now.
    fn follow_row(&mut self, was: &[Row]) {
        let to = match self.away.as_deref().map(target) {
            Some(Target::Word(i)) => was.get(i).and_then(|old| self.rows.iter().position(|r| r.id == old.id)),
            Some(Target::Sub(i)) if matches!(SYSTEM_JOBS.get(i), Some((_, Job::AddRow))) => self
                .rows
                .iter()
                .position(|r| r.tiles.iter().all(is_add_app_tile) && was.iter().all(|old| old.id != r.id)),
            _ => None,
        };
        if let Some(to) = to {
            self.word = to;
            self.away = Some(menu_id(to));
        }
    }

    /// The chosen word's row when it is one of the person's own (not the
    /// automatic Recently used row, nor the stand-in for no rows at all).
    fn own_row(&self, ctx: &Ctx, i: usize) -> Option<String> {
        let id = &self.rows.get(i)?.id;
        ctx.shared.rows.iter().any(|r| r.id == *id).then(|| id.clone())
    }

    /// "Add an app", into the chosen word's row; from SYSTEM into the first.
    fn add_app(&self, ctx: &mut Ctx) {
        let first = || (0..self.rows.len()).find_map(|i| self.own_row(ctx, i));
        match self.own_row(ctx, self.word).or_else(first) {
            Some(row) => ctx.open_add_app(&row),
            None => ctx.open_tile(&add_app_tile(ADD_APP_TILE)),
        }
    }

    /// The card to land on in the chosen row, if it has a shelf.
    fn card(&self) -> Option<String> {
        let len = self.rows.get(self.word)?.tiles.len();
        let c = self.last_col.get(self.word).copied().unwrap_or(0).min(len.checked_sub(1)?);
        Some(tile_id((self.word, c)))
    }

    fn show(&mut self, ctx: &mut Ctx) {
        let was = std::mem::replace(&mut self.rows, bar_rows(&ctx.shared.home_rows()));
        self.follow_row(&was);
        self.last_col.resize(self.rows.len(), 0);
        self.word = self.word.min(self.rows.len());
        self.turn = nearest(self.turn, self.word, self.words());
        let state = ctx.ui.global::<BlueBarState>();
        if let Some(w) = &ctx.shared.weather {
            state.set_weather_place(w.place.as_str().into());
            state.set_weather_words(w.now.description.as_str().into());
        }
        state.set_long_date(chrono::Local::now().format("%A, %B %-d, %Y").to_string().into());
        let backdrop = backdrop(accent(ctx));
        state.set_own_backdrop(backdrop.is_some());
        state.set_backdrop(backdrop.unwrap_or_default());
        let layout = Self::layout(ctx);
        state.set_slot_clock(layout.in_slot("clock").into());
        state.set_slot_line(layout.in_slot("line").into());
        state.set_slot_name(layout.in_slot("name").into());
        crate::data::catch_up_position(ctx.ui);
        state.set_can_show_player(self.player(ctx).is_some());
        self.show_word(ctx);
    }

    /// The shelf and the buttons of the chosen word, and the bar.
    fn show_word(&self, ctx: &Ctx) {
        let state = ctx.ui.global::<BlueBarState>();
        let cards: Vec<BlueBarCard> = self.rows.get(self.word).map_or_else(Vec::new, |row| {
            let model = rows_model_in(ctx.ui, std::slice::from_ref(row), icon_tones(ctx.shared, accent(ctx)));
            let data = model.row_data(0).map(|d| d.tiles).unwrap_or_default();
            let card = |(c, t): (usize, &Tile)| BlueBarCard {
                fid: tile_id((self.word, c)).into(),
                data: data.row_data(c).unwrap_or_default(),
                label: if t.running { format!("{}, still open", t.name) } else { t.name.clone() }.into(),
            };
            row.tiles.iter().enumerate().map(card).collect()
        });
        state.set_cards(ModelRc::new(VecModel::from(cards)));
        state.set_shelf_title(self.rows.get(self.word).map(|r| r.title.as_str()).unwrap_or_default().into());
        let button =
            |(i, (title, _)): (usize, &(&str, Job))| BlueBarButton { fid: sub_id(i).into(), title: (*title).into() };
        let buttons: Vec<BlueBarButton> = self.jobs().iter().enumerate().map(button).collect();
        state.set_buttons(ModelRc::new(VecModel::from(buttons)));
        state.set_row(self.word as i32);
        self.show_bar(ctx);
    }

    /// The words on the bar. Each place keeps its item in the list, so a
    /// word slides when the bar turns and only one out of sight is replaced.
    fn show_bar(&self, ctx: &Ctx) {
        let state = ctx.ui.global::<BlueBarState>();
        let n = self.words();
        let first = self.turn - DRAWN / 2;
        let words: Vec<BlueBarWord> = (0..DRAWN)
            .map(|k| {
                let at = first + (k - first).rem_euclid(DRAWN);
                let i = at.rem_euclid(n as i32) as usize;
                let name = self.rows.get(i).map_or("System", |r| r.title.as_str());
                // Two places each side of the middle are on every screen.
                let main = nearest(self.turn, i, n) == at && (at - self.turn).abs() <= 2;
                BlueBarWord {
                    fid: if main { menu_id(i).into() } else { Default::default() },
                    title: name.to_uppercase().into(),
                    label: name.into(),
                    at,
                }
            })
            .collect();
        state.set_words(ModelRc::new(VecModel::from(words)));
        state.set_turn(self.turn);
        self.point_at(ctx);
    }

    fn point_at(&self, ctx: &Ctx) {
        let state = ctx.ui.global::<BlueBarState>();
        state.set_lit(if matches!(self.at, Target::Word(_)) {
            nearest(self.turn, self.word, self.words())
        } else {
            UNLIT
        });
        state.set_card(match self.at {
            Target::Card(r, c) if r == self.word => c as i32,
            _ => -1,
        });
    }

    /// Chooses word `i`; `centre` turns the bar to it.
    fn choose(&mut self, ctx: &Ctx, i: usize, centre: bool) {
        let i = i.min(self.rows.len());
        if centre {
            self.turn = nearest(self.turn, i, self.words());
        }
        if i != self.word {
            self.word = i;
            self.show_word(ctx);
        } else {
            self.show_bar(ctx);
        }
    }

    fn release_back(&mut self, ctx: &mut Ctx) {
        if self.back_taken {
            self.back_taken = false;
            ctx.pop_back(BACK_KEY);
        }
    }

    /// Remembers where to come back to and rests on the first word, for the
    /// next Home.
    fn leave_for(&mut self, ctx: &mut Ctx, item: &str) {
        self.release_back(ctx);
        self.away = Some(item.to_string());
    }

    fn do_job(&mut self, ctx: &mut Ctx, job: Job) {
        let screen = |ctx: &mut Ctx, name: &str| {
            ctx.open_tile(&Tile {
                id: ID.into(),
                name: String::new(),
                icon: TileIcon::Symbol(String::new()),
                colors: TileColors::Plain,
                action: TileAction::Screen(name.into()),
                running: false,
            });
        };
        match job {
            Job::AddApp => self.add_app(ctx),
            Job::AddRow => ctx.open_icons(icons::ADD_ROW_VIEW),
            Job::Tiles => ctx.open_icons(""),
            Job::Themes => screen(ctx, "themes"),
            Job::Network => ctx.open("network", ""),
            Job::Widgets => settings(ctx, "widgets"),
            Job::Music(view) => ctx.open("music", view),
        }
    }
}

impl Screen for BlueBar {
    fn enter(&mut self, ctx: &mut Ctx, view: &str) {
        now_playing::enter(ctx, view);
        self.word = 0;
        self.turn = 0;
        self.at = Target::Word(0);
        self.away = None;
        self.last_col.clear();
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
        // The cards carry colours that depend on the skin.
        if Self::is_home(ctx) {
            self.show(ctx);
        }
    }

    fn home(&mut self, ctx: &mut Ctx) -> bool {
        self.release_back(ctx);
        self.away = None;
        self.last_col.fill(0);
        self.at = Target::Word(0);
        self.word = 0;
        self.turn = 0;
        self.show_word(ctx);
        false
    }

    fn focus_changed(&mut self, ctx: &mut Ctx, item: &str) {
        // Moved by the core while something else is on top.
        if self.away.is_some() {
            return;
        }
        self.at = target(item);
        match self.at {
            Target::Word(i) => {
                // A mouse lights the word it is on; the bar stays put, or
                // it would run away under the pointer.
                let centre = !ctx.ui.global::<Focus>().get_pointer();
                self.choose(ctx, i, centre);
                self.release_back(ctx);
            }
            Target::Card(r, c) => {
                if let Some(col) = self.last_col.get_mut(r) {
                    *col = c;
                }
                if r != self.word {
                    self.choose(ctx, r, true);
                }
            }
            _ => {}
        }
        if !matches!(self.at, Target::Word(_)) && !self.back_taken {
            self.back_taken = true;
            ctx.push_back(BACK_KEY);
        }
        self.point_at(ctx);
    }

    fn back(&mut self, ctx: &mut Ctx, key: &str) {
        if key == BACK_KEY {
            self.release_back(ctx);
            ctx.focus_item(&menu_id(self.word));
        }
    }

    fn arrow(&mut self, ctx: &mut Ctx, from: &str, action: Action) -> Option<String> {
        self.away = None;
        let network = Self::layout(ctx).get("network").is_some_and(|p| p.on);
        let shelf = self.card();
        let word = menu_id(self.word);
        let floor = STAR.to_string();
        let buttons = (!self.jobs().is_empty()).then(|| sub_id(0));
        let sideways = matches!(action, Action::Left | Action::Right);
        Some(match (target(from), action) {
            (Target::Word(i), _) if sideways => {
                // The word may be out of sight: the bar turns first.
                let to = step(i, self.words(), action);
                self.turn = nearest(self.turn, i, self.words()) + if action == Action::Left { -1 } else { 1 };
                self.word = to;
                self.show_word(ctx);
                ctx.focus_item(&menu_id(to));
                return Some(from.to_string());
            }
            (Target::Word(_), Action::Up) => SEARCH.to_string(),
            (Target::Word(_), Action::Down) => buttons.unwrap_or(floor),
            (Target::Search | Target::Player, Action::Up) => shelf.unwrap_or(floor),
            (Target::Search | Target::Player, Action::Down) => word,
            (Target::Search | Target::Player, _) if sideways => {
                let tools = self.tools(ctx);
                let i = tools.iter().position(|t| *t == from).unwrap_or(0);
                tools[step(i, tools.len(), action)].to_string()
            }
            (Target::Card(r, c), _) if sideways => {
                tile_id((r, step(c, self.rows.get(r).map_or(1, |row| row.tiles.len()), action)))
            }
            (Target::Card(..), Action::Up) if network => NETWORK.to_string(),
            (Target::Card(..), Action::Up) => floor,
            (Target::Card(..), Action::Down) => SEARCH.to_string(),
            (Target::Network, Action::Up) => floor,
            (Target::Network, Action::Down) => shelf.unwrap_or(word),
            (Target::Network, _) => NETWORK.to_string(),
            (Target::Sub(i), _) if sideways => sub_id(step(i, self.jobs().len(), action)),
            (Target::Sub(_), Action::Up) => word,
            (Target::Sub(_), Action::Down) => floor,
            (Target::Star, _) if sideways => POWER.to_string(),
            (Target::Power, _) if sideways => STAR.to_string(),
            (Target::Star | Target::Power, Action::Up) => buttons.unwrap_or(word),
            (Target::Star | Target::Power, Action::Down) if network && shelf.is_none() => NETWORK.to_string(),
            (Target::Star | Target::Power, Action::Down) => shelf.unwrap_or(word),
            _ => return None,
        })
    }

    fn return_focus(&mut self, _ctx: &mut Ctx) -> Option<String> {
        self.away.take()
    }

    fn menu(&mut self, ctx: &mut Ctx, focused: &str) {
        if let Target::Word(i) = target(focused)
            && let Some(row) = self.own_row(ctx, i)
        {
            ctx.open_row_menu(&row);
            self.leave_for(ctx, focused);
            return;
        }
        if let Target::Card(r, c) = target(focused)
            && self.rows.get(r).and_then(|row| row.tiles.get(c)).is_some_and(|t| t.action == TileAction::App)
        {
            super::tile_menu(ctx, &self.rows, (r, c));
            self.leave_for(ctx, focused);
        }
    }

    fn select(&mut self, ctx: &mut Ctx, item: &str) {
        self.away = None;
        match target(item) {
            Target::Word(i) if i < self.rows.len() => {
                self.choose(ctx, i, true);
                if let Some(card) = self.card() {
                    ctx.focus_item(&card);
                }
                return;
            }
            Target::Word(_) => ctx.open("settings", ""),
            Target::Card(r, c) => {
                let Some(tile) = self.rows.get(r).and_then(|row| row.tiles.get(c)).cloned() else { return };
                if is_add_app_tile(&tile) {
                    self.add_app(ctx);
                } else {
                    ctx.open_tile(&tile);
                }
            }
            Target::Sub(i) => {
                let Some((_, job)) = self.jobs().get(i) else { return };
                self.do_job(ctx, *job);
            }
            Target::Search => self.do_job(ctx, Job::AddApp),
            Target::Star => self.do_job(ctx, Job::Tiles),
            Target::Power => {
                // Power uses the same settings code gate.
                settings(ctx, "exit");
            }
            Target::Player if item == PLAYER => {
                // The app that plays, when it is open; else the music as a picture.
                match self.player(ctx).cloned() {
                    Some(tile) => ctx.open_tile(&tile),
                    None => ctx.open("visualiser", ""),
                }
            }
            Target::Player if item == SONG => ctx.open("visualiser", ""),
            Target::Player => return self.control(ctx, item),
            Target::Network => ctx.open("network", ""),
            Target::Other => return,
        }
        self.leave_for(ctx, item);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn focus_ids_name_every_part() {
        assert_eq!(target("tile-2-5"), Target::Card(2, 5));
        assert_eq!(target(&menu_id(3)), Target::Word(3));
        assert_eq!(target(&sub_id(1)), Target::Sub(1));
        assert_eq!(target(SEARCH), Target::Search);
        assert_eq!(target(STAR), Target::Star);
        assert_eq!(target(POWER), Target::Power);
        assert_eq!(target(NETWORK), Target::Network);
        assert_eq!(target(STOP), Target::Player);
        assert_eq!(target(now_playing::NEXT), Target::Player);
        assert_eq!(target("blue-bar-menu-x"), Target::Other);
    }

    #[test]
    fn the_bar_goes_round_the_short_way() {
        assert_eq!(nearest(0, 0, 4), 0);
        assert_eq!(nearest(0, 3, 4), -1, "the last word is one to the left of the first");
        assert_eq!(nearest(7, 0, 4), 8);
        assert_eq!(nearest(-5, 1, 3), -5);
        assert_eq!(nearest(2, 0, 1), 2, "one word is always in the middle");
    }

    #[test]
    fn lists_go_round() {
        assert_eq!(step(0, 3, Action::Left), 2);
        assert_eq!(step(2, 3, Action::Right), 0);
        assert_eq!(step(0, 1, Action::Right), 0);
    }
}
