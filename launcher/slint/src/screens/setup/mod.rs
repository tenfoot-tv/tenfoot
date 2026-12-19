//! The setup wizard (launcher/ui/src/setup/index.tsx and frame.tsx): eleven
//! steps, each skippable; progress is saved after every step and every
//! answer, so a restart resumes where it stopped. Remote first; mouse and
//! gamepad through the same core. Rule 1: everything outside the screen goes
//! to the daemon as `setup {id, request}` (answered by `setupReply`) or the
//! existing messages (`saveApp`, `launch`, `autolaunch`).
//!
//! Views: every step id, and "overview" (the list of steps, the wizard's
//! home). "" (the start) loads the saved progress and resumes. Back goes to
//! the previous step, unless the step uses it (a sub-list, the second code
//! entry); the list of steps goes back to the step. Home opens the list of
//! steps from anywhere in the wizard, with the focus on its first item (on
//! the list itself it only moves the focus there), as React's `onHome`.
//!
//! Focus ids: the footer's `<step>-next`, `<step>-skip`, `<step>-back`; the
//! list's `overview-continue`, `overview-<step>`, `overview-leave`; each
//! step's own (see steps/).

pub(crate) mod components;
pub(crate) mod mock;
mod progress;
mod starters;
mod steps;
pub(crate) mod wiz;

use std::time::Duration;

use i_slint_backend_testing::ElementHandle;
use launcher_core::protocol::{Action, DaemonMessage, SetupRequest};
use serde_json::Value;
use slint::ComponentHandle;

use super::{Ctx, Screen};
use crate::core::input::digit_of;
use crate::core::navigation::{self, Direction};
use crate::core::walk;
use crate::{SetupChoice, SetupLine, SetupState};
use progress::{DONE, Progress, SKIPPED, STEPS};
use steps::{Show, Step};
use wiz::{Io, Local, Nav, TICK, Wiz, model};

pub const VIEWS: &[&str] = &[
    "welcome",
    "codeAsks",
    "textSize",
    "system",
    "input",
    "weather",
    "apps",
    "signIn",
    "look",
    "startup",
    "finalCheck",
    "overview",
];

/// The core's back handler for the whole wizard (Back never closes it).
const BACK_KEY: &str = "wizard";
/// The list of steps' first item, where Home puts the focus.
const OVERVIEW_FIRST: &str = "overview-continue";
/// A screen for adding your own apps, opened after setup when chosen (not in the rebuild yet).
const ADD_APP_SCREEN: &str = "add-app";

