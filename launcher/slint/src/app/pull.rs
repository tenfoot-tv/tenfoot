//! A finger on the screen, told by the page (launcher/web): what is under it
//! follows it, and a flick glides on (the page keeps the time). The focus
//! stays where it is; the next key brings it back into view.

use super::App;
use crate::Focus;
use crate::core::pull::{Axis, Pull, under};
use crate::core::walk;
use slint::ComponentHandle;

/// The page of a system screen: the core scrolls it (`Focus.scroll-y`).
const SCROLL: &str = "scroll";

impl App {
    /// What points now: a finger, whose place is no hover, or a mouse.
    pub fn touched(&mut self, finger: bool) {
        self.touching = finger;
        self.pull_end();
    }

    /// The finger at `x`, `y` starts to go along `axis`. False when nothing
    /// there slides that way.
    pub fn pull_start(&mut self, axis: Axis, x: f32, y: f32) -> bool {
        self.set_resting(false);
        if self.wake_moving() || self.opening() || self.keyboard.is_open() {
            return true;
        }
        if self.picking() {
            return false;
        }
        let Some(pull) = under(walk::pulls(&self.ui), axis, x, y) else { return false };
        self.ui.global::<Focus>().set_pulling(true);
        self.pull = Some(pull);
        true
    }

    /// The finger, or the glide after it, goes on. False at the end.
    pub fn pull_by(&mut self, way: f32) -> bool {
        let Some(pull) = &mut self.pull else { return false };
        let moved = pull.by(way);
        if moved {
            put(&self.ui.global::<Focus>(), pull);
        }
        moved
    }

    /// It rests: the items are looked at again where they are now.
    pub fn pull_end(&mut self) {
        if self.pull.take().is_some() {
            let focus = self.ui.global::<Focus>();
            focus.set_pulling(false);
            focus.set_pull_key("".into());
            self.refresh_focus(false);
        }
    }
}

/// What a screen reader is told in the browser, which has only a picture.
#[derive(serde::Serialize)]
pub struct Told {
    pub focused: String,
    pub items: Vec<walk::Said>,
}

impl App {
    pub fn told(&self) -> Told {
        Told { focused: self.ui.global::<Focus>().get_focused().into(), items: walk::said(&self.ui) }
    }
}

fn put(focus: &Focus, pull: &Pull) {
    if pull.key == SCROLL {
        focus.set_scroll_y(pull.at);
    } else {
        focus.set_pull_to(pull.at);
        focus.set_pull_key(pull.key.as_str().into());
    }
}
