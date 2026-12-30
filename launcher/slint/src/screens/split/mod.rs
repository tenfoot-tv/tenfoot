//! Split: the owner's Split home screen design (11 December 2026). Owns
//! ui/screens/split/ and this folder.
//!
//! A photo the whole height of the left side with what plays at its foot;
//! on the right the clock, the weather, the rows as categories with their
//! apps in two columns, and "Add an app" and "Settings" at the bottom right
//! instead of in the rows.
//!
//! Focus ids: "tile-<row>-<col>" (rows as shown: no Settings or "Add an app"
//! tile, empty rows left out), [`ADD_APP`], [`SETTINGS`] and [`NETWORK`].
//! The photo's foot shows what plays (the daemon's `nowPlaying`, through the
//! `NowPlaying` global) while "Show what's playing" is on and something
//! plays; otherwise the focused app and its row.
//! Views: "" and, offline only, what plays with sample data (`now_playing::VIEWS`).

use launcher_core::protocol::Action;
use slint::{ComponentHandle, ModelRc, VecModel};

use super::lavender::shown_rows;
use super::living_room::add_app_tile;
use super::{Ctx, Screen, now_playing};
use crate::SplitState;
use crate::core::widgets::{Layout, ShellSlots, Size, Slot};
use crate::data::{Row, home_rows_model};

pub const ADD_APP: &str = "split-add-app";
pub const SETTINGS: &str = "split-settings";
pub const NETWORK: &str = "split-network";

/// The top line's two places. The defaults are the owner's design: the time
/// big at the left, the weather at the right; the date and the network
/// status are off.
pub static SLOTS: ShellSlots = ShellSlots {
    slots: &[
        Slot { id: "left", name: "Top left, big", size: Size::Large },
        Slot { id: "right", name: "Top right, small", size: Size::Small },
    ],
    defaults: &[("clock", "left"), ("weather", "right")],
};

pub fn make() -> Box<dyn Screen> {
    Box::new(Split::default())
}

#[derive(Default)]
struct Split {
    /// The rows as shown.
    rows: Vec<Row>,
    /// The app that had the focus last (Up from the bottom line goes back to it).
    last_tile: Option<(usize, usize)>,
}

/// What a focus id names on Split.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Target {
    Tile(usize, usize),
    AddApp,
    Settings,
    Network,
    Other,
}

fn target(item: &str) -> Target {
    match item {
        ADD_APP => Target::AddApp,
        SETTINGS => Target::Settings,
        NETWORK => Target::Network,
        _ => item
            .strip_prefix("tile-")
            .and_then(|rest| rest.split_once('-'))
            .and_then(|(r, c)| Some(Target::Tile(r.parse().ok()?, c.parse().ok()?)))
            .unwrap_or(Target::Other),
    }
}

impl Split {
    fn show(&mut self, ctx: &mut Ctx) {
        // The same rows as Lavender: Settings and "Add an app" have their own
        // words at the bottom.
        self.rows = shown_rows(&ctx.shared.rows);
        let state = ctx.ui.global::<SplitState>();
        state.set_first_ends(ModelRc::new(VecModel::from(vec![0.0; self.rows.len()])));
        state.set_rows(home_rows_model(ctx, "split", &self.rows));
        state.set_empty(self.rows.is_empty());
        if let Some(w) = &ctx.shared.weather {
            state.set_weather_label(format!("Weather in {}", w.place).into());
        }
        let layout = Layout::resolve(&SLOTS, ctx.shared.home_widgets.get("split").map(Vec::as_slice));
        state.set_slot_left(layout.in_slot("left").into());
        state.set_slot_right(layout.in_slot("right").into());
        // What plays (the core keeps the NowPlaying global).
        let playing = ctx.ui.global::<crate::NowPlaying>();
        state.set_playing_shown(playing.get_shown());
        state.set_playing_title(playing.get_title());
        state.set_playing_artist(playing.get_artist());
        // The progress line counts only while it shows: catch up the time
        // spent on other screens.
        crate::data::catch_up_position(ctx.ui);
        let focused = ctx.ui.global::<crate::Focus>().get_focused();
        self.point_at(ctx, target(&focused));
    }

    /// The row state and the photo's foot for the item that has the focus.
    fn point_at(&self, ctx: &Ctx, at: Target) {
        let state = ctx.ui.global::<SplitState>();
        match at {
            Target::Tile(r, c) => {
                state.set_active_row(r as i32);
                if let Some(row) = self.rows.get(r) {
                    state.set_focus_row(row.title.clone().into());
                    if let Some(t) = row.tiles.get(c) {
                        let longest = t.name.split_whitespace().max_by_key(|w| w.chars().count()).unwrap_or_default();
                        state.set_focus_word(longest.into());
                        state.set_focus_name(t.name.clone().into());
                    }
                }
            }
            // The foot keeps the last app (the bottom words name themselves).
            _ => state.set_active_row(-1),
        }
    }
}

