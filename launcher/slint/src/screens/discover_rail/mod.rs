//! Discover Rail: the owner's Discover Rail design (Stitch's latest,
//! `round-3-13dec/discover-rail`, 13 December 2026). Owns
//! ui/screens/discover-rail/ and this folder.
//!
//! The rail on the left lists the rows; the page shows the chosen row as big
//! cards and the next row under it as small ones. A card is an app (the
//! design's titles, episodes and progress are made up): its name, "Still
//! open" or what plays in it, and the progress line on the card of the app
//! that plays when the player tells its position.
//!
//! Keys: Left and Right go along a row (Left from the first card goes to
//! the rail); Down from the big row goes to the small one, Down from the
//! small one brings the next row up (the small row becomes the big one);
//! Up goes back the same way. On the rail Up and Down choose a row (the page
//! shows it as you go), Right or OK goes to its cards, Settings sits at the
//! bottom. Back from a card goes to the rail, as the design's key hints say.
//!
//! Focus ids: "tile-<row>-<col>" (rows as shown: the Recently used row when
//! it is on, then the person's rows, without the Settings tile; the first of
//! the person's rows ends in "Add an app"), [`rail_id`] for a rail entry,
//! [`SETTINGS`] and [`NETWORK`] (when the network status is placed in a
//! slot). Views: "" and, offline only, the sample song (`now_playing::VIEWS`).
//!
//! Home goes to the first card of the first row, as on every shell: the page
//! goes back to the first row whenever it is left for another screen or an
//! app, and Back after it comes back to the card it was on (`return_focus`).

use launcher_core::protocol::Action;
use slint::{ComponentHandle, Model, ModelRc, VecModel};

use super::living_room::shown_rows;
use super::{Ctx, Screen, now_playing};
use crate::core::walk;
use crate::core::widgets::{Layout, ShellSlots, Size, Slot};
use crate::data::{Row, Tile, TileAction, home_rows_model};
use crate::{DiscoverCard, DiscoverEntry, DiscoverRailState};

pub const ID: &str = "discover-rail";
pub const SETTINGS: &str = "discover-rail-settings";
pub const NETWORK: &str = "discover-rail-network";
const RAIL: &str = "discover-rail-row-";
/// Back from a card goes to the rail.
const BACK_KEY: &str = "discover-rail";

/// The date over the clock at the top left, the weather at the top right
/// (the owner's design); the network status is off.
pub static SLOTS: ShellSlots = ShellSlots {
    slots: &[
        Slot { id: "line", name: "Top left, over the clock", size: Size::Small },
        Slot { id: "clock", name: "Top left, big", size: Size::Large },
        Slot { id: "corner", name: "Top right", size: Size::Small },
    ],
    defaults: &[("date", "line"), ("clock", "clock"), ("weather", "corner")],
};

pub fn make() -> Box<dyn Screen> {
    Box::new(DiscoverRail::default())
}

/// The rail entry of row `r`.
pub fn rail_id(r: usize) -> String {
    format!("{RAIL}{r}")
}

fn tile_id((r, c): (usize, usize)) -> String {
    format!("tile-{r}-{c}")
}

/// What a focus id names on Discover Rail.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Target {
    Card(usize, usize),
    Rail(usize),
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
            if let Some(r) = item.strip_prefix(RAIL).and_then(|r| r.parse().ok()) {
                return Target::Rail(r);
            }
            item.strip_prefix("tile-")
                .and_then(|rest| rest.split_once('-'))
                .and_then(|(r, c)| Some(Target::Card(r.parse().ok()?, c.parse().ok()?)))
                .unwrap_or(Target::Other)
        }
    }
}

