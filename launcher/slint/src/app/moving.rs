//! The moving background behind the home screens (plan amendment "One
//! moving-background layer"): each home screen's setting `background` picks
//! its own picture (nothing moves), rain, a visualizer (Dream, Canyon), or
//! the vibing cat (our logo's cat nodding to the beat in pixel sunglasses).
//! ui/core/moving/layer.slint draws it; this side says what it is and
//! whether it may move, and draws a visualizer's pictures.
//!
//! - It moves only on the home screen while no app is in front, never in Lite
//!   mode or with movement off; the layer itself stops after five minutes
//!   without a key (`wake`).
//! - A visualizer's scene (or the cat's nod) exists only while it may move:
//!   it is made when the home screen shows, dropped when anything else does,
//!   and the daemon listens to what plays only for as long.

use std::cell::RefCell;
use std::rc::Rc;

use launcher_core::levels::Levels;
use launcher_core::protocol::{UiMessage, VisualiserRequest};
use slint::ComponentHandle;

use super::App;
use crate::screens::visualiser::scene::{Painted, Scene};
use crate::{MovingState, ScreensaverState};

/// The home screens' setting (shell.json `options`).
pub const OPTION: &str = "background";
pub const PICTURE: &str = "picture";
/// The home screens' screensaver setting: "off", "logo-<minutes>" or
/// "bunchie-<minutes>".
pub const SAVER: &str = "screensaver";

/// What bounces on the screensaver's card.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Bouncer {
    Logo,
    Bunchie,
}

/// Minutes without a key before the screensaver starts (0: never), and what
/// bounces then.
fn saver_choice(choice: &str) -> (i32, Bouncer) {
    let (who, minutes) = choice.split_once('-').unwrap_or_default();
    let who = match who {
        "logo" => Bouncer::Logo,
        "bunchie" => Bouncer::Bunchie,
        _ => return (0, Bouncer::Logo),
    };
    (minutes.parse().unwrap_or(0), who)
}

/// What moves now, if anything.
#[derive(Default)]
pub struct Moving {
    /// The kind shown, and whether it may move (`None` before the first look).
    said: Option<(String, bool)>,
    /// What is drawn while it moves.
    drawn: Option<Drawn>,
}

enum Drawn {
    Scene(Rc<RefCell<Scene>>),
    Cat(Rc<RefCell<Nod>>),
}

/// A nod a beat when nothing plays slowly.
const SLOW_NOD: f32 = 1.1;
/// No levels for this long: nothing plays.
const QUIET: f32 = 2.0;

/// The cat's head: down on every beat, up between them; slowly by itself
/// when nothing plays.
#[derive(Debug)]
pub struct Nod {
    /// 0..1 through one nod; 0.5 is the lowest.
    phase: f32,
    /// Seconds a nod takes: the time between the last beats.
    period: f32,
    clock: f32,
    beat: f32,
    last_beat: f32,
    heard_at: f32,
}

impl Default for Nod {
    fn default() -> Nod {
        Nod { phase: 0.0, period: SLOW_NOD, clock: 0.0, beat: 0.0, last_beat: f32::MIN, heard_at: f32::MIN }
    }
}

impl Nod {
    pub fn hear(&mut self, levels: &Levels) {
        if levels.beat > self.beat + 0.3 {
            let gap = self.clock - self.last_beat;
            if (0.25..1.5).contains(&gap) {
                self.period = 0.5 * self.period + 0.5 * gap;
            }
            self.last_beat = self.clock;
            // The head is nearly down on the beat.
            self.phase = 0.4;
        }
        self.beat = levels.beat;
        self.heard_at = self.clock;
    }

    pub fn advance(&mut self, seconds: f32) {
        let dt = seconds.clamp(0.0, 0.1);
        self.clock += dt;
        if self.clock - self.heard_at > QUIET {
            self.period = SLOW_NOD;
        }
        self.phase = (self.phase + dt / self.period).fract();
    }

    /// 0 up, 1 down.
    pub fn down(&self) -> f32 {
        (self.phase * std::f32::consts::PI).sin().powi(2)
    }
}

/// The cat.
pub const CAT: &str = "cat";

/// Which visualizer a kind paints, if it is one.
fn painted(kind: &str) -> Option<Painted> {
    match kind {
        "dream" => Some(Painted::Dream),
        "canyon" => Some(Painted::Canyon),
        _ => None,
    }
}

impl App {
    /// The setting of the home screen in use.
    fn moving_kind(&self) -> String {
        let kind = self.shared.shell_option(&self.shared.home, OPTION);
        if kind.is_empty() { PICTURE.to_string() } else { kind }
    }

    /// Looks again at what should move behind the home screen; does nothing
    /// when that did not change.
    pub(super) fn refresh_moving(&mut self) {
        let kind = self.moving_kind();
        let display = self.shared.display;
        let home = self.current_screen() == self.home_screen();
        let shown = home && self.visible && !display.lite && !display.reduce_motion;
        let saver = self.ui.global::<ScreensaverState>();
        let (minutes, bouncer) = saver_choice(&self.shared.shell_option(&self.shared.home, SAVER));
        saver.set_minutes(minutes);
        saver.set_bunchie(bouncer == Bouncer::Bunchie);
        saver.set_allowed(home && self.visible);
        let now = (kind.clone(), shown);
        if self.moving.said.as_ref() == Some(&now) {
            return;
        }
        self.moving.said = Some(now);
        let state = self.ui.global::<MovingState>();
        state.set_kind(kind.as_str().into());
        state.set_shown(shown);
        match painted(&kind) {
            Some(style) if shown => self.start_scene(style),
            None if shown && kind == CAT => self.start_cat(),
            _ => self.stop_moving(),
        }
    }