pub fn make() -> Box<dyn Screen> {
    Box::new(Setup::default())
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum View {
    Loading,
    Step,
    Overview,
}

struct Setup {
    progress: Progress,
    view: View,
    step: Option<Box<dyn Step>>,
    io: Io,
    /// The wizard is on screen (between `enter` and `leave`).
    active: bool,
    resumed: bool,
    load_error: bool,
    /// The saved answers did not arrive (no daemon, or no answer in time):
    /// setup waits and asks again, and saves nothing over them.
    load_unanswered: bool,
    /// Gone on without the saved answers ("Continue without earlier
    /// answers"): nothing is saved this visit, so they are never replaced.
    no_save: bool,
    /// Next was there when the step started (it then leaves the focus alone).
    ready_at_start: bool,
    next_shown: bool,
    scroll: f32,
    /// Home while the progress loads: the list of steps opens once it is there.
    overview_after_load: bool,
}

impl Default for Setup {
    fn default() -> Setup {
        Setup {
            progress: Progress::default(),
            view: View::Loading,
            step: None,
            io: Io::default(),
            active: false,
            resumed: false,
            load_error: false,
            load_unanswered: false,
            no_save: false,
            ready_at_start: true,
            next_shown: true,
            scroll: 0.0,
            overview_after_load: false,
        }
    }
}

/// What a call left to do, collected from the `Wiz`.
#[derive(Default)]
struct Outcome {
    dirty: bool,
    nav: Option<Nav>,
    focus: Option<String>,
}

impl Setup {
    /// Runs `f` with the current step and a `Wiz`, then does what it asked.
    fn with_step(&mut self, ctx: &mut Ctx, f: impl FnOnce(&mut dyn Step, &mut Wiz)) {
        let Some(step) = self.step.as_mut() else { return };
        let generation = self.io.generation;
        let mut w = Wiz {
            ctx,
            progress: &mut self.progress,
            io: &mut self.io,
            dirty: false,
            nav: None,
            focus: None,
            generation,
        };
        f(step.as_mut(), &mut w);
        let out = Outcome { dirty: w.dirty, nav: w.nav, focus: w.focus };
        self.after(ctx, out);
    }

    /// A request for the wizard itself (generation 0: never dropped).
    fn wizard_request(&mut self, ctx: &mut Ctx, request: SetupRequest) {
        let mut w = Wiz {
            ctx,
            progress: &mut self.progress,
            io: &mut self.io,
            dirty: false,
            nav: None,
            focus: None,
            generation: 0,
        };
        w.request_as(request, 0);
    }

    fn save(&mut self, ctx: &mut Ctx) {
        if self.no_save {
            return;
        }
        let progress = self.progress.to_json();
        self.wizard_request(ctx, SetupRequest::SaveProgress { progress });
    }

    /// Saves, moves on, redraws and places the focus after a step ran.
    fn after(&mut self, ctx: &mut Ctx, out: Outcome) {
        let mut dirty = out.dirty;
        let mut moved = false;
        match out.nav {
            Some(Nav::Finish(state)) => {
                let current = self.progress.current.clone();
                self.progress.steps.insert(current.clone(), state.into());
                dirty = true;
                match progress::next_step(&current) {
                    Some(next) => {
                        self.go_to(ctx, next);
                        moved = true;
                    }
                    None => {
                        self.complete(ctx);
                        return;
                    }
                }
            }
            Some(Nav::Back) => {
                if let Some(prev) = progress::previous_step(&self.progress.current) {
                    self.go_to(ctx, prev);
                    moved = true;
                }
            }
            Some(Nav::Complete) => {
                self.complete(ctx);
                return;
            }
            None => {}
        }
        if dirty {
            self.save(ctx);
        }
        if moved {
            return;
        }
        self.show(ctx);
        if let Some(id) = out.focus {
            ctx.focus_item(&id);
        }
        // Next that appears later (the step now has what it needs) takes the
        // focus; Next that is there from the start leaves it on the step.
        let next = self.next_visible();
        if next && !self.next_shown && !self.ready_at_start {
            ctx.focus_item(&format!("{}-next", self.progress.current));
        }
        self.next_shown = next;
        let focused = ctx.ui.global::<crate::Focus>().get_focused().to_string();
        self.keep_in_view(ctx, &focused);
    }

    fn next_visible(&self) -> bool {
        match (&self.step, self.view) {
            (Some(step), View::Step) => step.footer() && step.can_next(&self.progress),
            _ => false,
        }
    }

    /// Opens a step, fresh (`goTo`).
    fn go_to(&mut self, ctx: &mut Ctx, step: &str) {
        self.leave_step(ctx);
        self.progress.current = step.into();
        self.save(ctx);
        self.resumed = false;
        self.start_step(ctx);
    }

    fn start_step(&mut self, ctx: &mut Ctx) {
        self.view = View::Step;
        self.scroll = 0.0;
        self.io.generation += 1;
        let step = steps::make(&self.progress.current, &self.progress);
        self.ready_at_start = step.can_next(&self.progress);
        self.next_shown = self.ready_at_start;
        self.step = Some(step);
        self.with_step(ctx, |s, w| s.start(w));
    }

    fn leave_step(&mut self, ctx: &mut Ctx) {
        self.with_step(ctx, |s, w| s.leave(w));
        self.step = None;
    }

    fn open_overview(&mut self, ctx: &mut Ctx) {
        self.leave_step(ctx);
        self.view = View::Overview;
        self.scroll = 0.0;
        self.show(ctx);
    }

    /// Setup is finished: the summary is saved and the wizard closes.
    fn complete(&mut self, ctx: &mut Ctx) {
        self.leave_step(ctx);
        self.progress.steps.entry("finalCheck".into()).or_insert_with(|| DONE.into());
        self.progress.finished_at = Some(chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true));
        self.save(ctx);
        let add_own = self.progress.add_own;
        ctx.close();
        if add_own && super::find(ADD_APP_SCREEN).is_some() {
            ctx.open(ADD_APP_SCREEN, "");
        }
    }

    /// The saved progress arrived (or could not be read).
    fn loaded(&mut self, ctx: &mut Ctx, result: Result<Value, String>) {
        self.load_unanswered = false;
        match result {
            Ok(saved) => self.progress = Progress::read(&saved),
            Err(_) => {
                self.load_error = true;
                self.progress = Progress::default();
            }
        }
        // Saved at once, as React's effect does after loading.
        self.save(ctx);
        if self.progress.finished_at.is_some() || std::mem::take(&mut self.overview_after_load) {
            self.open_overview(ctx);
        } else {
            self.resumed = !self.progress.steps.is_empty();
            self.start_step(ctx);
        }
    }

    /// Whether this request is the wizard's own load of the saved answers,
    /// still waited for.
    fn waits_to_load(&self, id: u64) -> bool {
        self.view == View::Loading
            && self
                .io
                .pending
                .get(&id)
                .is_some_and(|p| p.generation == 0 && matches!(p.request, SetupRequest::LoadProgress))
    }

    /// The saved answers did not come (no answer in time, or the link
    /// dropped with the request): unlike an unreadable file, they may well
    /// be there, so nothing is saved over them. Setup says so and asks again.
    fn load_not_answered(&mut self, ctx: &mut Ctx) {
        self.io.pending.retain(|_, p| !(p.generation == 0 && matches!(p.request, SetupRequest::LoadProgress)));
        self.load_unanswered = true;
        self.show(ctx);
        self.wizard_request(ctx, SetupRequest::LoadProgress);
    }

    /// "Continue without earlier answers": setup starts at its first step
    /// and saves nothing this visit, so answers it never got stay as they are.
    fn continue_without_answers(&mut self, ctx: &mut Ctx) {
        self.io.pending.retain(|_, p| !(p.generation == 0 && matches!(p.request, SetupRequest::LoadProgress)));
        self.load_unanswered = false;
        self.no_save = true;
        self.progress = Progress::default();
        self.overview_after_load = false;
        self.start_step(ctx);
    }

    fn reply(&mut self, ctx: &mut Ctx, id: u64, result: Result<Value, String>) {
        let Some(pending) = self.io.pending.remove(&id) else { return };
        if pending.generation == 0 {
            if matches!(pending.request, SetupRequest::LoadProgress) && self.view == View::Loading {
                self.loaded(ctx, result);
            }
            return;
        }
        if pending.generation == self.io.generation {
            self.with_step(ctx, |s, w| s.reply(w, &pending.request, result));
        }
    }

    /// The wizard's own timers and the offline answers.
    fn drain(&mut self, ctx: &mut Ctx) {
        loop {
            let next = self.io.queue.borrow_mut().pop_front();
            let Some(local) = next else { break };
            match local {
                Local::Reply { id, result } => self.reply(ctx, id, result),
                Local::Timeout(id) if self.waits_to_load(id) => self.load_not_answered(ctx),
                Local::Timeout(id) => self.reply(ctx, id, Err(wiz::NO_ANSWER.into())),
                Local::Event(event) => self.with_step(ctx, |s, w| s.event(w, &event)),
                Local::Timer { generation, tag } if generation == self.io.generation => {
                    self.with_step(ctx, |s, w| s.timer(w, tag));
                }
                Local::Timer { .. } => {}
                Local::MouseMoved => self.with_step(ctx, |s, w| s.mouse_moved(w)),
            }
        }
    }

    // ----- Drawing -----

    fn show(&self, ctx: &mut Ctx) {
        let state = ctx.ui.global::<SetupState>();
        clear(&state);
        state.set_scroll(self.scroll);
        let mut banners = Vec::new();
        if self.load_error {
            banners.push(steps::line("Your earlier answers could not be read, so setup starts again.", steps::WARNING));
        }
        if self.no_save && self.view != View::Loading {
            let said = "Your earlier answers are not loaded, so the answers you give now are not saved.";
            banners.push(steps::line(said, steps::WARNING));
        }
        state.set_offer_continue(self.view == View::Loading && self.load_unanswered);
        match self.view {
            View::Loading => {
                state.set_view("loading".into());
                if self.load_unanswered {
                    let said = "Tenfoot’s helper is not answering yet, so your earlier answers are not loaded. Setup keeps trying.";
                    banners.push(steps::line(said, steps::WARNING));
                } else {
                    banners.push(steps::line("Loading…", steps::NORMAL));
                }
            }
            View::Overview => self.show_overview(&state),
            View::Step => {
                if self.resumed {
                    banners.push(steps::line("Welcome back. Setup goes on where you stopped.", steps::NORMAL));
                }
                self.show_step(ctx, &state);
            }
        }
        state.set_banners(model(banners));
    }

    fn show_step(&self, ctx: &Ctx, state: &SetupState) {
        let Some(step) = &self.step else { return };
        let id = self.progress.current.as_str();
        state.set_view(id.into());
        state.set_step_id(id.into());
        state.set_count(format!("Tenfoot setup · Step {} of {}", progress::number_of(id), STEPS.len()).into());
        state.set_step_number(i32::try_from(progress::number_of(id)).unwrap_or(0));
        state.set_step_total(i32::try_from(STEPS.len()).unwrap_or(0));
        state.set_title(progress::title_of(id).into());
        state.set_footer(step.footer());
        state.set_show_next(step.can_next(&self.progress));
        state.set_next_label(step.next_label().into());
        state.set_show_back(progress::previous_step(id).is_some());
        state.set_watch_mouse(step.watch_mouse());
        step.show(&Show {
            ui: ctx.ui,
            state: ctx.ui.global::<SetupState>(),
            progress: &self.progress,
            shared: ctx.shared,
        });
    }

    fn show_overview(&self, state: &SetupState) {
        let current = self.progress.current.as_str();
        state.set_view("overview".into());
        state.set_step_id("overview".into());
        state.set_count("Tenfoot".into());
        state.set_title("Setup".into());
        state.set_intro(wiz::strings(&["Choose a step to do it now. You can leave setup and come back later.".into()]));
        state.set_footer(true);
        state.set_continue_text(
            format!("Continue with step {}: {}", progress::number_of(current), progress::title_of(current)).into(),
        );
        let choices = STEPS
            .iter()
            .enumerate()
            .map(|(i, (id, title))| {
                let mark = match self.progress.step_state(id) {
                    Some(DONE) => "Done",
                    Some(SKIPPED) => "Skipped",
                    _ => "Not done yet",
                };
                SetupChoice {
                    id: format!("overview-{id}").into(),
                    name: (*title).into(),
                    number: (i + 1).to_string().into(),
                    mark: mark.into(),
                    preview: -1,
                    ..SetupChoice::default()
                }
            })
            .collect();
        state.set_choices(model(choices));
    }

    /// Scrolls the step's body so the focused item shows with room for its
    /// ring (React's `scrollIntoView({block: "nearest"})`). The header and the
    /// footer stay put.
    fn keep_in_view(&mut self, ctx: &mut Ctx, id: &str) {
        if id.is_empty() || wiz::is_footer(id) {
            return;
        }
        let Some(body) = ElementHandle::find_by_element_id(ctx.ui, "SetupScreen::body").next() else { return };
        let Some(item) = walk::focusable_items(ctx.ui).into_iter().find(|i| i.id == id) else { return };
        let top = body.absolute_position().y;
        let bottom = top + body.size().height;
        let room = ctx.ui.global::<crate::SetupTokens>().get_ring_room();
        // At the bottom the continuation fade lies over the body: keep the
        // item and its ring above it.
        let below = room.max(ctx.ui.global::<crate::Tokens>().get_fade_height());
        let (y, h) = (item.rect.y, item.rect.height);
        let mut next = self.scroll;
        if y + self.scroll + h <= bottom - below {
            // It fits on the first page: show the page from the top, with the
            // step's introduction (it scrolls with the body).
            next = 0.0;
        } else if y + h > bottom - below {
            next += y + h - (bottom - below);
        } else if y < top + room {
            next -= top + room - y;
        }
        let next = next.max(0.0);
        if (next - self.scroll).abs() > 0.5 {
            self.scroll = next;
            ctx.ui.global::<SetupState>().set_scroll(next);
        }
    }
}