impl Screen for Split {
    fn enter(&mut self, ctx: &mut Ctx, view: &str) {
        now_playing::enter(ctx, view);
        self.show(ctx);
        let first = if self.rows.is_empty() { Target::AddApp } else { Target::Tile(0, 0) };
        self.point_at(ctx, first);
    }

    fn data_changed(&mut self, ctx: &mut Ctx) {
        if ctx.shared.home == "split" {
            self.show(ctx);
        }
    }

    fn skin_changed(&mut self, ctx: &mut Ctx, _look: &crate::skin::Look) {
        if ctx.shared.home == "split" {
            self.show(ctx);
        }
    }

    fn focus_changed(&mut self, ctx: &mut Ctx, item: &str) {
        let at = target(item);
        if let Target::Tile(r, c) = at {
            self.last_tile = Some((r, c));
        }
        self.point_at(ctx, at);
    }

    /// Up and Down move one line of apps at a time, through the categories
    /// in order: the next line may be scrolled out of view (larger text,
    /// many apps), where the core's walk cannot see it. Down from the last
    /// line reaches the bottom line; Up from it goes back to the app the
    /// viewer came from. Left and Right are the core's walk.
    fn arrow(&mut self, ctx: &mut Ctx, from: &str, action: Action) -> Option<String> {
        // Two columns; one at the largest text sizes (SplitTokens.columns).
        let n = ctx.ui.global::<crate::SplitTokens>().get_columns().max(1) as usize;
        let tile = |r: usize, c: usize| Some(format!("tile-{r}-{c}"));
        match (target(from), action) {
            (Target::Tile(r, c), Action::Down) => {
                let len = self.rows.get(r)?.tiles.len();
                if c + n < len {
                    tile(r, c + n)
                } else if c / n < (len - 1) / n {
                    // A later column, above a shorter last line.
                    tile(r, len - 1)
                } else if r + 1 < self.rows.len() {
                    tile(r + 1, (c % n).min(self.rows[r + 1].tiles.len() - 1))
                } else {
                    Some(SETTINGS.to_string())
                }
            }
            (Target::Tile(r, c), Action::Up) => {
                if c >= n {
                    tile(r, c - n)
                } else if r > 0 {
                    let above = self.rows.get(r - 1)?.tiles.len();
                    let last_line = (above - 1) / n * n;
                    tile(r - 1, (last_line + c % n).min(above - 1))
                } else {
                    None
                }
            }
            (Target::AddApp | Target::Settings, Action::Up) => {
                let last = self.rows.len().checked_sub(1)?;
                if let Some((r, c)) = self.last_tile.filter(|(r, c)| *r == last && *c < self.rows[last].tiles.len()) {
                    return tile(r, c);
                }
                tile(last, (self.rows[last].tiles.len() - 1) / n * n)
            }
            // It shows while Settings is chosen; the walk could pick a nearer app.
            (Target::Settings, Action::Left) => Some(ADD_APP.to_string()),
            _ => None,
        }
    }

    fn menu(&mut self, ctx: &mut Ctx, focused: &str) {
        if let Target::Tile(r, c) = target(focused) {
            super::tile_menu(ctx, &self.rows, (r, c));
        }
    }

    fn select(&mut self, ctx: &mut Ctx, item: &str) {
        match target(item) {
            Target::Tile(r, c) => {
                if let Some(tile) = self.rows.get(r).and_then(|row| row.tiles.get(c)).cloned() {
                    ctx.open_tile(&tile);
                }
            }
            Target::AddApp => ctx.open_tile(&add_app_tile(ADD_APP)),
            Target::Settings => ctx.open("settings", ""),
            Target::Network => ctx.open("network", ""),
            Target::Other => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn focus_ids_name_apps_and_the_buttons() {
        assert_eq!(target("tile-1-4"), Target::Tile(1, 4));
        assert_eq!(target(ADD_APP), Target::AddApp);
        assert_eq!(target(SETTINGS), Target::Settings);
        assert_eq!(target(NETWORK), Target::Network);
        assert_eq!(target("tile-x-1"), Target::Other);
        assert_eq!(target("lavender-settings"), Target::Other);
    }

    #[test]
    fn the_top_line_offers_every_widget_a_place() {
        for (widget, slot) in SLOTS.defaults {
            assert!(SLOTS.slots.iter().any(|s| s.id == *slot), "{widget} in {slot}");
        }
        let layout = Layout::resolve(&SLOTS, None);
        assert_eq!(["left", "right"].map(|s| layout.in_slot(s)), ["clock", "weather"], "the owner's design");
    }
}