/// The rail's symbol for a row, from its name (DiscoverRailTokens.icons):
/// 0 apps (any other name), 1 a compass, 2 a clock, 3 a TV, 4 film,
/// 5 a note, 6 a game controller.
pub(crate) fn rail_icon(title: &str) -> i32 {
    let words: Vec<String> = title.to_lowercase().split(|c: char| !c.is_alphanumeric()).map(str::to_string).collect();
    let has = |list: &[&str]| words.iter().any(|w| list.contains(&w.as_str()));
    if has(&["recent", "recently", "continue", "last"]) {
        2
    } else if has(&["movie", "movies", "film", "films", "cinema"]) {
        4
    } else if has(&["music", "listen", "radio", "podcast", "podcasts", "songs", "audio"]) {
        5
    } else if has(&["game", "games", "gaming", "play", "arcade"]) {
        6
    } else if has(&["tv", "television", "watch", "shows", "series", "live", "channels", "streaming"]) {
        3
    } else if has(&["discover", "home", "featured", "favourites", "favorites", "start", "explore"]) {
        1
    } else {
        0
    }
}

/// "1 app", "5 apps"; nothing for none.
fn count(n: usize) -> String {
    match n {
        // No apps: no count ("Make it yours" holds settings, not apps).
        0 => String::new(),
        1 => "1 app".to_string(),
        _ => format!("{n} apps"),
    }
}

/// The app that plays: the first whose name is where it plays ("Spotify").
fn playing_app(rows: &[Row], source: &str) -> Option<(usize, usize)> {
    if source.is_empty() {
        return None;
    }
    rows.iter()
        .enumerate()
        .find_map(|(r, row)| row.tiles.iter().position(|t| t.name.eq_ignore_ascii_case(source)).map(|c| (r, c)))
}

/// What a card says about its app: (the small line, what plays, the words
/// a screen reader says).
fn card_words(t: &Tile, plays: Option<(bool, &str, &str)>) -> (String, String, String) {
    match plays {
        Some((playing, title, artist)) => {
            let now = if playing { "Now playing" } else { "Paused" };
            let what = match (title.is_empty(), artist.is_empty()) {
                (true, _) => String::new(),
                (false, true) => title.to_string(),
                (false, false) => format!("{title} · {artist}"),
            };
            let spoken = if what.is_empty() {
                format!("{}, {}", t.name, now.to_lowercase())
            } else {
                format!("{}, {}: {}", t.name, now.to_lowercase(), what.replace(" · ", " by "))
            };
            (now.to_string(), what, spoken)
        }
        None if t.running => ("Still open".to_string(), String::new(), format!("{}, still open", t.name)),
        None => (String::new(), String::new(), t.name.clone()),
    }
}

#[derive(Default)]
struct DiscoverRail {
    /// The rows as shown.
    rows: Vec<Row>,
    /// The row shown big; the next one shows small under it.
    top: usize,
    /// Where the focus is: a card, or a rail entry (`None` elsewhere).
    at: Target,
    /// The card each row's focus was last on, by row.
    last_col: Vec<Option<usize>>,
    /// The card the focus was last on.
    last_card: Option<(usize, usize)>,
    /// Another screen or an app is on top and the page went back to the
    /// first row: the card to come back to. While it is set, the focus the
    /// core moves meanwhile is not the viewer's and is not remembered.
    away: Option<(usize, usize)>,
    /// The playing app's place, when it has a card.
    player: Option<(usize, usize)>,
    /// Back is taken while the focus is on a card.
    back_taken: bool,
}

impl DiscoverRail {
    fn layout(ctx: &Ctx) -> Layout {
        Layout::resolve(&SLOTS, ctx.shared.home_widgets.get(ID).map(Vec::as_slice))
    }

    fn is_home(ctx: &Ctx) -> bool {
        ctx.shared.home == ID
    }

    /// The column to land on in row `r`: where its focus last was, or
    /// `col`, within the row.
    fn col_in(&self, r: usize, col: usize) -> usize {
        let len = self.rows.get(r).map_or(1, |row| row.tiles.len().max(1));
        self.last_col.get(r).copied().flatten().unwrap_or(col).min(len - 1)
    }