/// Every step's pieces back to empty before a step fills its own.
fn clear(state: &SetupState) {
    let none: Vec<SetupLine> = Vec::new();
    state.set_count("".into());
    state.set_step_number(0);
    state.set_step_total(0);
    state.set_title("".into());
    state.set_intro(wiz::strings(&[]));
    state.set_footer(true);
    state.set_show_next(false);
    state.set_show_back(false);
    state.set_next_label("Next".into());
    state.set_watch_mouse(false);
    state.set_lines(model(none));
    state.set_heading("".into());
    state.set_text("".into());
    state.set_rows(model(Vec::new()));
    state.set_choices(model(Vec::new()));
    state.set_heading_2("".into());
    state.set_choices_2(model(Vec::new()));
    state.set_extra_id("".into());
    state.set_extra_text("".into());
    state.set_extra_note("".into());
    state.set_install_all(false);
    state.set_testing(false);
    state.set_test_title("".into());
    state.set_test_count("".into());
    state.set_test_prompt("".into());
    state.set_test_text("".into());
    state.set_test_hint("".into());
    state.set_test_waiting("".into());
    state.set_mouse_click(false);
    state.set_notices(model(Vec::new()));
    state.set_run_text("".into());
    state.set_ready(wiz::strings(&[]));
    state.set_todo(wiz::model(Vec::new()));
    state.set_todo_note(false);
}

