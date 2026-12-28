//! Guide: the owner's Guide design (picture 12). Owns ui/screens/guide/ and
//! this folder.
//!
//! Each row is a section: its name in dim capitals over its apps, one line
//! per app (the name in a cell of its own, what the app is doing in a wide
//! cell after it). "Add an app" sits bottom left and "Settings" bottom right
//! instead of in the rows.
//!
//! Focus ids: "tile-<row>-<col>" (rows as shown: no Settings or "Add an app"
//! tile, empty rows left out), [`ADD_APP`], [`SETTINGS`], [`NETWORK`] and the
//! playing app's [`PLAYER`] buttons. While something plays (the daemon's
//! `nowPlaying`, through the `NowPlaying` global, with "Show what's playing"
//! on) a banner shows it; the app it plays in, when it has a line, carries
//! the player's buttons on that line (Right from its name). Back on a button
//! returns to the app's name. Views: "" and, offline only, the sample song
//! (`now_playing::VIEWS`).

use launcher_core::protocol::{Action, MediaRequest, UiMessage};
use slint::{ComponentHandle, ModelRc, VecModel};

use super::lavender::shown_rows;
use super::living_room::add_app_tile;
use super::{Ctx, Screen, now_playing};
use crate::core::widgets::{Layout, ShellSlots, Size, Slot};
use crate::data::Row;
use crate::{GuideLine, GuideState};

pub const ADD_APP: &str = "guide-add-app";
pub const SETTINGS: &str = "guide-settings";
pub const NETWORK: &str = "guide-network";
/// The playing app's buttons: previous, play or pause, next.
pub const PLAYER: [&str; 3] = ["guide-player-previous", "guide-player-pause", "guide-player-next"];
/// Back on a player button returns to the playing app's name.
const BACK_KEY: &str = "guide-player";

/// The top line's four places, left to right. The defaults are the owner's
/// design: the date, the time and the weather; the network status is off.
pub static SLOTS: ShellSlots = ShellSlots {
    slots: &[
        Slot { id: "first", name: "Top right, first", size: Size::Small },
        Slot { id: "second", name: "Top right, second", size: Size::Small },
        Slot { id: "third", name: "Top right, third", size: Size::Small },
        Slot { id: "last", name: "Top right, last", size: Size::Small },
    ],
    defaults: &[("date", "second"), ("clock", "third"), ("weather", "last")],
};

pub fn make() -> Box<dyn Screen> {
    Box::new(Guide::default())
}

#[derive(Default)]
struct Guide {
    /// The rows as shown.
    rows: Vec<Row>,
    /// The playing app's place, when it has a line.
    player: Option<(usize, usize)>,
    /// Back is taken while the focus is on the player's buttons.
    back_taken: bool,
}

/// What a focus id names on the Guide.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Target {
    Tile(usize, usize),
    AddApp,
    Settings,
    Network,
    Player(usize),
    Other,
}

