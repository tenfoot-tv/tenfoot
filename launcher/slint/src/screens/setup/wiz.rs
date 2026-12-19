//! What a step sees while it runs (React's `useWizard()`): the progress, the
//! requests to the daemon, timers, and what to do next. Everything a step
//! asks for happens after it returns (`Setup::after`).
//!
//! Long-running requests (the system check, installs, self-tests) never
//! block the UI thread: a request is a message to the daemon, and its answer
//! comes back later as `setupReply`. In offline mode (`--sample`, tests,
//! screenshots) the answers come from `mock.rs`, on a timer, the same way.

use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::rc::Rc;
use std::time::Duration;

use launcher_core::protocol::{DaemonMessage, SetupEvent, SetupRequest, UiMessage};
use serde::Serialize;
use serde_json::Value;
use slint::{ComponentHandle, ModelRc, SharedString, VecModel};

use super::mock::{Mock, Out};
use super::progress::Progress;
use crate::Focus;
use crate::screens::Ctx;

/// The setupReply id that only says "something is waiting in the queue".
pub const TICK: u64 = u64::MAX;

/// What the wizard's own timers and the offline answers leave for the run loop.
#[derive(Clone, Debug)]
pub enum Local {
    Reply {
        id: u64,
        result: Result<Value, String>,
    },
    Timeout(u64),
    Event(SetupEvent),
    /// A step's own timer: (step generation, the step's tag).
    Timer {
        generation: u64,
        tag: u64,
    },
    MouseMoved,
}

pub type Queue = Rc<RefCell<VecDeque<Local>>>;

/// A request on its way: what was asked, and by which step (0 = the wizard).
pub struct Pending {
    pub request: SetupRequest,
    pub generation: u64,
}

/// The wizard's link to the outside, kept between calls.
#[derive(Default)]
pub struct Io {
    pub pending: HashMap<u64, Pending>,
    pub queue: Queue,
    pub offline: bool,
    pub mock: Mock,
    /// Bumped whenever a step starts: answers for an older step are dropped.
    pub generation: u64,
}

/// Where the wizard goes after this call.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Nav {
    /// Mark the step ("done" or "skipped") and go on.
    Finish(&'static str),
    /// The step before.
    Back,
    /// Setup is finished.
    Complete,
}

pub struct Wiz<'a, 'b> {
    pub ctx: &'a mut Ctx<'b>,
    pub progress: &'a mut Progress,
    pub io: &'a mut Io,
    pub dirty: bool,
    pub nav: Option<Nav>,
    pub focus: Option<String>,
    /// The step's generation (its timers carry it).
    pub generation: u64,
}

/// How long to wait for an answer before calling it a failure (api.ts).
/// The answer a request gets when the daemon did not answer in time.
pub const NO_ANSWER: &str = "Tenfoot’s helper did not answer.";

fn timeout(request: &SetupRequest) -> Duration {
    match request {
        SetupRequest::Install { .. } => Duration::from_secs(15 * 60),
        SetupRequest::SelfTest { .. } => Duration::from_secs(90),
        _ => Duration::from_secs(30),
    }
}

/// Wakes the run loop: the core hands every daemon message to every screen.
fn tick() {
    crate::app::deliver(DaemonMessage::SetupReply { id: TICK, ok: true, result: None, message: None });
}

/// Puts `local` in the queue after `delay` (on the UI thread).
pub fn later(queue: &Queue, delay: Duration, local: Local) {
    let queue = queue.clone();
    slint::Timer::single_shot(delay, move || {
        queue.borrow_mut().push_back(local);
        tick();
    });
}

/// Delivers a daemon message after `delay`, as if it came down the pipe (offline mode).
pub fn deliver_later(delay: Duration, message: DaemonMessage) {
    slint::Timer::single_shot(delay, move || crate::app::deliver(message));
}

impl Wiz<'_, '_> {
    /// Sends a setup request; the answer comes to the step's `reply`.
    pub fn request(&mut self, request: SetupRequest) -> u64 {
        let generation = self.generation;
        self.request_as(request, generation)
    }

    /// A request for the wizard itself (loading and saving the progress).
    pub fn request_as(&mut self, request: SetupRequest, generation: u64) -> u64 {
        let id = self.ctx.setup(request.clone());
        later(&self.io.queue, timeout(&request), Local::Timeout(id));
        if self.io.offline {
            let outs = self.io.mock.answer(id, &request);
            self.schedule(outs);
        }
        self.io.pending.insert(id, Pending { request, generation });
        id
    }

    /// Any other message to the daemon (`saveApp`, `launch`, `autolaunch`).
    pub fn send(&mut self, message: UiMessage) {
        if self.io.offline {
            let outs = self.io.mock.on_send(&message);
            self.schedule(outs);
        }
        self.ctx.send(message);
    }

    fn schedule(&self, outs: Vec<(Duration, Out)>) {
        for (delay, out) in outs {
            match out {
                Out::Local(local) => later(&self.io.queue, delay, local),
                Out::Daemon(message) => deliver_later(delay, message),
            }
        }
    }

    /// A timer for this step; `Step::timer(tag)` runs when it fires (if the
    /// step is still the same).
    pub fn timer(&self, delay: Duration, tag: u64) {
        later(&self.io.queue, delay, Local::Timer { generation: self.generation, tag });
    }

    /// Changes the saved record; it is saved after this call (resumable).
    pub fn update(&mut self, change: impl FnOnce(&mut Progress)) {
        change(self.progress);
        self.dirty = true;
    }

    pub fn finish(&mut self, state: &'static str) {
        self.nav = Some(Nav::Finish(state));
    }

    /// Moves the focus to this item (once the screen shows it).
    pub fn focus(&mut self, id: &str) {
        self.focus = Some(id.to_string());
    }

    /// Takes the focus only from the footer or an item that yields (content
    /// that arrives late), so OK acts on the step and not on "Skip".
    pub fn soft_focus(&mut self, id: &str) {
        let now = self.focused();
        if now.is_empty() || is_footer(&now) || YIELDING.contains(&now.as_str()) {
            self.focus(id);
        }
    }

    pub fn focused(&self) -> String {
        self.ctx.ui.global::<Focus>().get_focused().to_string()
    }
}

/// Items a late list may take the focus from (`yieldFocus` in React).
const YIELDING: [&str; 1] = ["weather-countries"];

/// The footer's buttons: `<step>-next`, `-skip`, `-back`.
pub fn is_footer(id: &str) -> bool {
    id.ends_with("-next") || id.ends_with("-skip") || id.ends_with("-back") || id == "overview-leave"
}

/// A protocol value's name as the JSON has it (`ComponentId::VacuumTube` -> "vacuumTube").
pub fn name_of<T: Serialize>(value: &T) -> String {
    match serde_json::to_value(value) {
        Ok(Value::String(s)) => s,
        _ => String::new(),
    }
}

/// A Slint model from a list.
pub fn model<T: Clone + 'static>(items: Vec<T>) -> ModelRc<T> {
    ModelRc::new(VecModel::from(items))
}

pub fn strings(items: &[String]) -> ModelRc<SharedString> {
    model(items.iter().map(SharedString::from).collect())
}

/// A request's answer as the type the contract gives it.
pub fn parse<T: serde::de::DeserializeOwned>(result: Result<Value, String>) -> Result<T, String> {
    result.and_then(|v| serde_json::from_value(v).map_err(|e| e.to_string()))
}