impl Screen for Setup {
    fn enter(&mut self, ctx: &mut Ctx, view: &str) {
        self.active = true;
        self.io.offline = ctx.shared.offline;
        self.io.pending.clear();
        self.io.generation += 1;
        let d = ctx.shared.display;
        self.io.mock.display = (d.reduce_motion, d.lite);
        self.step = None;
        self.load_error = false;
        self.load_unanswered = false;
        self.no_save = false;
        self.resumed = false;
        self.scroll = 0.0;
        self.overview_after_load = false;
        // The mouse test hears every pointer move through the run loop.
        let queue = self.io.queue.clone();
        ctx.ui.global::<SetupState>().on_mouse_moved(move || wiz::later(&queue, Duration::ZERO, Local::MouseMoved));
        // Back never closes the wizard: it goes to the step before.
        ctx.push_back(BACK_KEY);
        match view {
            "" => {
                self.view = View::Loading;
                self.show(ctx);
                self.wizard_request(ctx, SetupRequest::LoadProgress);
            }
            "overview" => {
                self.progress = Progress::default();
                self.open_overview(ctx);
            }
            step => {
                self.progress = Progress::default();
                self.progress.current =
                    if progress::index_of(step).is_some() { step.into() } else { STEPS[0].0.into() };
                self.start_step(ctx);
            }
        }
    }