    fn show(&mut self, ctx: &mut Ctx) {
        self.rows = shown_rows(&ctx.shared.home_rows());
        self.last_col.resize(self.rows.len(), None);
        self.top = self.top.min(self.rows.len().saturating_sub(1));
        let playing = ctx.ui.global::<crate::NowPlaying>();
        self.player = if playing.get_shown() { playing_app(&self.rows, &playing.get_source()) } else { None };
        let state = ctx.ui.global::<DiscoverRailState>();
        let rail: Vec<DiscoverEntry> = self
            .rows
            .iter()
            .enumerate()
            .map(|(r, row)| DiscoverEntry {
                fid: rail_id(r).into(),
                title: row.title.as_str().into(),
                icon: rail_icon(&row.title),
            })
            .collect();
        state.set_rail(ModelRc::new(VecModel::from(rail)));
        if let Some(w) = &ctx.shared.weather {
            state.set_weather_label(format!("Weather in {}", w.place).into());
            state.set_weather_words(w.now.description.as_str().into());
        }
        let layout = Self::layout(ctx);
        state.set_slot_line(layout.in_slot("line").into());
        state.set_slot_clock(layout.in_slot("clock").into());
        state.set_slot_corner(layout.in_slot("corner").into());
        // The progress line counts only while it shows: catch up the time
        // spent on other screens.
        crate::data::catch_up_position(ctx.ui);
        self.show_rows(ctx);
    }

    /// The cards of row `r` for the page.
    fn cards(&self, ctx: &Ctx, r: usize) -> Vec<DiscoverCard> {
        let Some(row) = self.rows.get(r) else { return Vec::new() };
        let model = home_rows_model(ctx, ID, std::slice::from_ref(row));
        let data = model.row_data(0).map(|d| d.tiles).unwrap_or_default();
        let playing = ctx.ui.global::<crate::NowPlaying>();
        let (title, artist) = (playing.get_title().to_string(), playing.get_artist().to_string());
        row.tiles
            .iter()
            .enumerate()
            .map(|(c, t)| {
                let plays =
                    (self.player == Some((r, c))).then(|| (playing.get_playing(), title.as_str(), artist.as_str()));
                let (kicker, sub, label) = card_words(t, plays);
                DiscoverCard {
                    fid: tile_id((r, c)).into(),
                    data: data.row_data(c).unwrap_or_default(),
                    kicker: kicker.into(),
                    sub: sub.into(),
                    label: label.into(),
                    art: i32::try_from(r * 4 + c).unwrap_or(0),
                    playing: plays.is_some(),
                }
            })
            .collect()
    }

    /// The page for `self.top`: its row big, the next one small, and where
    /// the focus is.
    fn show_rows(&self, ctx: &Ctx) {
        let state = ctx.ui.global::<DiscoverRailState>();
        let (big, small) = (self.top, self.top + 1);
        state.set_big(ModelRc::new(VecModel::from(self.cards(ctx, big))));
        state.set_small(ModelRc::new(VecModel::from(self.cards(ctx, small))));
        state.set_big_row(big as i32);
        state.set_small_row(if small < self.rows.len() { small as i32 } else { -1 });
        let title = |r: usize| self.rows.get(r).map(|row| row.title.clone()).unwrap_or_default();
        // The apps only: "Add an app" is not one.
        let note = |r: usize| {
            self.rows
                .get(r)
                .map(|row| count(row.tiles.iter().filter(|t| t.action == TileAction::App).count()))
                .unwrap_or_default()
        };
        state.set_big_title(title(big).into());
        state.set_big_note(note(big).into());
        state.set_small_title(title(small).into());
        state.set_small_note(note(small).into());
        self.point_at(ctx);
    }

