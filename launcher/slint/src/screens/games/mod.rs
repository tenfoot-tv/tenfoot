//! The Games wall: the covers of the games on this PC (the daemon's `games`),
//! the last played first. OK plays one, Menu has its few choices, and
//! "Choose games" says which show. Stores are only read: nothing signs in.
//!
//! Views: "" the wall, "choose" which games show, and for the tests and
//! pictures "game", the first game's choices, and "close", the question
//! before an open game is closed (what was not saved in it is lost).

use std::rc::Rc;

use launcher_core::protocol::{DaemonMessage, GameTile, GamesReply, GamesRequest, StoreGames, StoreState, UiMessage};
use slint::{ComponentHandle, Model, ModelRc, VecModel};

use super::{Ctx, Screen};
use crate::core::pictures;
use crate::{GameCard, GameChoice, GamesState};

pub const VIEWS: &[&str] = &["", "choose", "game", CLOSE];
const BACK: &str = "games";
const IN_VIEW: &str = "games-view";
const CARD: &str = "games-card-";
const SHOW: &str = "games-show-";
/// The close question's view and its answers (the safe one is focused).
const CLOSE: &str = "close";
const CLOSE_YES: &str = "games-close-yes";
const CLOSE_NO: &str = "games-close-no";
/// Covers are in memory only this far from the focus: a wall of hundreds
/// stays light.
const NEAR: usize = 30;

pub fn make() -> Box<dyn Screen> {
    Box::new(Games::default())
}

#[derive(Default)]
pub struct Games {
    shown: bool,
    view: String,
    stores: Vec<StoreGames>,
    games: Option<Vec<GameTile>>,
    cards: Rc<VecModel<GameCard>>,
    /// The cover the focus was on last.
    at: usize,
    /// The game of the "game" view, by ID.
    game: Option<String>,
    /// The focus goes to the first cover when the games come.
    waiting: bool,
}

fn index(item: &str, prefix: &str) -> Option<usize> {
    item.strip_prefix(prefix)?.parse().ok()
}

fn count(n: usize) -> String {
    if n == 1 { "1 game".into() } else { format!("{n} games") }
}

fn store_words(s: &StoreGames) -> String {
    match s.state {
        StoreState::NotInstalled => format!("{}: not installed", s.store.title()),
        StoreState::Unreadable => format!("{}: its games could not be read", s.store.title()),
        StoreState::Ready => format!("{}: {}", s.store.title(), count(s.games as usize)),
    }
}

impl Games {
    fn all(&self) -> &[GameTile] {
        self.games.as_deref().unwrap_or_default()
    }

    fn on_wall(&self) -> impl Iterator<Item = &GameTile> {
        self.all().iter().filter(|g| g.shown)
    }

    /// The ID of the game under a cover.
    fn id_at(&self, i: usize) -> Option<String> {
        let game = self.on_wall().nth(i)?;
        Some(game.id.clone())
    }

    fn show(&mut self, ctx: &Ctx) {
        let state = ctx.ui.global::<GamesState>();
        let cards: Vec<GameCard> = self
            .on_wall()
            .map(|g| GameCard {
                name: g.name.as_str().into(),
                open: ctx.shared.background.contains(&g.id),
                ..GameCard::default()
            })
            .collect();
        let n = cards.len();
        self.at = self.at.min(n.saturating_sub(1));
        self.cards = Rc::new(VecModel::from(cards));
        self.covers(ctx);
        state.set_cards(ModelRc::from(self.cards.clone()));
        let choices: Vec<_> =
            self.all().iter().map(|g| GameChoice { name: g.name.as_str().into(), on: g.shown }).collect();
        state.set_choices(ModelRc::new(VecModel::from(choices)));
        state.set_loaded(self.games.is_some());
        state.set_heading(count(n).into());
        state.set_stores(self.stores.iter().map(store_words).collect::<Vec<_>>().join(". ").into());
        let ready = self.stores.iter().any(|s| s.state == StoreState::Ready);
        let missing = self.stores.iter().find(|s| s.state == StoreState::NotInstalled).filter(|_| !ready);
        state.set_get(missing.map(|s| s.store.title()).unwrap_or_default().into());
        let empty = match () {
            () if n > 0 => String::new(),
            () if !self.all().is_empty() => {
                "Every game is taken off this screen. Choose games brings them back.".into()
            }
            () if ready => "No games are installed yet. Install one in its store, and it shows here.".into(),
            () => self.stores.iter().map(|s| format!("{}.", store_words(s))).collect::<Vec<_>>().join(" "),
        };
        state.set_empty(empty.into());
        self.show_view(ctx);
    }

