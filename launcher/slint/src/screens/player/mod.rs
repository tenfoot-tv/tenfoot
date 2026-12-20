//! The music player over the whole screen (the owner's mockup after the older
//! Spotify TV, 17 December 2026): what plays, how far it is, and the buttons
//! that work for it. Opened from Music's Now playing; Back closes it.
//!
//! - What plays is the now-playing session every home screen shows (our own
//!   mpv has one too), or the radio station where its player has none.
//! - After a while with no button only the song shows (`calm`, counted in
//!   ui/screens/player); then the whole page is one item, `player-wake`, and
//!   the first OK or arrow only brings the buttons back (Back still closes it).
//!
//! Views: "" only.

use launcher_core::protocol::{Action, DaemonMessage, MediaRequest, RadioRequest, Station, UiMessage};
use slint::ComponentHandle;

use super::{Ctx, Screen, music, now_playing, visualiser};
use crate::{NowPlaying, PlayerState};

pub const ID: &str = "player";
pub const VIEWS: &[&str] = &[""];
pub const PLAY: &str = "player-play";
const HEART: &str = "player-heart";
const NEXT: &str = "player-next";
const PREVIOUS: &str = "player-previous";
const VISUALISER: &str = "player-visualiser";
/// Calm, the whole page: OK brings the buttons back.
const WAKE: &str = "player-wake";

pub fn make() -> Box<dyn Screen> {
    Box::new(Player::default())
}

/// What pause and play act on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Source {
    #[default]
    Nothing,
    /// A media session (another player's, or our own mpv's).
    Session,
    /// The radio, where its mpv has no media session.
    Radio,
    /// The made-up song of offline mode.
    Sample,
}

#[derive(Default)]
struct Player {
    source: Source,
    playing: bool,
    /// The station that plays, to start it again after a pause.
    station: Option<Station>,
    /// The made-up song was put up by this screen, which takes it away again.
    own_song: bool,
}

impl Player {
    fn state<'a>(ctx: &'a Ctx) -> PlayerState<'a> {
        ctx.ui.global::<PlayerState>()
    }

    /// Everything shows again, for a while. True when it was calm.
    fn wake(ctx: &Ctx) -> bool {
        let state = Self::state(ctx);
        state.set_idle(0);
        let was = state.get_calm();
        state.set_calm(false);
        was
    }

    fn show(&mut self, ctx: &Ctx) {
        let state = Self::state(ctx);
        let shown = ctx.ui.global::<NowPlaying>();
        if ctx.shared.station.is_some() {
            self.station.clone_from(&ctx.shared.station);
        }
        let sample = ctx.shared.offline && ctx.shared.now_playing.is_none() && ctx.shared.station.is_none();
        if sample && !shown.get_shown() {
            self.own_song = true;
            crate::data::show_now_playing(ctx.ui, now_playing::sample(now_playing::VIEWS[0]).as_ref(), None);
        }
        let (from, title, artist) = if sample || shown.get_shown() {
            self.source = if sample { Source::Sample } else { Source::Session };
            self.playing = sample || shown.get_playing();
            let from = match shown.get_source() {
                _ if ctx.shared.station.is_some() => "Internet radio".into(),
                name if name.is_empty() => "Music".into(),
                name => name,
            };
            (from, shown.get_title(), shown.get_artist())
        } else if let Some(station) = &self.station {
            self.source = Source::Radio;
            self.playing = ctx.shared.station.is_some();
            ("Internet radio".into(), station.name.as_str().into(), music::station_detail(station).into())
        } else {
            self.source = Source::Nothing;
            self.playing = false;
            ("Nothing".into(), "Nothing is playing".into(), "Choose a radio station or a song in Music.".into())
        };
        let session = self.source == Source::Session || self.source == Source::Sample;
        state.set_spoken(if artist.is_empty() { title.clone() } else { slint::format!("{title}, {artist}") });
        state.set_from(from);
        state.set_title(title);
        state.set_artist(artist);
        state.set_has_cover(session && shown.get_has_art());
        state.set_cover(shown.get_art());
        state.set_playing(self.playing);
        state.set_can_play(match self.source {
            Source::Session => shown.get_can_play_pause(),
            Source::Nothing => false,
            Source::Radio | Source::Sample => true,
        });
        state.set_can_next(session && shown.get_can_next());
        state.set_can_previous(session && shown.get_can_previous());
        state.set_timed(session && shown.get_progress() >= 0.0);
        let station = self.station.as_ref().filter(|_| ctx.shared.station.is_some());
        state.set_station(station.is_some());
        state.set_saved(station.is_some_and(|s| s.favourite));
        state.set_visualiser(visualiser::is_on(ctx.shared));
        if !self.playing {
            Self::wake(ctx);
        }
    }

    fn play_pause(&mut self, ctx: &mut Ctx) {
        match self.source {
            Source::Nothing => return,
            Source::Session => ctx.send(UiMessage::Media(MediaRequest::PlayPause)),
            Source::Radio if self.playing => ctx.send(UiMessage::Radio(RadioRequest::Stop)),
            Source::Radio => {
                let Some(station) = &self.station else { return };
                ctx.send(UiMessage::Radio(RadioRequest::Play { station_uuid: station.station_uuid.clone() }));
            }
            Source::Sample => {}
        }
        self.playing = !self.playing;
        Self::state(ctx).set_playing(self.playing);
    }

    /// The heart: the station into Favorites, or out of them.
    fn keep(&mut self, ctx: &mut Ctx) {
        let Some(station) = self.station.as_mut() else { return };
        station.favourite = !station.favourite;
        let (uuid, on, name) = (station.station_uuid.clone(), station.favourite, station.name.clone());
        ctx.send(UiMessage::Radio(RadioRequest::Favourite { station_uuid: uuid, on }));
        ctx.notice(&if on { format!("{name} is in Favorites.") } else { format!("{name} is no longer in Favorites.") });
        Self::state(ctx).set_saved(on);
    }
}