    fn leave(&mut self, ctx: &mut Ctx) {
        self.leave_step(ctx);
        self.active = false;
        self.io.pending.clear();
        self.io.generation += 1;
        ctx.ui.global::<SetupState>().set_watch_mouse(false);
    }

    fn select(&mut self, ctx: &mut Ctx, item: &str) {
        let current = self.progress.current.clone();
        match item {
            "overview-continue" => self.go_to(ctx, &current),
            "overview-leave" => ctx.close(),
            "loading-continue" if self.view == View::Loading => self.continue_without_answers(ctx),
            _ if item.starts_with("overview-") => {
                let step = &item["overview-".len()..];
                if progress::index_of(step).is_some() {
                    self.go_to(ctx, step);
                }
            }
            _ if item == format!("{current}-next") => {
                self.with_step(ctx, |s, w| {
                    if s.can_next(w.progress) && !s.next(w) {
                        w.finish(DONE);
                    }
                });
            }
            _ if item == format!("{current}-skip") => self.with_step(ctx, |_, w| w.finish(SKIPPED)),
            _ if item == format!("{current}-back") => self.with_step(ctx, |_, w| w.nav = Some(Nav::Back)),
            _ => self.with_step(ctx, |s, w| s.select(w, item)),
        }
    }

    /// Down inside the step's body goes to the next body item below before
    /// the footer, even when that item is scrolled out of sight under the
    /// footer (large text): the body is read to its end, then Next.
    fn arrow(&mut self, ctx: &mut Ctx, from: &str, action: Action) -> Option<String> {
        if action != Action::Down || wiz::is_footer(from) {
            return None;
        }
        let body: Vec<_> = walk::focusable_items(ctx.ui).into_iter().filter(|i| !wiz::is_footer(&i.id)).collect();
        let current = body.iter().position(|i| i.id == from)?;
        let rects: Vec<_> = body.iter().map(|i| i.rect).collect();
        let next = navigation::next_index(&rects, current, Direction::Down);
        (next != current).then(|| body[next].id.clone())
    }