    fn show_view(&self, ctx: &Ctx) {
        let state = ctx.ui.global::<GamesState>();
        state.set_view(self.view.as_str().into());
        let game = self.game.as_ref().and_then(|id| self.all().iter().find(|g| g.id == *id));
        state.set_name(game.map(|g| g.name.as_str()).unwrap_or_default().into());
        state.set_open(game.is_some_and(|g| ctx.shared.background.contains(&g.id)));
    }

    /// Reads the covers near the focus and lets the others go.
    fn covers(&self, ctx: &Ctx) {
        for (i, game) in self.on_wall().enumerate() {
            let Some(mut card) = self.cards.row_data(i) else { break };
            let near = i.abs_diff(self.at) <= NEAR;
            if near == card.has_cover || (near && game.cover.is_none()) {
                continue;
            }
            let cover = near
                .then(|| pictures::load_cover(ctx.shared, &game.name, game.cover.as_deref().unwrap_or_default()))
                .flatten();
            if near && cover.is_none() {
                continue;
            }
            card.has_cover = cover.is_some();
            card.cover = cover.unwrap_or_default();
            self.cards.set_row_data(i, card);
        }
    }

    fn first(&self) -> String {
        if self.on_wall().next().is_some() {
            return format!("{CARD}{}", self.at);
        }
        let get = self.stores.iter().all(|s| s.state == StoreState::NotInstalled) && !self.stores.is_empty();
        if get { "games-get" } else { "games-choose" }.into()
    }

    fn go(&mut self, ctx: &mut Ctx, view: &str) {
        if self.view.is_empty() {
            ctx.push_back(IN_VIEW);
        }
        self.view = view.into();
        self.show_view(ctx);
        let first = match view {
            "game" => "games-play",
            CLOSE => CLOSE_NO,
            _ if self.all().is_empty() => "games-back",
            _ => "games-show-0",
        };
        ctx.focus_item(first);
    }

    /// From the close question back to the game's choices, on Close while
    /// the game is still open.
    fn back_to_game(&mut self, ctx: &mut Ctx) {
        self.view = "game".into();
        self.show_view(ctx);
        let open = ctx.ui.global::<GamesState>().get_open();
        ctx.focus_item(if open { "games-close" } else { "games-play" });
    }

    fn back_to_wall(&mut self, ctx: &mut Ctx, focus: &str) {
        ctx.pop_back(IN_VIEW);
        self.view.clear();
        self.show(ctx);
        ctx.focus_item(focus);
    }

    fn ask(&self, ctx: &mut Ctx, request: GamesRequest) {
        ctx.send(UiMessage::Games(request));
    }
}

impl Screen for Games {
    fn enter(&mut self, ctx: &mut Ctx, view: &str) {
        *self = Games { shown: true, waiting: true, ..Games::default() };
        ctx.push_back(BACK);
        self.show(ctx);
        ctx.focus_item("games-back");
        if !view.is_empty() {
            self.view = view.into();
            ctx.push_back(IN_VIEW);
        }
        self.ask(ctx, GamesRequest::List);
    }

    fn leave(&mut self, ctx: &mut Ctx) {
        // The covers go with it.
        *self = Games::default();
        self.show(ctx);
    }

    fn link_lost(&mut self, ctx: &mut Ctx) {
        if self.shown && self.games.is_none() {
            self.ask(ctx, GamesRequest::List);
        }
    }

