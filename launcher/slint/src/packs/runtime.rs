//! A shell pack while it runs: the core's ring follows the focused item, and a
//! pack that stops working gives way to the built-in shell.
//!
//! **The ring.** After every focus move, and on every frame while something
//! moves (a 16 ms timer that stops as soon as nothing animates), `ring.rs`
//! reads where the focused item is and the core's ring is drawn there, over
//! the pack (ui/pack-host/on). Nothing runs while nothing changes.
//!
//! **The fallback** (only for a pack started with `start`, the way
//! `tenfoot --shell-pack` does; the self-check and most tests run without it).
//! The pack is replaced by the built-in Living Room, the focus goes to its
//! first item, the core shows `FALLBACK_NOTICE`, and the failure is
//! remembered (failures.rs) so the next start skips the pack until it
//! changes. Triggers:
//! - the pack does not load, or its component cannot be built;
//! - a panic in the pack host's code (the bridge, the ring, building the
//!   component): caught where the build unwinds (debug and test builds). The
//!   release build aborts on a panic (`panic = "abort"`), so there the panic
//!   hook remembers the failure before the process ends; launcherd starts
//!   Tenfoot again and the start skips the pack;
//! - slow frames: frames of motion over `SLOW_FRAME` adding up to `SLOW_FOR`
//!   within `SLOW_WINDOW` (each frame counts at most `FRAME_CAP`, so one stall,
//!   say the PC waking up, is not enough);
//! - no focusable item on the home screen for `EMPTY_FOR`.
//!
//! The limits are first guesses from the build laptop: the real ones must be
//! set on the Dell Wyse 5020 (needs device test).

use std::cell::RefCell;
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use launcher_core::protocol::DaemonMessage;
use slint::{ComponentFactory, ComponentHandle, Timer, TimerMode};

use super::{failures, manifest::Choices, ring};
use crate::{AppWindow, Nav, PackHostData};

/// What the viewer reads when the pack gives way (the core's notice).
pub const FALLBACK_NOTICE: &str = "This look stopped working, so Tenfoot went back to Living Room.";
/// The shell that takes over.
pub const FALLBACK_SHELL: &str = crate::screens::DEFAULT_HOME;

/// One frame while the ring follows a moving item.
const FOLLOW_EVERY: Duration = Duration::from_millis(16);
/// A frame of motion slower than this counts as slow (10 frames a second).
pub const SLOW_FRAME: Duration = Duration::from_millis(100);
/// Slow frames adding up to this, within `SLOW_WINDOW`, end the pack.
pub const SLOW_FOR: Duration = Duration::from_secs(3);
pub const SLOW_WINDOW: Duration = Duration::from_secs(20);
/// The most one frame adds (a single stall is not "sustained").
pub const FRAME_CAP: Duration = Duration::from_millis(500);
/// No focusable item on the pack's home screen for this long ends the pack.
pub const EMPTY_FOR: Duration = Duration::from_secs(3);

/// A pack started for real: where its failures are remembered.
#[derive(Clone, Debug)]
pub struct Guard {
    /// The failures file (failures.rs); None: nothing is remembered.
    pub store: Option<PathBuf>,
    pub folder: PathBuf,
}

/// Slow frames of motion within the last `SLOW_WINDOW`.
#[derive(Debug, Default)]
pub struct SlowFrames {
    frames: VecDeque<(Instant, Duration)>,
}

impl SlowFrames {
    /// A frame of motion that took `took`, ending at `now`. True when the
    /// slow ones add up to `SLOW_FOR` within `SLOW_WINDOW`.
    pub fn frame(&mut self, now: Instant, took: Duration) -> bool {
        if took >= SLOW_FRAME {
            self.frames.push_back((now, took.min(FRAME_CAP)));
        }
        while self.frames.front().is_some_and(|(at, _)| now.saturating_duration_since(*at) > SLOW_WINDOW) {
            self.frames.pop_front();
        }
        self.frames.iter().map(|(_, d)| *d).sum::<Duration>() >= SLOW_FOR
    }
}

#[derive(Default)]
struct State {
    ui: Option<slint::Weak<AppWindow>>,
    focused: String,
    follow: Timer,
    last_frame: Option<Instant>,
    empty: Timer,
    slow: SlowFrames,
    guard: Option<Guard>,
    /// The pack gave way; nothing more is checked until a new `start`.
    fallen: bool,
    /// Tests: the next frame of the ring panics (as a bug in the host would).
    fault: bool,
    /// A notice for the viewer once the window is up (the pack was skipped).
    start_notice: Option<String>,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State::default());
}

/// The pack on screen while a guard is set, for the panic hook (which may run
/// on any thread, with the UI thread's state borrowed): (store, folder, UI thread).
type Mark = (PathBuf, PathBuf, std::thread::ThreadId);
static MARK: Mutex<Option<Mark>> = Mutex::new(None);