fn target(item: &str) -> Target {
    match item {
        ADD_APP => Target::AddApp,
        SETTINGS => Target::Settings,
        NETWORK => Target::Network,
        _ => match PLAYER.iter().position(|p| *p == item) {
            Some(i) => Target::Player(i),
            None => item
                .strip_prefix("tile-")
                .and_then(|rest| rest.split_once('-'))
                .and_then(|(r, c)| Some(Target::Tile(r.parse().ok()?, c.parse().ok()?)))
                .unwrap_or(Target::Other),
        },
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

/// The guide's lines: each row's name in capitals, then one line per app.
fn lines(rows: &[Row], player: Option<(usize, usize)>) -> Vec<GuideLine> {
    let mut out = Vec::new();
    for (r, row) in rows.iter().enumerate() {
        out.push(GuideLine {
            heading: row.title.to_uppercase().into(),
            label: row.title.clone().into(),
            ..GuideLine::default()
        });
        for (c, t) in row.tiles.iter().enumerate() {
            let what = if t.running { "Still open" } else { "" };
            let spoken = if t.running { format!("{}, still open", t.name) } else { t.name.clone() };
            let label = if c == 0 { format!("{}: {spoken}", row.title) } else { spoken };
            out.push(GuideLine {
                fid: format!("tile-{r}-{c}").into(),
                name: t.name.clone().into(),
                label: label.into(),
                what: what.into(),
                player: player == Some((r, c)),
                ..GuideLine::default()
            });
        }
    }
    out
}

impl Guide {
    fn show(&mut self, ctx: &mut Ctx) {
        self.rows = shown_rows(&ctx.shared.lasting_rows());
        let playing = ctx.ui.global::<crate::NowPlaying>();
        let source = playing.get_source().to_string();
        self.player = if playing.get_shown() { playing_app(&self.rows, &source) } else { None };
        let state = ctx.ui.global::<GuideState>();
        state.set_lines(ModelRc::new(VecModel::from(lines(&self.rows, self.player))));
        state.set_empty(self.rows.is_empty());
        if let Some(w) = &ctx.shared.weather {
            state.set_weather_label(format!("Weather in {}", w.place).into());
        }
        let layout = Layout::resolve(&SLOTS, ctx.shared.home_widgets.get("guide").map(Vec::as_slice));
        state.set_slot_first(layout.in_slot("first").into());
        state.set_slot_second(layout.in_slot("second").into());
        state.set_slot_third(layout.in_slot("third").into());
        state.set_slot_last(layout.in_slot("last").into());
        // The banner's first line: where it plays, and whether it plays.
        let now = if playing.get_playing() { "Now playing" } else { "Paused" };
        let spoken = if source.is_empty() { now.to_string() } else { format!("{source}, {}", now.to_lowercase()) };
        let shown = if source.is_empty() { now.to_string() } else { format!("{source} • {now}") };
        state.set_kicker(shown.to_uppercase().into());
        state.set_kicker_spoken(spoken.into());
        let name = self.player.and_then(|(r, c)| self.rows.get(r)?.tiles.get(c)).map(|t| t.name.clone());
        state.set_player_name(name.unwrap_or_default().into());
        // The progress line counts only while it shows: catch up the time
        // spent on other screens.
        crate::data::catch_up_position(ctx.ui);
    }

    fn release_back(&mut self, ctx: &mut Ctx) {
        if self.back_taken {
            self.back_taken = false;
            ctx.pop_back(BACK_KEY);
        }
    }
}

impl Screen for Guide {
    fn enter(&mut self, ctx: &mut Ctx, view: &str) {
        now_playing::enter(ctx, view);
        self.show(ctx);
    }

    fn leave(&mut self, ctx: &mut Ctx) {
        self.release_back(ctx);
    }

    fn data_changed(&mut self, ctx: &mut Ctx) {
        if ctx.shared.home == "guide" {
            self.show(ctx);
        }
    }

    fn skin_changed(&mut self, ctx: &mut Ctx, _look: &crate::skin::Look) {
        if ctx.shared.home == "guide" {
            self.show(ctx);
        }
    }

    /// Back on a player button returns to the playing app's name.
    fn focus_changed(&mut self, ctx: &mut Ctx, item: &str) {
        if matches!(target(item), Target::Player(_)) {
            if !self.back_taken {
                self.back_taken = true;
                ctx.push_back(BACK_KEY);
            }
        } else {
            self.release_back(ctx);
        }
    }

    fn back(&mut self, ctx: &mut Ctx, key: &str) {
        if key == BACK_KEY {
            self.release_back(ctx);
            if let Some((r, c)) = self.player {
                ctx.focus_item(&format!("tile-{r}-{c}"));
            }
        }
    }

    /// Up and Down go one app at a time, across the sections, the bottom
    /// line after the last (the core's walk could pick "Settings" over an
    /// app scrolled out of the window). Left and Right stay on a line: Right
    /// from the playing app's name goes to its buttons, along them, and Left
    /// back to the name.
    fn arrow(&mut self, _ctx: &mut Ctx, from: &str, action: Action) -> Option<String> {
        let tile = |(r, c): (usize, usize)| format!("tile-{r}-{c}");
        let apps: Vec<(usize, usize)> =
            self.rows.iter().enumerate().flat_map(|(r, row)| (0..row.tiles.len()).map(move |c| (r, c))).collect();
        let at = match target(from) {
            Target::Tile(r, c) => apps.iter().position(|a| *a == (r, c)),
            Target::Player(_) => self.player.and_then(|p| apps.iter().position(|a| *a == p)),
            _ => None,
        };
        match (target(from), action) {
            (Target::Tile(..) | Target::Player(_), Action::Down) => {
                return Some(at.and_then(|i| apps.get(i + 1)).map_or_else(|| SETTINGS.to_string(), |a| tile(*a)));
            }
            (Target::Tile(..) | Target::Player(_), Action::Up) => {
                return at.and_then(|i| i.checked_sub(1)).map(|i| tile(apps[i]));
            }
            (Target::AddApp | Target::Settings, Action::Up) => return apps.last().map(|a| tile(*a)),
            _ => {}
        }
        match (target(from), action) {
            // It shows while Settings is chosen; the walk could pick a nearer app.
            (Target::Settings, Action::Left) => Some(ADD_APP.to_string()),
            (Target::Tile(r, c), Action::Right) if self.player == Some((r, c)) => Some(PLAYER[0].to_string()),
            (Target::Tile(..), Action::Left | Action::Right) => Some(from.to_string()),
            (Target::Player(0), Action::Left) => Some(self.player.map_or_else(|| from.to_string(), tile)),
            (Target::Player(i), Action::Left) => Some(PLAYER[i - 1].to_string()),
            (Target::Player(i), Action::Right) => Some(PLAYER.get(i + 1).unwrap_or(&PLAYER[i]).to_string()),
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
            Target::Player(i) => {
                let request = match i {
                    0 => MediaRequest::Previous,
                    1 => MediaRequest::PlayPause,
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
        assert_eq!(target(PLAYER[1]), Target::Player(1));
        assert_eq!(target("tile-x-1"), Target::Other);
        assert_eq!(target("lavender-settings"), Target::Other);
    }

    #[test]
    fn each_row_is_a_section_over_its_apps() {
        let rows = shown_rows(&crate::data::sample_rows());
        let lines = lines(&rows, None);
        assert_eq!(lines.len(), rows.len() + rows.iter().map(|r| r.tiles.len()).sum::<usize>());
        assert_eq!(lines[0].heading, rows[0].title.to_uppercase());
        assert_eq!(lines[0].label, rows[0].title);
        assert_eq!(lines[1].fid, "tile-0-0");
        assert!(lines[1].label.starts_with(&format!("{}: ", rows[0].title)), "the first app says its section");
        assert!(lines.iter().all(|l| !l.player));
    }

    #[test]
    fn the_playing_app_carries_the_player() {
        let rows = shown_rows(&crate::data::sample_rows());
        let (r, c, name) = rows
            .iter()
            .enumerate()
            .find_map(|(r, row)| row.tiles.first().map(|t| (r, 0, t.name.clone())))
            .expect("an app");
        assert_eq!(playing_app(&rows, &name.to_uppercase()), Some((r, c)), "the name, any case");
        assert_eq!(playing_app(&rows, ""), None);
        assert_eq!(playing_app(&rows, "Nothing by that name"), None);
        let lines = lines(&rows, Some((r, c)));
        assert_eq!(lines.iter().filter(|l| l.player).count(), 1);
        assert!(lines.iter().any(|l| l.player && l.fid == format!("tile-{r}-{c}")));
    }

    #[test]
    fn the_top_line_offers_every_widget_a_place() {
        for (widget, slot) in SLOTS.defaults {
            assert!(SLOTS.slots.iter().any(|s| s.id == *slot), "{widget} in {slot}");
        }
        let layout = Layout::resolve(&SLOTS, None);
        assert_eq!(
            ["first", "second", "third", "last"].map(|s| layout.in_slot(s)),
            ["", "date", "clock", "weather"],
            "the owner's design: date, time, weather"
        );
    }

    /// The now-playing banner's kicker ("PLAYING") is drawn in the accent
    /// colour on the banner (`guide/screen.slint`), a pair the shared list
    /// in `theme::contrast` cannot know. A label: 4.5:1 in the screen's own
    /// colours and in every ready-made set (colour review, 18 December).
    #[test]
    fn the_banner_kicker_reads_in_every_set() {
        use launcher_core::skin::HexColor;
        use launcher_core::theme::presets::presets;
        use launcher_core::theme::shells::safe_skin;
        let tokens = include_str!("../../../ui/screens/guide/tokens.slint");
        let banner =
            tokens.split("out property <color> banner:").nth(1).and_then(|s| s.split(';').next()).expect("banner");
        let mut looks = vec![("guide".to_string(), safe_skin("guide").colors)];
        looks.extend(presets("guide").into_iter().map(|p| (p.name.to_string(), p.roles())));
        for (look, c) in looks {
            // A fixed colour today; the set's solid panel if it follows the set.
            let ground = HexColor::parse(banner.trim()).unwrap_or_else(|| c.surface_strong.clone());
            let ratio = c.accent.contrast(&ground);
            assert!(ratio >= 4.5, "{look}: the kicker {} on {} is {ratio:.2}:1", c.accent.as_str(), ground.as_str());
        }
    }
}