    fn select(&mut self, ctx: &mut Ctx, item: &str) {
        if let Some(i) = index(item, CARD) {
            if let Some(id) = self.id_at(i) {
                self.ask(ctx, GamesRequest::Open { id });
            }
            return;
        }
        if let Some(i) = index(item, SHOW) {
            if let Some(game) = self.games.as_mut().and_then(|g| g.get_mut(i)) {
                game.shown = !game.shown;
                let request = GamesRequest::Show { id: game.id.clone(), on: game.shown };
                self.ask(ctx, request);
                self.show(ctx);
            }
            return;
        }
        let game = self.game.clone();
        match (item, game) {
            ("games-back", _) if self.view.is_empty() => ctx.close(),
            ("games-back", _) => self.back(ctx, IN_VIEW),
            ("games-choose", _) => self.go(ctx, "choose"),
            ("games-get", _) => {
                let store = self.stores.first().map(|s| s.store.title().to_string());
                *ctx.shared.voice_search.borrow_mut() = store;
                ctx.open("add-app", "");
            }
            ("games-play", Some(id)) => self.ask(ctx, GamesRequest::Open { id }),
            ("games-close", Some(_)) => self.go(ctx, CLOSE),
            (CLOSE_NO, _) => self.back_to_game(ctx),
            (CLOSE_YES, Some(app_id)) => {
                ctx.send(UiMessage::CloseApp { app_id });
                let at = format!("{CARD}{}", self.at);
                self.back_to_wall(ctx, &at);
            }
            ("games-hide", Some(id)) => {
                if let Some(g) = self.games.iter_mut().flatten().find(|g| g.id == id) {
                    g.shown = false;
                }
                self.ask(ctx, GamesRequest::Show { id, on: false });
                self.at = self.at.min(self.on_wall().count().saturating_sub(1));
                let first = self.first();
                self.back_to_wall(ctx, &first);
            }
            _ => {}
        }
    }

    fn focus_changed(&mut self, ctx: &mut Ctx, item: &str) {
        if let Some(i) = index(item, CARD) {
            self.at = i;
            self.covers(ctx);
        }
    }

    fn menu(&mut self, ctx: &mut Ctx, focused: &str) {
        if let Some(i) = index(focused, CARD)
            && let Some(id) = self.id_at(i)
        {
            self.game = Some(id);
            self.go(ctx, "game");
        }
    }

    fn back(&mut self, ctx: &mut Ctx, key: &str) {
        if key != IN_VIEW {
            return ctx.close();
        }
        if self.view == CLOSE {
            return self.back_to_game(ctx);
        }
        let to = if self.view == "game" { format!("{CARD}{}", self.at) } else { "games-choose".into() };
        self.back_to_wall(ctx, &to);
    }

    fn message(&mut self, ctx: &mut Ctx, message: &DaemonMessage) {
        if !self.shown {
            return;
        }
        match message {
            DaemonMessage::Games { reply: GamesReply::List { stores, games } } => {
                self.stores = stores.clone();
                self.games = Some(games.clone());
                if (self.view == "game" || self.view == CLOSE) && self.game.is_none() {
                    self.game = self.id_at(0);
                }
                self.show(ctx);
                if std::mem::take(&mut self.waiting) {
                    let first = match self.view.as_str() {
                        "" => self.first(),
                        "game" => "games-play".into(),
                        CLOSE => CLOSE_NO.into(),
                        _ if games.is_empty() => "games-back".into(),
                        _ => "games-show-0".into(),
                    };
                    ctx.focus_item(&first);
                }
            }
            // "Still open" comes and goes.
            DaemonMessage::Running { .. } => {
                self.show(ctx);
                // The game ended by itself while its close question was open.
                if self.view == CLOSE && !ctx.ui.global::<GamesState>().get_open() {
                    self.back_to_game(ctx);
                }
            }
            _ => {}
        }
    }
}