    fn start_cat(&mut self) {
        if matches!(self.moving.drawn, Some(Drawn::Cat(_))) {
            return;
        }
        self.stop_moving();
        let nod = Rc::new(RefCell::new(Nod::default()));
        let (weak, drawn, last) = (self.ui.as_weak(), nod.clone(), RefCell::new(None::<i64>));
        self.ui.global::<MovingState>().on_tick(move |now| {
            let before = last.replace(Some(now));
            let Some(ui) = weak.upgrade() else { return };
            let mut nod = drawn.borrow_mut();
            nod.advance((now - before.unwrap_or(now)).max(0) as f32 / 1000.0);
            ui.global::<MovingState>().set_nod(nod.down());
        });
        self.moving.drawn = Some(Drawn::Cat(nod));
        self.send(UiMessage::Visualiser(VisualiserRequest::Listen { on: true }));
    }

    fn start_scene(&mut self, style: Painted) {
        if let Some(Drawn::Scene(scene)) = &self.moving.drawn {
            scene.borrow_mut().painted = style;
            return;
        }
        self.stop_moving();
        let mut scene = Scene::new(self.shared.display.lite, self.shared.offline);
        scene.painted = style;
        // Opens with a picture, not with darkness.
        scene.settle_land();
        scene.advance(1.0 / 60.0);
        let scene = Rc::new(RefCell::new(scene));
        let (weak, drawn, last) = (self.ui.as_weak(), scene.clone(), RefCell::new(None::<i64>));
        let state = self.ui.global::<MovingState>();
        state.on_tick(move |now| {
            let before = last.replace(Some(now));
            let Some(ui) = weak.upgrade() else { return };
            let seconds = (now - before.unwrap_or(now)).max(0) as f32 / 1000.0;
            let mut scene = drawn.borrow_mut();
            scene.size = crate::screens::visualiser::pixels_of(&ui);
            scene.advance(seconds);
            ui.global::<MovingState>().set_frame(scene.show().land);
        });
        state.set_frame(scene.borrow().show().land);
        self.moving.drawn = Some(Drawn::Scene(scene));
        self.send(UiMessage::Visualiser(VisualiserRequest::Listen { on: true }));
    }

    fn stop_moving(&mut self) {
        if self.moving.drawn.take().is_none() {
            return;
        }
        let state = self.ui.global::<MovingState>();
        state.on_tick(|_| {});
        state.set_frame(slint::Image::default());
        state.set_nod(0.0);
        // The visualizer's screen listens for itself.
        if self.current_screen() != crate::screens::visualiser::ID {
            self.send(UiMessage::Visualiser(VisualiserRequest::Listen { on: false }));
        }
    }

    /// Levels from the daemon, for a visualizer behind the home screen.
    pub(super) fn moving_heard(&self, levels: Levels) {
        match &self.moving.drawn {
            Some(Drawn::Scene(scene)) => scene.borrow_mut().hear(levels),
            Some(Drawn::Cat(nod)) => nod.borrow_mut().hear(&levels),
            None => {}
        }
    }

    /// A key: the layer moves again and its five minutes start over, and
    /// the screensaver's minutes too. True when the key ended the
    /// screensaver: then it does nothing else.
    pub(super) fn wake_moving(&self) -> bool {
        let saver = self.ui.global::<ScreensaverState>();
        let ended = saver.get_active();
        saver.set_active(false);
        saver.set_wake(saver.get_wake().wrapping_add(1));
        let state = self.ui.global::<MovingState>();
        state.set_wake(state.get_wake().wrapping_add(1));
        ended
    }

    /// What the layer is told now: its kind and whether it may move.
    pub fn moving_now(&self) -> (String, bool, bool) {
        let state = self.ui.global::<MovingState>();
        (state.get_kind().to_string(), state.get_shown(), self.moving.drawn.is_some())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn screensaver_choices() {
        assert_eq!(saver_choice("off"), (0, Bouncer::Logo));
        assert_eq!(saver_choice("logo-5"), (5, Bouncer::Logo));
        assert_eq!(saver_choice("bunchie-10"), (10, Bouncer::Bunchie));
        assert_eq!(saver_choice("bunchie-"), (0, Bouncer::Bunchie));
        assert_eq!(saver_choice("cat-5"), (0, Bouncer::Logo));
        assert_eq!(saver_choice(""), (0, Bouncer::Logo));
    }

    #[test]
    fn only_the_visualizers_are_painted() {
        assert_eq!(painted("dream"), Some(Painted::Dream));
        assert_eq!(painted("canyon"), Some(Painted::Canyon));
        assert_eq!(painted("rain"), None);
        assert_eq!(painted(PICTURE), None);
        assert_eq!(painted(CAT), None);
    }

    fn beat(beat: f32) -> Levels {
        Levels { beat, ..Levels::default() }
    }

    #[test]
    fn the_cat_nods_on_the_beat_and_slowly_alone() {
        let mut nod = Nod::default();
        // Alone: one slow nod, down and up again.
        let mut lowest: f32 = 0.0;
        for _ in 0..33 {
            nod.advance(1.0 / 30.0);
            lowest = lowest.max(nod.down());
        }
        assert!(lowest > 0.95, "a whole nod by itself");
        // Beats half a second apart: the nod takes their time.
        for _ in 0..8 {
            nod.hear(&beat(1.0));
            assert!(nod.down() > 0.85, "the head is down on the beat");
            for _ in 0..15 {
                nod.advance(1.0 / 30.0);
                nod.hear(&beat(0.2));
            }
        }
        assert!((nod.period - 0.5).abs() < 0.05, "{}", nod.period);
        // Quiet again: slow.
        for _ in 0..90 {
            nod.advance(1.0 / 30.0);
        }
        assert_eq!(nod.period, SLOW_NOD);
    }
}