    fn focus_changed(&mut self, ctx: &mut Ctx, item: &str) {
        self.keep_in_view(ctx, item);
        // Hovering an item is a mouse move too (the mouse test).
        if ctx.ui.global::<crate::Focus>().get_pointer() && self.step.as_ref().is_some_and(|s| s.watch_mouse()) {
            self.with_step(ctx, |s, w| s.mouse_moved(w));
        }
    }

    fn back(&mut self, ctx: &mut Ctx, key: &str) {
        if key != BACK_KEY {
            return;
        }
        match self.view {
            View::Overview => self.start_step(ctx),
            View::Step => self.with_step(ctx, |s, w| {
                if !s.back(w) {
                    w.nav = Some(Nav::Back);
                }
            }),
            // While the answers load, Back leaves setup (nothing to go back to).
            View::Loading => ctx.close(),
        }
    }

    fn home(&mut self, ctx: &mut Ctx) -> bool {
        match self.view {
            // A first Home while the answers load opens the list of steps once
            // they are there; a second one, or Home once the service is not
            // answering, goes home: setup never holds the screen.
            View::Loading if self.load_unanswered || self.overview_after_load => return false,
            View::Loading => self.overview_after_load = true,
            View::Step => self.open_overview(ctx),
            View::Overview => {
                self.scroll = 0.0;
                ctx.ui.global::<SetupState>().set_scroll(0.0);
            }
        }
        ctx.focus_item(OVERVIEW_FIRST);
        true
    }

    fn action(&mut self, ctx: &mut Ctx, action: Action) {
        if let Some(d) = digit_of(action) {
            self.with_step(ctx, |s, w| s.digit(w, d));
        }
    }

    fn text_entered(&mut self, ctx: &mut Ctx, key: &str, text: &str, done: bool) {
        if self.view == View::Step {
            self.with_step(ctx, |s, w| s.text_entered(w, key, text, done));
        }
    }

    fn message(&mut self, ctx: &mut Ctx, message: &DaemonMessage) {
        if !self.active {
            return;
        }
        match message {
            DaemonMessage::SetupReply { id: TICK, .. } => self.drain(ctx),
            // Offline, the link answers every request with null; the mock answers instead.
            DaemonMessage::SetupReply { .. } if self.io.offline => {}
            DaemonMessage::SetupReply { id, ok, result, message } => {
                let result = if *ok {
                    Ok(result.clone().unwrap_or(Value::Null))
                } else {
                    Err(message
                        .clone()
                        .unwrap_or_else(|| "Setup could not finish this step. Try again, or skip it for now.".into()))
                };
                self.reply(ctx, *id, result);
            }
            DaemonMessage::SetupEvent { event } => self.with_step(ctx, |s, w| s.event(w, event)),
            other => self.with_step(ctx, |s, w| s.daemon(w, other)),
        }
    }

    /// The link dropped (or came back): a load of the saved answers sent
    /// before it was lost with it, so it is asked for again.
    fn link_lost(&mut self, ctx: &mut Ctx) {
        let waiting = self.io.pending.keys().any(|id| self.waits_to_load(*id));
        if self.active && waiting {
            self.load_not_answered(ctx);
        }
    }

    fn data_changed(&mut self, ctx: &mut Ctx) {
        // The text size changed (the Look step): redraw with the new sizes.
        if self.active {
            self.show(ctx);
        }
    }
}
