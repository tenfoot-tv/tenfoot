//! Lavender: the owner's own home screen design (8 December 2026). Owns
//! ui/screens/lavender/ and this folder.
//!
//! The rows are plain words: each row's name in a left column, its apps
//! across, the focused app's name big at the top left. "Add an app" and
//! "Settings" sit at the bottom right instead of in the rows.
//!
//! Focus ids: "tile-<row>-<col>" (rows as shown: no Settings or "Add an app"
//! tile, empty rows left out), [`ADD_APP`], [`SETTINGS`], [`NETWORK`] and the
//! now-playing banner's [`PLAYER`] buttons. The banner shows what plays
//! (the daemon's `nowPlaying`, through the `NowPlaying` global) while "Show
//! what's playing" is on and something plays; its buttons send `media`.
//! Views: "" and, offline only, the banner with sample data (`now_playing::VIEWS`).

use launcher_core::protocol::{Action, MediaRequest, UiMessage};
use slint::ComponentHandle;

use super::living_room::{add_app_tile, is_add_app_tile};
use super::{Ctx, Screen, now_playing};
use crate::LavenderState;
use crate::core::walk;
use crate::core::widgets::{Layout, ShellSlots, Size, Slot};
use crate::data::{OWN_ROW, Row, Tile, TileAction, home_rows_model};

pub const ADD_APP: &str = "lavender-add-app";
pub const SETTINGS: &str = "lavender-settings";
pub const NETWORK: &str = "lavender-network";
/// The banner's buttons: previous, play or pause, next.
pub const PLAYER: [&str; 3] = ["lavender-player-previous", "lavender-player-pause", "lavender-player-next"];

/// The top line's four places, left to right. The defaults are the owner's
/// design: the date, the weather and the time; the network status is off.
pub static SLOTS: ShellSlots = ShellSlots {
    slots: &[
        Slot { id: "first", name: "Top right, first", size: Size::Small },
        Slot { id: "second", name: "Top right, second", size: Size::Small },
        Slot { id: "third", name: "Top right, third", size: Size::Small },
        Slot { id: "last", name: "Top right, last", size: Size::Small },
    ],
    defaults: &[("date", "second"), ("weather", "third"), ("clock", "last")],
};

pub fn make() -> Box<dyn Screen> {
    Box::new(Lavender::default())
}

#[derive(Default)]
struct Lavender {
    /// The rows as shown.
    rows: Vec<Row>,
    /// The app that had the focus last (Up from the bottom line goes back to it).
    last_tile: Option<(usize, usize)>,
}

/// What a focus id names on Lavender.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Target {
    Tile(usize, usize),
    AddApp,
    Settings,
    Network,
    Player,
    Other,
}

fn target(item: &str) -> Target {
    match item {
        ADD_APP => Target::AddApp,
        SETTINGS => Target::Settings,
        NETWORK => Target::Network,
        _ if PLAYER.contains(&item) => Target::Player,
        _ => item
            .strip_prefix("tile-")
            .and_then(|rest| rest.split_once('-'))
            .and_then(|(r, c)| Some(Target::Tile(r.parse().ok()?, c.parse().ok()?)))
            .unwrap_or(Target::Other),
    }
}

fn is_settings_tile(t: &Tile) -> bool {
    t.action == TileAction::Screen("settings".into())
}

/// The rows as Lavender shows them: Settings and "Add an app" have their own
/// words on the bottom line, so their tiles are left out, and so are rows
/// left empty. No rows at all is the empty home.
pub(crate) fn shown_rows(rows: &[Row]) -> Vec<Row> {
    rows.iter()
        .map(|r| Row {
            tiles: r
                .tiles
                .iter()
                .filter(|t| !is_settings_tile(t) && (r.id == OWN_ROW || !is_add_app_tile(t)))
                .cloned()
                .collect(),
            ..r.clone()
        })
        .filter(|r| !r.tiles.is_empty())
        .collect()
}

impl Lavender {
    fn show(&mut self, ctx: &mut Ctx) {
        self.rows = shown_rows(&ctx.shared.home_rows());
        let state = ctx.ui.global::<LavenderState>();
        state.set_rows(home_rows_model(ctx, "lavender", &self.rows));
        state.set_empty(self.rows.is_empty());
        if let Some(w) = &ctx.shared.weather {
            state.set_weather_label(format!("Weather in {}", w.place).into());
        }
        let layout = Layout::resolve(&SLOTS, ctx.shared.home_widgets.get("lavender").map(Vec::as_slice));
        state.set_slot_first(layout.in_slot("first").into());
        state.set_slot_second(layout.in_slot("second").into());
        state.set_slot_third(layout.in_slot("third").into());
        state.set_slot_last(layout.in_slot("last").into());
        // The shell's own setting (shell.json `options`, chosen in Themes).
        state.set_show_name(ctx.shared.shell_option("lavender", "name") == "on");
        // The banner: what plays (the core keeps the NowPlaying global).
        let playing = ctx.ui.global::<crate::NowPlaying>();
        state.set_playing_shown(playing.get_shown());
        let source = playing.get_source();
        state.set_playing_source(if source.is_empty() {
            "Now playing".into()
        } else {
            format!("Now playing on {source}").into()
        });
        state.set_playing_title(playing.get_title());
        state.set_playing_artist(playing.get_artist());
        state.set_playing_has_art(playing.get_has_art());
        state.set_playing_art(if playing.get_has_art() { playing.get_art() } else { slint::Image::default() });
        state.set_playing_paused(!playing.get_playing());
        // The progress line counts only while it shows: catch up the time
        // spent on other screens.
        crate::data::catch_up_position(ctx.ui);
        // The rows may have changed under the focus: the big name follows.
        let focused = ctx.ui.global::<crate::Focus>().get_focused();
        self.point_at(ctx, target(&focused));
    }