    /// The chosen rail entry, the focused card of each row and the key hints.
    fn point_at(&self, ctx: &Ctx) {
        let state = ctx.ui.global::<DiscoverRailState>();
        let active = |row: usize| match self.at {
            Target::Card(r, c) if r == row => c as i32,
            _ => -1,
        };
        state.set_big_active(active(self.top));
        state.set_small_active(active(self.top + 1));
        let chosen = match self.at {
            Target::Card(r, _) | Target::Rail(r) => r,
            _ => self.top,
        };
        state.set_chosen(chosen as i32);
        state.set_on_rail(matches!(self.at, Target::Rail(_) | Target::Settings));
    }

    /// Shows row `top` big (and the next small) if it is not already.
    fn bring(&mut self, ctx: &Ctx, top: usize) {
        let top = top.min(self.rows.len().saturating_sub(1));
        if top != self.top {
            self.top = top;
            self.show_rows(ctx);
        }
    }

    /// Back to the first row, for the next Home (another screen or an app
    /// is on top now); Back after it returns to the card it was on.
    fn rewind(&mut self, ctx: &mut Ctx) {
        self.release_back(ctx);
        self.away = match self.at {
            Target::Card(r, c) => Some((r, c)),
            _ => self.last_card,
        };
        self.at = Target::Other;
        self.top = 0;
        self.show_rows(ctx);
    }

    /// Where an arrow from `from` goes (Screen::arrow).
    fn way(&mut self, ctx: &mut Ctx, from: &str, action: Action) -> Option<String> {
        let last = self.rows.len().checked_sub(1)?;
        let len = |r: usize| self.rows.get(r).map_or(0, |row| row.tiles.len());
        let network_shown = Self::layout(ctx).get("network").is_some_and(|p| p.on);
        let to_card = |me: &mut Self, ctx: &Ctx, r: usize, col: usize| {
            if r < me.top || r > me.top + 1 {
                me.bring(ctx, r.min(last));
            }
            Some(tile_id((r, me.col_in(r, col))))
        };
        match (target(from), action) {
            (Target::Card(r, c), Action::Left) if c > 0 => Some(tile_id((r, c - 1))),
            (Target::Card(r, _), Action::Left) => Some(rail_id(r)),
            (Target::Card(r, c), Action::Right) => Some(tile_id((r, (c + 1).min(len(r).saturating_sub(1))))),
            // Down: from the big row to the small one; from the small one,
            // the next row comes up under it.
            (Target::Card(r, c), Action::Down) if r < last => {
                if r == self.top + 1 {
                    self.bring(ctx, r);
                }
                Some(tile_id((r + 1, self.col_in(r + 1, c))))
            }
            (Target::Card(..), Action::Down) => Some(from.to_string()),
            // Up: from the small row to the big one; from the big one, the
            // row before it comes back.
            (Target::Card(r, c), Action::Up) if r > 0 => to_card(self, ctx, r - 1, c),
            (Target::Card(..), Action::Up) if network_shown => Some(NETWORK.to_string()),
            (Target::Card(..), Action::Up) => Some(from.to_string()),
            (Target::Card(..), _) => None,
            (Target::Rail(r), Action::Up) if r > 0 => Some(rail_id(r - 1)),
            (Target::Rail(r), Action::Down) if r < last => Some(rail_id(r + 1)),
            (Target::Rail(_), Action::Down) => Some(SETTINGS.to_string()),
            (Target::Rail(r), Action::Right) => to_card(self, ctx, r, 0),
            (Target::Rail(_), _) => Some(from.to_string()),
            (Target::Settings, Action::Up) => Some(rail_id(last)),
            (Target::Settings, Action::Right) => {
                let r = self.top;
                to_card(self, ctx, r, 0)
            }
            (Target::Settings, _) => Some(SETTINGS.to_string()),
            (Target::Network, Action::Down) => {
                let r = self.top;
                to_card(self, ctx, r, 0)
            }
            (Target::Network, _) => Some(NETWORK.to_string()),
            (Target::Other, _) => None,
        }
    }

