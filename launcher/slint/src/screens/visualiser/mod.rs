//! The visualizer: music as a moving picture over the whole screen, as the
//! classic media centres had it. Opened from what plays on a home screen and
//! from Music. Dream and Canyon can also move behind a home screen
//! (src/app/moving.rs), from the same scene.
//!
//! - The levels come from the daemon, which listens to what the PC plays only
//!   while this screen is open (`visualiser {action: listen}`), or from a film
//!   or a test through the same message. Without them (it cannot listen, or
//!   nothing is heard from it) the picture moves calmly by itself and has no
//!   beat: it never pretends to follow the music.
//! - `scene.rs` turns levels into places and sizes; the Slint timer of
//!   ui/screens/visualiser asks for the next moment. Nothing of it exists
//!   while the screen is closed.
//! - The style is the home screen's own setting `visualiser` (shell.json, its
//!   default first), so each home screen opens with one that suits it and the
//!   person's choice is kept. "off" takes the buttons to it away.
//!
//! Views: "" (the style of the home screen) and, for the tests and pictures,
//! the name of a style, which is not kept.

mod canyon;
mod dream;
pub mod scene;

use std::cell::RefCell;
use std::rc::Rc;

use launcher_core::levels::Levels;
use launcher_core::protocol::{
    Action, DaemonMessage, MediaRequest, RadioRequest, UiMessage, VisualiserReply, VisualiserRequest,
};
use slint::{ComponentHandle, Image, Rgba8Pixel, SharedPixelBuffer};

use super::{Ctx, Screen, Shared, now_playing};
use crate::{NowPlaying, Tokens, VisualiserState};
use scene::Scene;

pub const VIEWS: &[&str] = &["", "bars", "rings", "canyon", "dream"];
/// The one item: pause and play.
pub const PLAY: &str = "visualiser-play";
pub const ID: &str = "visualiser";
/// The shell setting that keeps the style (shell.json `options`).
pub const OPTION: &str = "visualiser";
const OFF: &str = "off";
/// The styles and their names, in the order Down goes through them.
pub const STYLES: [(&str, &str); 5] =
    [("canyon", "Canyon"), ("dream", "Dream"), ("lights", "Lights"), ("bars", "Bars"), ("rings", "Rings")];
const CANYON: &str = "canyon";
const DREAM: &str = "dream";
/// How fast the picture moves; Left and Right go through them.
const SPEEDS: [(f32, &str); 7] =
    [(0.25, "¼×"), (0.5, "½×"), (1.0, "1×"), (1.5, "1½×"), (2.0, "2×"), (3.0, "3×"), (5.0, "5×")];
const USUAL: usize = 2;
/// Canyon's colors and Dream's; Menu goes through them.
const COLORS: [&str; canyon::MOODS + 1] =
    ["Colors change", "Lava", "Ice", "Gold", "Dunes", "Violet", "Jade", "Meadow", "Ocean"];
const DREAM_COLORS: [&str; dream::MOODS + 1] = ["Colors change", "Aurora", "Ember", "Orchid", "Lagoon", "Candy"];

/// The colors the style has, if it has any to choose.
fn colors_of(style: &str) -> &'static [&'static str] {
    match style {
        CANYON => &COLORS,
        DREAM => &DREAM_COLORS,
        _ => &[],
    }
}

/// The style painted in Rust, if it is one.
fn painted(style: &str) -> scene::Painted {
    match style {
        CANYON => scene::Painted::Canyon,
        DREAM => scene::Painted::Dream,
        _ => scene::Painted::None,
    }
}

/// The cover as drawn: its side in pixels, and the tokens' size of it in rem.
const COVER: u32 = 480;
const COVER_REM: f32 = 13.0;

pub fn make() -> Box<dyn Screen> {
    Box::new(Visualiser::default())
}

/// Does the home screen in use offer the visualizer?
pub fn is_on(shared: &Shared) -> bool {
    shared.shell_option(&shared.home, OPTION) != OFF
}

/// `style`, or `by` places further round the list.
fn turned(style: &str, by: i32) -> &'static str {
    let at = STYLES.iter().position(|(id, _)| *id == style).unwrap_or(0) as i32;
    STYLES[(at + by).rem_euclid(STYLES.len() as i32) as usize].0
}

/// What pause and play act on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Source {
    #[default]
    Nothing,
    /// Another player's media session (our own mpv has one too).
    Session,
    /// The radio, where its mpv has no media session.
    Radio,
    /// The made-up song of offline mode.
    Sample,
}