fn with<R>(f: impl FnOnce(&mut State) -> R) -> R {
    STATE.with(|s| f(&mut s.borrow_mut()))
}

fn ui() -> Option<AppWindow> {
    with(|s| s.ui.as_ref().and_then(slint::Weak::upgrade))
}

// ----- Starting a pack -----

/// `tenfoot --shell-pack <folder>`: loads the pack and guards it, unless it
/// stopped working before and has not changed. False: the built-in shell is
/// used (the reason is printed, and the viewer gets a notice).
pub fn start(folder: &Path, choices: &Choices, store: Option<PathBuf>) -> bool {
    if let Some(reason) = store.as_deref().and_then(|s| failures::remembered(s, folder)) {
        println!(
            "The shell pack in {} stopped working before ({reason}) and has not changed since, so the built-in \
             shell is used. Change or replace the pack to try it again.",
            folder.display()
        );
        with(|s| s.start_notice = Some(FALLBACK_NOTICE.into()));
        return false;
    }
    let started = Instant::now();
    match super::load(folder, choices) {
        Ok(pack) => {
            println!(
                "TIMING pack checked in {} ms, compiled in {} ms (load {} ms)",
                pack.check_time.as_millis(),
                pack.compile_time.as_millis(),
                started.elapsed().as_millis()
            );
            for w in &pack.warnings {
                println!("shell pack warning: {w}");
            }
            super::activate(pack);
            guard(Guard { store, folder: folder.to_path_buf() });
            true
        }
        Err(problems) => {
            println!("{}", super::refused(folder, &problems));
            if let Some(store) = &store {
                failures::remember(store, folder, &format!("it did not load: {}", problems.join("; ")));
            }
            with(|s| s.start_notice = Some(FALLBACK_NOTICE.into()));
            false
        }
    }
}

/// Turns the fallback on for the active pack.
pub fn guard(guard: Guard) {
    install_panic_marker();
    if let (Some(store), Ok(mut mark)) = (&guard.store, MARK.lock()) {
        *mark = Some((store.clone(), guard.folder.clone(), std::thread::current().id()));
    }
    with(|s| {
        s.guard = Some(guard);
        s.fallen = false;
        s.slow = SlowFrames::default();
    });
}

/// Back to no pack and no guard (tests, between packs).
pub fn reset() {
    if let Ok(mut mark) = MARK.lock() {
        *mark = None;
    }
    with(|s| {
        s.follow.stop();
        s.empty.stop();
        *s = State::default();
    });
}

/// The notice to show once the window is up, if the pack was skipped.
pub fn take_start_notice() -> Option<String> {
    with(|s| s.start_notice.take())
}

/// Whether the pack gave way to the built-in shell.
pub fn fallen() -> bool {
    with(|s| s.fallen)
}

/// Tests: the ring's next frame panics, as a bug in the host code would.
pub fn inject_fault() {
    with(|s| s.fault = true);
}

/// A panic on the UI thread while a guarded pack is on screen is blamed on
/// the pack: it is remembered before the process ends (release builds abort).
fn install_panic_marker() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let earlier = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            if let Ok(mark) = MARK.try_lock()
                && let Some((store, folder, thread)) = mark.as_ref()
                && std::thread::current().id() == *thread
            {
                failures::remember(store, folder, &format!("it stopped with an error ({info})"));
            }
            earlier(info);
        }));
    });
}

// ----- While the pack is on screen -----

/// The pack screen is shown in this window.
pub fn attach(ui: &AppWindow) {
    with(|s| s.ui = Some(ui.as_weak()));
}

/// The focus moved: the ring follows.
pub fn focus_changed(id: &str) {
    with(|s| s.focused = id.to_string());
    follow();
}

/// The rows, the text size, the skin or the window changed: the ring and the
/// items are looked at again.
pub fn changed() {
    follow();
    watch_items();
}

/// A value the pack reads changed (bridge.rs): look again at the next frame.
pub fn value_changed() {
    with(|s| {
        if !s.follow.running() {
            s.last_frame = None;
            s.follow.start(TimerMode::Repeated, FOLLOW_EVERY, frame);
        }
    });
}

/// Runs `f`, a piece of the pack host; a panic in it ends the pack.
pub fn guarded<R>(what: &str, f: impl FnOnce() -> R) -> Option<R> {
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)) {
        Ok(r) => Some(r),
        Err(_) => {
            fall_back(&format!("{what} stopped with an error"));
            None
        }
    }
}

/// The pack's component could not be built in the window.
pub fn failed(reason: &str) {
    fall_back(reason);
}