    fn release_back(&mut self, ctx: &mut Ctx) {
        if self.back_taken {
            self.back_taken = false;
            ctx.pop_back(BACK_KEY);
        }
    }
}

impl Screen for DiscoverRail {
    fn enter(&mut self, ctx: &mut Ctx, view: &str) {
        now_playing::enter(ctx, view);
        self.top = 0;
        self.at = Target::Card(0, 0);
        self.last_card = None;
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
        // The cards carry colours that depend on the skin. A new look on
        // the home screen starts from the first row, so the first card is
        // there for the focus (with one row on the page, the others' cards
        // are not on the screen).
        if Self::is_home(ctx) {
            self.top = 0;
            self.show(ctx);
        }
    }

    /// Home on top of this screen: the page goes back to the first row so
    /// Home lands on its first card, and the rows start from their first
    /// cards again.
    fn home(&mut self, ctx: &mut Ctx) -> bool {
        self.release_back(ctx);
        self.away = None;
        self.last_col.fill(None);
        self.at = Target::Card(0, 0);
        self.top = 0;
        self.show_rows(ctx);
        false
    }

    fn focus_changed(&mut self, ctx: &mut Ctx, item: &str) {
        let at = target(item);
        match at {
            // Moved by the core while something else is on top (Home, the
            // rows reloading): not the viewer's choice.
            Target::Card(..) if self.away.is_some() => {}
            Target::Card(r, c) => {
                if let Some(col) = self.last_col.get_mut(r) {
                    *col = Some(c);
                }
                self.last_card = Some((r, c));
                if !self.back_taken {
                    self.back_taken = true;
                    ctx.push_back(BACK_KEY);
                }
            }
            _ => self.release_back(ctx),
        }
        self.at = at;
        match at {
            // A rail entry shows its row as the focus passes.
            Target::Rail(r) => self.bring(ctx, r),
            // A card of a row not on the page (the core's first item, a
            // card asked for by `return_focus`): its row comes up.
            Target::Card(r, _) if r != self.top && r != self.top + 1 => self.bring(ctx, r),
            _ => {}
        }
        self.point_at(ctx);
    }

    fn back(&mut self, ctx: &mut Ctx, key: &str) {
        if key == BACK_KEY {
            self.release_back(ctx);
            if let Target::Card(r, _) = self.at {
                ctx.focus_item(&rail_id(r));
            }
        }
    }

    /// The way the focus goes; when it brings another row onto the page,
    /// the card is focused once the page shows it (the core knows only the
    /// cards that were there before the key).
    fn arrow(&mut self, ctx: &mut Ctx, from: &str, action: Action) -> Option<String> {
        // A key: the viewer is back on this page.
        self.away = None;
        let before = self.top;
        let to = self.way(ctx, from, action)?;
        // A card the page does not show (the small row is left out on a
        // short screen or with large text): its row comes up big.
        if let Target::Card(r, _) = target(&to)
            && self.top == before
            && !walk::focusable_items(ctx.ui).iter().any(|i| i.id == to)
        {
            self.top = r.min(self.rows.len().saturating_sub(1));
            self.show_rows(ctx);
        }
        if self.top != before && to != from {
            ctx.focus_item(&to);
            return Some(from.to_string());
        }
        Some(to)
    }

    fn return_focus(&mut self, ctx: &mut Ctx) -> Option<String> {
        let (r, c) = self.away.take().or(self.last_card)?;
        let r = r.min(self.rows.len().checked_sub(1)?);
        let c = c.min(self.rows[r].tiles.len().checked_sub(1)?);
        if r != self.top && r != self.top + 1 {
            self.bring(ctx, r);
        }
        Some(tile_id((r, c)))
    }

    fn menu(&mut self, ctx: &mut Ctx, focused: &str) {
        if let Target::Card(r, c) = target(focused)
            && self.rows.get(r).and_then(|row| row.tiles.get(c)).is_some_and(|t| t.action == TileAction::App)
        {
            super::tile_menu(ctx, &self.rows, (r, c));
            self.rewind(ctx);
        }
    }