#[derive(Default)]
struct Visualiser {
    style: String,
    /// Steps from the usual speed.
    speed: i32,
    /// Place in `COLORS`.
    colors: usize,
    /// The style differs from the one that is kept.
    changed: bool,
    /// The picture now; `None` while the screen is closed.
    scene: Option<Rc<RefCell<Scene>>>,
    source: Source,
    playing: bool,
    /// The made-up song was put up by this screen, which takes it away again.
    own_song: bool,
    /// The station that plays, to start it again after a pause.
    station: Option<launcher_core::protocol::Station>,
}

impl Visualiser {
    /// The song line again, for a while.
    fn stir(ctx: &Ctx) {
        let state = ctx.ui.global::<VisualiserState>();
        state.set_idle(0);
        state.set_line(true);
    }

    fn set_style(&mut self, ctx: &Ctx, style: &str) {
        let (id, name) = STYLES.iter().find(|(id, _)| *id == style).unwrap_or(&STYLES[0]);
        if self.style != *id {
            // Each picture has its own colors: a new one starts with them all.
            self.colors = 0;
        }
        self.style = (*id).to_string();
        let state = ctx.ui.global::<VisualiserState>();
        state.set_style((*id).into());
        state.set_style_name((*name).into());
        self.show_choices(ctx);
    }

    /// The style, the speed and the colors, to the picture and the line.
    fn show_choices(&self, ctx: &Ctx) {
        let state = ctx.ui.global::<VisualiserState>();
        let (speed, name) = SPEEDS[(USUAL as i32 + self.speed) as usize];
        state.set_speed_name(name.into());
        let colors = colors_of(&self.style);
        state.set_colors_name(colors.get(self.colors).copied().unwrap_or_default().into());
        if let Some(scene) = &self.scene {
            let mut scene = scene.borrow_mut();
            scene.speed = speed;
            scene.painted = painted(&self.style);
            scene.set_colors(self.colors.checked_sub(1));
            state.set_scene(scene.show());
        }
    }

    /// The person's choice, kept for this home screen (its other settings
    /// stay as they are).
    fn keep_style(&mut self, ctx: &mut Ctx) {
        if !std::mem::take(&mut self.changed) {
            return;
        }
        let shell = ctx.shared.home.clone();
        let mut options = ctx.shared.shell_options.get(&shell).cloned().unwrap_or_default();
        options.insert(OPTION.into(), self.style.clone());
        ctx.send(UiMessage::ShellSettings { shell, options });
    }

    /// What plays, under the picture.
    fn show_song(&mut self, ctx: &Ctx) {
        let state = ctx.ui.global::<VisualiserState>();
        let shown = ctx.ui.global::<NowPlaying>();
        if ctx.shared.station.is_some() {
            self.station.clone_from(&ctx.shared.station);
        }
        let sample = ctx.shared.offline && ctx.shared.now_playing.is_none() && ctx.shared.station.is_none();
        if sample && !shown.get_shown() {
            self.own_song = true;
            crate::data::show_now_playing(ctx.ui, now_playing::sample(now_playing::VIEWS[0]).as_ref(), None);
        }
        let (title, artist) = if sample {
            self.source = Source::Sample;
            self.playing = true;
            (shown.get_title(), shown.get_artist())
        } else if shown.get_shown() {
            self.source = Source::Session;
            self.playing = shown.get_playing();
            let artist = shown.get_artist();
            (shown.get_title(), if artist.is_empty() { shown.get_source() } else { artist })
        } else if let Some(station) = &self.station {
            self.source = Source::Radio;
            self.playing = ctx.shared.station.is_some();
            (station.name.as_str().into(), super::music::station_detail(station).into())
        } else {
            self.source = Source::Nothing;
            self.playing = false;
            ("Nothing is playing".into(), "Start some music, then come back.".into())
        };
        state.set_spoken(if artist.is_empty() { title.clone() } else { slint::format!("{title}, {artist}") });
        state.set_title(title);
        state.set_artist(artist);
        state.set_can_play(self.source != Source::Nothing);
        state.set_timed(matches!(self.source, Source::Session | Source::Sample) && shown.get_progress() >= 0.0);
        let cover = shown.get_has_art().then(|| shown.get_art()).and_then(|art| pixels(&art));
        state.set_has_cover(cover.is_some());
        let radius = ctx.ui.global::<Tokens>().get_skin_radius_tile() / COVER_REM;
        state.set_cover(cover.as_ref().map(|c| cut(c, radius)).unwrap_or_default());
        state.set_cover_round(cover.as_ref().map(|c| cut(c, 0.5)).unwrap_or_default());
        self.show_playing(ctx);
    }