fn place_ring() {
    let Some(ui) = ui() else { return };
    let focused = with(|s| s.focused.clone());
    let fault = with(|s| std::mem::take(&mut s.fault));
    let shape = guarded("the focus ring", || {
        if fault {
            panic!("a fault injected by a test");
        }
        ring::locate(&ui, &focused)
    });
    ring::show(&ui, shape.flatten());
}

/// Puts the ring in place now and follows the item while anything moves.
fn follow() {
    place_ring();
    with(|s| {
        if !s.follow.running() {
            s.last_frame = Some(Instant::now());
            s.follow.start(TimerMode::Repeated, FOLLOW_EVERY, frame);
        }
    });
}

/// One frame while something moves: time it, move the ring, stop when still.
fn frame() {
    let now = Instant::now();
    let too_slow = with(|s| {
        let took = s.last_frame.map(|t| now.saturating_duration_since(t));
        s.last_frame = Some(now);
        match (took, &s.guard) {
            (Some(took), Some(_)) if !s.fallen => s.slow.frame(now, took),
            _ => false,
        }
    });
    if too_slow {
        fall_back("its frames were too slow for this PC");
        return;
    }
    place_ring();
    let still = ui().is_none_or(|ui| !ui.window().has_active_animations());
    if still {
        with(|s| {
            s.follow.stop();
            s.last_frame = None;
        });
        watch_items();
    }
}

/// The pack shows no item that can take the focus: give it `EMPTY_FOR`.
fn watch_items() {
    if with(|s| s.guard.is_none() || s.fallen) {
        return;
    }
    let Some(ui) = ui() else { return };
    let on_screen = ui.global::<Nav>().get_screen() == super::SCREEN;
    let empty = on_screen && crate::core::walk::focusable_items(&ui).is_empty();
    with(|s| {
        if !empty {
            s.empty.stop();
        } else if !s.empty.running() {
            s.empty.start(TimerMode::SingleShot, EMPTY_FOR, still_empty);
        }
    });
}

fn still_empty() {
    let Some(ui) = ui() else { return };
    if ui.global::<Nav>().get_screen() == super::SCREEN && crate::core::walk::focusable_items(&ui).is_empty() {
        fall_back(&format!("no item could take the focus for {} seconds", EMPTY_FOR.as_secs()));
    }
}

/// The pack gives way to the built-in shell (only for a guarded pack).
fn fall_back(reason: &str) {
    let guard = with(|s| {
        if s.fallen || s.guard.is_none() {
            return None;
        }
        s.fallen = true;
        s.follow.stop();
        s.empty.stop();
        s.guard.clone()
    });
    let Some(guard) = guard else {
        println!("shell pack: {reason}");
        return;
    };
    println!(
        "The shell pack in {} stopped working ({reason}); Tenfoot went back to the built-in shell.",
        guard.folder.display()
    );
    if let Ok(mut mark) = MARK.lock() {
        *mark = None;
    }
    if let Some(store) = &guard.store {
        failures::remember(store, &guard.folder, reason);
    }
    super::deactivate();
    if let Some(ui) = ui() {
        let host = ui.global::<PackHostData>();
        host.set_ring_shown(false);
        host.set_factory(ComponentFactory::default());
    }
    // Later, from the event loop: the core may be busy with the call that got here.
    Timer::single_shot(Duration::ZERO, || {
        crate::app::deliver(DaemonMessage::Skin { shell: FALLBACK_SHELL.into(), skin: None, safe: false });
        crate::app::deliver(DaemonMessage::Notice { message: FALLBACK_NOTICE.into() });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    #[test]
    fn fast_frames_never_add_up() {
        let mut slow = SlowFrames::default();
        let t0 = Instant::now();
        assert!((0..10_000).all(|i| !slow.frame(t0 + ms(16 * i), ms(16))));
    }

    #[test]
    fn sustained_slow_frames_end_the_pack_but_one_stall_does_not() {
        let t0 = Instant::now();
        let mut stall = SlowFrames::default();
        assert!(!stall.frame(t0, Duration::from_secs(60)), "one long stall (the PC waking up) is not sustained");
        let mut slow = SlowFrames::default();
        let frames: Vec<bool> = (0..30).map(|i| slow.frame(t0 + ms(150 * i), ms(150))).collect();
        assert!(!frames[18], "19 slow frames are 2.85 s");
        assert!(frames[19], "20 slow frames of 150 ms are 3 s");
    }

    #[test]
    fn slow_frames_long_ago_are_forgotten() {
        let t0 = Instant::now();
        let mut slow = SlowFrames::default();
        for i in 0..15 {
            assert!(!slow.frame(t0 + ms(150 * i), ms(150)));
        }
        // Half a minute later, 15 more: never 3 s within 20 s.
        for i in 0..15 {
            assert!(!slow.frame(t0 + Duration::from_secs(30) + ms(150 * i), ms(150)));
        }
    }
}