    fn select(&mut self, ctx: &mut Ctx, item: &str) {
        self.away = None;
        match target(item) {
            Target::Card(r, c) => {
                if let Some(tile) = self.rows.get(r).and_then(|row| row.tiles.get(c)).cloned() {
                    ctx.open_tile(&tile);
                    self.rewind(ctx);
                }
            }
            Target::Rail(r) => {
                let to = tile_id((r, self.col_in(r, 0)));
                ctx.focus_item(&to);
            }
            Target::Settings => {
                ctx.open("settings", "");
                self.rewind(ctx);
            }
            Target::Network => {
                ctx.open("network", "");
                self.rewind(ctx);
            }
            Target::Other => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::sample_rows;

    #[test]
    fn focus_ids_name_cards_the_rail_and_the_buttons() {
        assert_eq!(target("tile-2-5"), Target::Card(2, 5));
        assert_eq!(target(&rail_id(3)), Target::Rail(3));
        assert_eq!(target(SETTINGS), Target::Settings);
        assert_eq!(target(NETWORK), Target::Network);
        assert_eq!(target("tile-x-1"), Target::Other);
        assert_eq!(target("discover-rail-row-x"), Target::Other);
    }

    #[test]
    fn a_row_gets_a_symbol_from_its_name() {
        assert_eq!(rail_icon("Recently used"), 2);
        assert_eq!(rail_icon("Movies"), 4);
        assert_eq!(rail_icon("Watch"), 3);
        assert_eq!(rail_icon("Television"), 3);
        assert_eq!(rail_icon("Music"), 5);
        assert_eq!(rail_icon("Listen"), 5);
        assert_eq!(rail_icon("Games"), 6);
        assert_eq!(rail_icon("Discover"), 1);
        assert_eq!(rail_icon("Make it yours"), 0);
        assert_eq!(rail_icon("Kids' shows"), 3, "a word inside the name");
        assert_eq!(rail_icon("Playlist"), 0, "whole words only");
    }

    #[test]
    fn a_card_says_what_its_app_is_doing() {
        let mut t = sample_rows()[0].tiles[0].clone();
        assert_eq!(card_words(&t, None), (String::new(), String::new(), t.name.clone()));
        t.running = true;
        let (kicker, sub, label) = card_words(&t, None);
        assert_eq!((kicker.as_str(), sub.as_str()), ("Still open", ""));
        assert_eq!(label, format!("{}, still open", t.name));
        let (kicker, sub, label) = card_words(&t, Some((true, "Song", "Band")));
        assert_eq!((kicker.as_str(), sub.as_str()), ("Now playing", "Song · Band"));
        assert_eq!(label, format!("{}, now playing: Song by Band", t.name));
        let (kicker, sub, _) = card_words(&t, Some((false, "", "")));
        assert_eq!((kicker.as_str(), sub.as_str()), ("Paused", ""));
    }

    #[test]
    fn counts_and_the_playing_app() {
        assert_eq!(count(0), "", "a row of settings has no count");
        assert_eq!(count(1), "1 app");
        assert_eq!(count(4), "4 apps");
        let rows = shown_rows(&sample_rows());
        let name = rows[0].tiles[1].name.clone();
        assert_eq!(playing_app(&rows, &name.to_uppercase()), Some((0, 1)));
        assert_eq!(playing_app(&rows, ""), None);
    }

    #[test]
    fn the_top_offers_every_widget_a_place() {
        for (widget, slot) in SLOTS.defaults {
            assert!(SLOTS.slots.iter().any(|s| s.id == *slot), "{widget} in {slot}");
        }
        let layout = Layout::resolve(&SLOTS, None);
        assert_eq!(
            ["line", "clock", "corner"].map(|s| layout.in_slot(s)),
            ["date", "clock", "weather"],
            "the owner's design: the date over the clock, the weather top right"
        );
    }
}