    /// The big name and the row state for the item that has the focus.
    fn point_at(&self, ctx: &Ctx, at: Target) {
        let state = ctx.ui.global::<LavenderState>();
        let name = match at {
            Target::Tile(r, c) => {
                state.set_active_row(r as i32);
                state.set_active_col(c as i32);
                self.rows.get(r).and_then(|row| row.tiles.get(c)).map(|t| t.name.clone())
            }
            Target::AddApp => Some("Add an app".to_string()),
            Target::Settings => Some("Settings".to_string()),
            Target::Network => Some("Network".to_string()),
            Target::Player | Target::Other => None,
        };
        if !matches!(at, Target::Tile(..)) {
            state.set_active_row(-1);
        }
        if let Some(name) = name {
            state.set_focus_name(name.into());
        }
    }
}

impl Screen for Lavender {
    fn enter(&mut self, ctx: &mut Ctx, view: &str) {
        now_playing::enter(ctx, view);
        self.show(ctx);
        let first = if self.rows.is_empty() { Target::AddApp } else { Target::Tile(0, 0) };
        self.point_at(ctx, first);
    }

    fn data_changed(&mut self, ctx: &mut Ctx) {
        if ctx.shared.home == "lavender" {
            self.show(ctx);
        }
    }

    fn skin_changed(&mut self, ctx: &mut Ctx, _look: &crate::skin::Look) {
        // Rows carry tile colours that depend on the skin.
        if ctx.shared.home == "lavender" {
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

    /// Up and Down move one row at a time: the words of the rows are not in
    /// columns, so the core's walk could skip a short row for a long one
    /// (from "The Roku Channel" past "Bandcamp" to "Add an app"). Down from
    /// the last row reaches the bottom line; Up from it goes back to the app
    /// the viewer came from. Everything else is the core's walk.
    fn arrow(&mut self, ctx: &mut Ctx, from: &str, action: Action) -> Option<String> {
        let last = self.rows.len().checked_sub(1)?;
        let row = match (target(from), action) {
            (Target::Tile(r, _), Action::Down) if r < last => Some(r + 1),
            (Target::Tile(r, _), Action::Up) if r > 0 => Some(r - 1),
            (Target::Tile(r, _), Action::Down) if r == last => None,
            (Target::AddApp | Target::Settings, Action::Up) => {
                if let Some((r, c)) = self.last_tile.filter(|(r, c)| *r == last && *c < self.rows[last].tiles.len()) {
                    return Some(format!("tile-{r}-{c}"));
                }
                Some(last)
            }
            _ => return None,
        };
        let items = walk::focusable_items(ctx.ui);
        let (fx, _) = items.iter().find(|i| i.id == from)?.rect.center();
        let wanted = |id: &str| match (row, target(id)) {
            (Some(r), Target::Tile(tr, _)) => tr == r,
            (None, t) => matches!(t, Target::AddApp | Target::Settings),
            _ => false,
        };
        items
            .iter()
            .filter(|i| wanted(&i.id))
            .min_by(|a, b| (a.rect.center().0 - fx).abs().total_cmp(&(b.rect.center().0 - fx).abs()))
            .map(|i| i.id.clone())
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
            Target::Player => {
                let request = match PLAYER.iter().position(|p| *p == item) {
                    Some(0) => MediaRequest::Previous,
                    Some(1) => MediaRequest::PlayPause,
                    _ => MediaRequest::Next,
                };
                ctx.send(UiMessage::Media(request));
            }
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
        assert_eq!(target(PLAYER[1]), Target::Player);
        assert_eq!(target("tile-x-1"), Target::Other);
        assert_eq!(target("living-room-settings"), Target::Other);
    }

    #[test]
    fn settings_and_add_an_app_leave_the_rows() {
        let rows = shown_rows(&crate::data::sample_rows());
        assert!(rows.iter().flat_map(|r| &r.tiles).all(|t| !is_settings_tile(t) && !is_add_app_tile(t)));
        assert_eq!(rows[0].tiles.len(), 3, "Stremio, The Roku Channel, YouTube");
        let empty = shown_rows(&crate::data::build_rows(&[], &[], std::path::Path::new(".")));
        assert!(empty.is_empty(), "no apps: no rows, the bottom line offers Add an app");
    }

    #[test]
    fn the_top_line_offers_every_widget_a_place() {
        for (widget, slot) in SLOTS.defaults {
            assert!(SLOTS.slots.iter().any(|s| s.id == *slot), "{widget} in {slot}");
        }
        let layout = Layout::resolve(&SLOTS, None);
        assert_eq!(
            ["first", "second", "third", "last"].map(|s| layout.in_slot(s)),
            ["", "date", "weather", "clock"],
            "the owner's design: date, weather, time"
        );
    }
}