impl Screen for Player {
    fn enter(&mut self, ctx: &mut Ctx, _view: &str) {
        self.station = None;
        Self::state(ctx).set_calm(false);
        Self::wake(ctx);
        self.show(ctx);
        crate::data::catch_up_position(ctx.ui);
        ctx.focus_item(PLAY);
    }

    fn leave(&mut self, ctx: &mut Ctx) {
        if std::mem::take(&mut self.own_song) {
            crate::data::show_now_playing(ctx.ui, None, None);
        }
        self.source = Source::Nothing;
    }

    fn select(&mut self, ctx: &mut Ctx, item: &str) {
        Self::wake(ctx);
        match item {
            WAKE => ctx.focus_item(PLAY),
            PLAY => self.play_pause(ctx),
            NEXT => ctx.send(UiMessage::Media(MediaRequest::Next)),
            PREVIOUS => ctx.send(UiMessage::Media(MediaRequest::Previous)),
            HEART => self.keep(ctx),
            VISUALISER => ctx.open(visualiser::ID, ""),
            _ => {}
        }
    }

    fn arrow(&mut self, ctx: &mut Ctx, from: &str, _action: Action) -> Option<String> {
        // The first arrow after a calm while only brings the buttons back.
        let woke = Self::wake(ctx);
        if !woke && from != WAKE {
            return None;
        }
        // The buttons are not on screen yet: the focus goes there after.
        ctx.focus_item(PLAY);
        Some(from.to_string())
    }

    fn action(&mut self, ctx: &mut Ctx, action: Action) {
        Self::wake(ctx);
        let media = match action {
            Action::PlayPause => {
                self.play_pause(ctx);
                None
            }
            Action::Stop => Some(MediaRequest::Stop),
            Action::FastForward => Some(MediaRequest::Next),
            Action::Rewind => Some(MediaRequest::Previous),
            _ => None,
        };
        if let Some(media) = media.filter(|_| self.source == Source::Session) {
            ctx.send(UiMessage::Media(media));
        }
    }

    fn menu(&mut self, ctx: &mut Ctx, _focused: &str) {
        Self::wake(ctx);
    }

    fn message(&mut self, ctx: &mut Ctx, message: &DaemonMessage) {
        if matches!(message, DaemonMessage::NowPlaying { .. } | DaemonMessage::Radio { .. }) && ctx.is_shown() {
            self.show(ctx);
        }
    }
}