    fn show_playing(&self, ctx: &Ctx) {
        ctx.ui.global::<VisualiserState>().set_playing(self.playing);
        if let Some(scene) = &self.scene {
            scene.borrow_mut().sample = ctx.shared.offline && self.playing;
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
        // Shown at once; the player's own word follows.
        self.playing = !self.playing;
        self.show_playing(ctx);
    }

    fn turn(&mut self, ctx: &Ctx, by: i32) {
        self.set_style(ctx, turned(&self.style, by));
        self.changed = true;
    }

    fn faster(&mut self, ctx: &Ctx, by: i32) {
        self.speed = (self.speed + by).clamp(-(USUAL as i32), (SPEEDS.len() - 1 - USUAL) as i32);
        self.show_choices(ctx);
    }

    /// Starts the picture: its clock is the animation clock, so a film that
    /// steps the clock steps the picture.
    fn start(&mut self, ctx: &mut Ctx) {
        let state = ctx.ui.global::<VisualiserState>();
        let display = ctx.shared.display;
        let mut scene = if display.reduce_motion {
            Scene::still()
        } else {
            let mut scene = Scene::new(display.lite, ctx.shared.offline);
            // Opens with a picture, not with darkness.
            scene.settle_land();
            scene.advance(1.0 / 60.0);
            scene
        };
        state.set_moves(!display.reduce_motion);
        scene.size = pixels_of(ctx.ui);
        let scene = Rc::new(RefCell::new(scene));
        let (weak, drawn, last) = (ctx.ui.as_weak(), scene.clone(), RefCell::new(None::<i64>));
        state.on_tick(move |now| {
            let before = last.replace(Some(now));
            let Some(ui) = weak.upgrade() else { return };
            let seconds = (now - before.unwrap_or(now)).max(0) as f32 / 1000.0;
            let mut scene = drawn.borrow_mut();
            scene.advance(seconds);
            scene.size = pixels_of(&ui);
            ui.global::<VisualiserState>().set_scene(scene.show());
        });
        self.scene = Some(scene);
        self.show_choices(ctx);
        if !display.reduce_motion {
            ctx.send(UiMessage::Visualiser(VisualiserRequest::Listen { on: true }));
        }
    }
}

impl Screen for Visualiser {
    fn enter(&mut self, ctx: &mut Ctx, view: &str) {
        let kept = ctx.shared.shell_option(&ctx.shared.home, OPTION);
        self.changed = false;
        self.station = None;
        self.set_style(ctx, if view.is_empty() { &kept } else { view });
        self.start(ctx);
        self.show_song(ctx);
        crate::data::catch_up_position(ctx.ui);
        Self::stir(ctx);
    }

    fn leave(&mut self, ctx: &mut Ctx) {
        self.keep_style(ctx);
        if self.scene.take().is_some() {
            ctx.ui.global::<VisualiserState>().on_tick(|_| {});
            ctx.send(UiMessage::Visualiser(VisualiserRequest::Listen { on: false }));
        }
        if std::mem::take(&mut self.own_song) {
            crate::data::show_now_playing(ctx.ui, None, None);
        }
        self.source = Source::Nothing;
    }

    fn select(&mut self, ctx: &mut Ctx, item: &str) {
        if item == PLAY {
            self.play_pause(ctx);
            Self::stir(ctx);
        }
    }

    fn arrow(&mut self, ctx: &mut Ctx, from: &str, action: Action) -> Option<String> {
        match action {
            Action::Up => self.turn(ctx, -1),
            Action::Down => self.turn(ctx, 1),
            Action::Left => self.faster(ctx, -1),
            Action::Right => self.faster(ctx, 1),
            _ => {}
        }
        Self::stir(ctx);
        Some(from.to_string())
    }

    fn action(&mut self, ctx: &mut Ctx, action: Action) {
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
        Self::stir(ctx);
    }

    fn menu(&mut self, ctx: &mut Ctx, _focused: &str) {
        let colors = colors_of(&self.style).len();
        if colors > 0 {
            self.colors = (self.colors + 1) % colors;
            self.show_choices(ctx);
        }
        Self::stir(ctx);
    }

    fn message(&mut self, ctx: &mut Ctx, message: &DaemonMessage) {
        let Some(scene) = self.scene.clone() else { return };
        match message {
            DaemonMessage::Visualiser { reply: VisualiserReply::Levels { levels } } => {
                if !ctx.shared.display.reduce_motion {
                    scene.borrow_mut().hear(Levels::from(levels));
                }
            }
            DaemonMessage::NowPlaying { .. } | DaemonMessage::Radio { .. } => {
                let before = ctx.ui.global::<VisualiserState>().get_title();
                self.show_song(ctx);
                // A new song says its name.
                if ctx.ui.global::<VisualiserState>().get_title() != before {
                    Self::stir(ctx);
                }
            }
            // A daemon that started again does not listen yet.
            DaemonMessage::State { .. } if !ctx.shared.offline && !ctx.shared.display.reduce_motion => {
                ctx.send(UiMessage::Visualiser(VisualiserRequest::Listen { on: true }));
            }
            DaemonMessage::Display { .. } => self.start(ctx),
            _ => {}
        }
    }
}

/// The window in pixels.
pub fn pixels_of(ui: &crate::AppWindow) -> (u32, u32) {
    let size = ui.window().size();
    (size.width, size.height)
}

/// A picture's pixels, its middle cut to a square; `None` when it has none
/// to give (a drawn one).
fn pixels(art: &Image) -> Option<SharedPixelBuffer<Rgba8Pixel>> {
    let all = art.to_rgba8()?;
    let (w, h) = (all.width(), all.height());
    let side = w.min(h);
    if side == 0 {
        return None;
    }
    let (left, top) = ((w - side) / 2, (h - side) / 2);
    let from = all.as_slice();
    let mut square = SharedPixelBuffer::<Rgba8Pixel>::new(COVER, COVER);
    let place = |i: u32| (i * side / COVER, ((i + 1) * side).div_ceil(COVER));
    for (i, out) in square.make_mut_slice().iter_mut().enumerate() {
        let i = i as u32;
        let ((x0, x1), (y0, y1)) = (place(i % COVER), place(i / COVER));
        let (mut sum, mut n) = ([0_u32; 3], 0);
        for y in y0..y1 {
            for x in x0..x1 {
                let p = from[((top + y) * w + left + x) as usize];
                sum[0] += u32::from(p.r);
                sum[1] += u32::from(p.g);
                sum[2] += u32::from(p.b);
                n += 1;
            }
        }
        let mean = |v: u32| (v / n.max(1)) as u8;
        *out = Rgba8Pixel { r: mean(sum[0]), g: mean(sum[1]), b: mean(sum[2]), a: 255 };
    }
    Some(square)
}

/// The square with round corners (`radius` as a share of its side; 0.5 = a
/// circle), smooth at the edge.
fn cut(square: &SharedPixelBuffer<Rgba8Pixel>, radius: f32) -> Image {
    let mut square = square.clone();
    let n = COVER as f32;
    let r = radius.clamp(0.0, 0.5) * n;
    for (i, p) in square.make_mut_slice().iter_mut().enumerate() {
        let (x, y) = ((i as u32 % COVER) as f32 + 0.5, (i as u32 / COVER) as f32 + 0.5);
        let past = |v: f32| (r - v).max(v - (n - r)).max(0.0);
        let inside = (r - past(x).hypot(past(y)) + 0.5).clamp(0.0, 1.0);
        if r > 0.0 {
            p.a = (inside * 255.0).round() as u8;
        }
    }
    Image::from_rgba8(square)
}

/// Levels as the daemon says them: what a film or a test hands to
/// `App::receive`, once for each drawn frame.
pub fn levels_message(levels: &Levels) -> DaemonMessage {
    DaemonMessage::Visualiser { reply: VisualiserReply::Levels { levels: levels.into() } }
}

/// A new picture every `ms` of the animation clock (a film at 60 frames a
/// second: 16, so each of its steps draws one); 0 for the usual.
pub fn set_frame_ms(ui: &crate::AppWindow, ms: i32) {
    ui.global::<VisualiserState>().set_frame_ms(ms);
}

/// The mouse on the style's and the speed's arrows acts as the keys do.
pub fn wire(ui: &crate::AppWindow, act: impl Fn(Action) + Clone + 'static) {
    let state = ui.global::<VisualiserState>();
    let turn = act.clone();
    state.on_turn(move |by| turn(if by < 0 { Action::Up } else { Action::Down }));
    state.on_speed(move |by| act(if by < 0 { Action::Left } else { Action::Right }));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn styles_go_round() {
        assert_eq!(turned("lights", 1), "bars");
        assert_eq!(turned("canyon", 1), "dream");
        assert_eq!(turned("dream", 1), "lights");
        assert_eq!(turned("canyon", -1), "rings");
        assert_eq!(turned("rings", 1), "canyon");
        assert_eq!(turned("nonsense", 1), "dream");
    }

    #[test]
    fn every_home_screen_names_its_style_first_and_may_have_none() {
        for home in super::super::REGISTRY.iter().filter(|d| d.home) {
            let info = launcher_core::theme::find_shell(home.id).expect("a shell");
            let option = info.options.iter().find(|o| o.id == OPTION);
            let Some(option) = option else { panic!("{} has no visualizer setting", home.id) };
            let choices: Vec<&str> = option.choices.iter().map(|c| c.0.as_str()).collect();
            assert_eq!(choices.len(), STYLES.len() + 1, "{}", home.id);
            assert!(STYLES.iter().any(|(id, _)| *id == choices[0]), "{}", home.id);
            assert!(STYLES.iter().all(|(id, _)| choices.contains(id)) && choices.contains(&OFF), "{}", home.id);
        }
    }
}
