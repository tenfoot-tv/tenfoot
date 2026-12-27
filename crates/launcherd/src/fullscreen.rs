//! Feature C: automatic fullscreen takeover (handoff §2 C, plan §4.3).
//!
//! The rules here touch the screen only through the platform traits, so every
//! rule runs on `platform::fake::windows::FakeDesktop` in the tests below.
//!
//! 1. **Find the main window.** Candidates are the app's visible top-level
//!    windows: those of its process tree (the platform layer counts a browser
//!    process started with the app's profile folder as part of the tree), and
//!    for shortcuts and Store apps also any window that is new since the launch
//!    (their window belongs to a process the daemon did not start). The main
//!    window is the largest candidate by the size it had before the daemon
//!    touched it. For [`SEEK_MS`] after the launch a larger window replaces the
//!    current one, so a splash screen or a launcher hands over to the real
//!    window (T23). A target that closes is replaced at any time.
//! 2. **Make it fill the screen** per the app's [`FullscreenMode`]: `auto` makes
//!    programs borderless fullscreen on the TV's monitor and leaves browsers to
//!    `--start-fullscreen` (F11 only if they come up windowed), `sendF11`,
//!    `maximiseOnly`, `off`. The window is brought to the front in every mode.
//! 3. **Hide the taskbar** while an app is open; show it again at home.
//! 4. **Restore** a window that left fullscreen or lost the focus to something
//!    unexpected (not the app, the launcher or an administrator window such as
//!    Task Manager). A problem must last [`RESTORE_AFTER`]; restores are at
//!    least [`RESTORE_COOLDOWN`] apart and at most [`RESTORE_LIMIT`] in
//!    [`RESTORE_WINDOW`]. Past that the daemon stops restoring this app and logs
//!    why: it never fights the user in a loop.
//! 5. **Home always wins:** nothing is restored or raised while the session is
//!    returning home, and the taskbar comes back at home.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use launcher_core::apps::{FullscreenMode, Launch, ProfileMode};

use crate::platform::{FullscreenControl, Rect, WindowSystem};
use crate::state::{Millis, State};
use crate::watchdog::{DEFAULT_EXCEPTIONS, Window, WindowId};

/// Handoff §2 C: how long the daemon keeps looking for a better main window.
pub const SEEK_MS: Millis = 15_000;
/// Browsers and `sendF11` apps get this long to go fullscreen by themselves
/// before the daemon presses F11.
pub const SETTLE_MS: Millis = 1_500;
/// A window must be out of fullscreen or out of focus this long before it is restored.
pub const RESTORE_AFTER: Millis = 1_000;
/// The least time between two restores.
pub const RESTORE_COOLDOWN: Millis = 3_000;
/// At most this many restores ...
pub const RESTORE_LIMIT: usize = 3;
/// ... in this much time; then the daemon gives up for this app.
pub const RESTORE_WINDOW: Millis = 30_000;
/// Windows smaller than this on either side are never the main window.
pub const MIN_SIDE: i32 = 100;
/// `maximiseOnly` is satisfied when the window covers this share of the monitor (percent).
pub const MAXIMISED_SHARE: i64 = 90;

/// Where an app's windows come from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AppKind {
    /// A website in a real browser, started fullscreen by its command line.
    Browser,
    /// A program the daemon started; its windows are in its process tree.
    Program,
    /// A shortcut or a Store app: the window may belong to a process outside
    /// the tree, so a window that is new since the launch counts too.
    OutsideTree,
}

impl AppKind {
    pub fn of(launch: &Launch) -> AppKind {
        match launch {
            // An installed web app in the person's own profile: their browser
            // may already run and take it over (a window outside the tree).
            Launch::Website { profile: ProfileMode::UserProfile(_), .. } => AppKind::OutsideTree,
            Launch::Website { .. } => AppKind::Browser,
            Launch::Program { .. } | Launch::BuiltIn { .. } => AppKind::Program,
            Launch::Shortcut { .. } | Launch::StoreApp { .. } => AppKind::OutsideTree,
        }
    }
}

/// What the daemon sees this tick, for the app being tracked.
#[derive(Clone, Copy, Debug)]
pub struct Scene<'a> {
    pub now: Millis,
    /// `WindowSystem::windows()`, front to back.
    pub windows: &'a [Window],
    pub foreground: Option<WindowId>,
    /// `AppProcesses::pids(app)`.
    pub tree: &'a BTreeSet<u32>,
    /// The launcher UI's processes (never the app's window, never an intruder).
    pub ui_pids: &'a BTreeSet<u32>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    /// The app's first window was found: the state machine's `AppWindowAppeared`.
    Found {
        app: String,
        window: WindowId,
    },
    Log(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Problem {
    /// Left fullscreen (or was un-maximised).
    Shape,
    /// Something unexpected is in front.
    Focus,
}

#[derive(Clone, Debug)]
struct Target {
    id: WindowId,
    found_at: Millis,
    /// The mode's first fullscreen step has run.
    applied: bool,
}

#[derive(Clone, Debug)]
struct Run {
    app: String,
    mode: FullscreenMode,
    kind: AppKind,
    started: Millis,
    /// Windows that existed before the launch (for `OutsideTree`).
    before: BTreeSet<WindowId>,
    target: Option<Target>,
    announced: bool,
    /// Window area before the daemon changed the window.
    natural: BTreeMap<WindowId, i64>,
    touched: BTreeSet<WindowId>,
    problem: Option<(Problem, Millis)>,
    restores: VecDeque<Millis>,
    gave_up: bool,
    /// `auto` for a program: borderless did not stick (Electron and others
    /// reset their own frame), so F11 is used from now on.
    use_f11: bool,
    /// Just brought back from the background: raised once more at the next
    /// tick when the launcher's own window still held the front.
    coming_back: bool,
}

/// An app's run, set aside while the app waits behind the home screen. Its
/// main window may belong to a process outside its tree, so it is remembered.
#[derive(Clone, Debug)]
pub struct Kept(Run);

impl Kept {
    /// The app's main window when it was hidden.
    pub fn window(&self) -> Option<WindowId> {
        self.0.target.as_ref().map(|t| t.id)
    }
}

/// Feature C for the app in front (one at a time; the others are [`Kept`]).
#[derive(Clone, Debug)]
pub struct Takeover {
    run: Option<Run>,
    /// What the daemon last asked of the taskbar; `None` before the first call.
    taskbar_hidden: Option<bool>,
    exceptions: BTreeSet<String>,
    /// TV-only mode: another window taking the screen from the app is undone. With the
    /// Windows desktop there, the person may switch away (Alt+Tab) and is left alone.
    keep_in_front: bool,
}

impl Default for Takeover {
    fn default() -> Self {
        Takeover::new()
    }
}

fn area(r: Rect) -> i64 {
    i64::from(r.width.max(0)) * i64::from(r.height.max(0))
}

impl Takeover {
    pub fn new() -> Takeover {
        Takeover {
            run: None,
            taskbar_hidden: None,
            exceptions: DEFAULT_EXCEPTIONS.iter().map(|e| e.to_string()).collect(),
            keep_in_front: true,
        }
    }

    /// See [`Watchdog::set_keep_in_front`](crate::watchdog::Watchdog::set_keep_in_front).
    pub fn set_keep_in_front(&mut self, keep: bool) {
        self.keep_in_front = keep;
    }

    /// The daemon spawned `app`; `windows_before` is the window list just before.
    pub fn start(&mut self, app: &str, mode: FullscreenMode, kind: AppKind, windows_before: &[Window], now: Millis) {
        self.run = Some(Run {
            app: app.to_string(),
            mode,
            kind,
            started: now,
            before: windows_before.iter().map(|w| w.id).collect(),
            target: None,
            announced: false,
            natural: BTreeMap::new(),
            touched: BTreeSet::new(),
            problem: None,
            restores: VecDeque::new(),
            gave_up: false,
            use_f11: false,
            coming_back: false,
        });
    }

    /// The app in front is being hidden: its run is handed out, to be brought
    /// back later.
    pub fn set_aside(&mut self) -> Option<Kept> {
        self.run.take().map(Kept)
    }

    /// A hidden app is in front again: its window is restored and raised now,
    /// and made to fill the screen again at the next steps if it does not.
    pub fn bring_back<D: WindowSystem + FullscreenControl + ?Sized>(&mut self, desk: &mut D, kept: Kept, now: Millis) {
        let mut run = kept.0;
        run.problem = None;
        run.restores.clear();
        run.gave_up = false;
        if let Some(t) = &mut run.target {
            t.found_at = now;
            t.applied = false;
            run.coming_back = !desk.raise(t.id);
        }
        self.run = Some(run);
        self.set_taskbar(desk, true);
    }

    /// The app being tracked and its main window, if found.
    pub fn target(&self) -> Option<(&str, WindowId)> {
        let run = self.run.as_ref()?;
        Some((run.app.as_str(), run.target.as_ref()?.id))
    }

    /// The app being tracked.
    pub fn app(&self) -> Option<&str> {
        self.run.as_ref().map(|r| r.app.as_str())
    }

    /// True once the daemon stopped restoring this app (rate limit reached).
    pub fn gave_up(&self) -> bool {
        self.run.as_ref().is_some_and(|r| r.gave_up)
    }

    /// Back at home: forget the app and show the taskbar.
    pub fn home<D: FullscreenControl + ?Sized>(&mut self, desk: &mut D) {
        self.run = None;
        self.set_taskbar(desk, false);
    }

    fn set_taskbar<D: FullscreenControl + ?Sized>(&mut self, desk: &mut D, hidden: bool) {
        if self.taskbar_hidden != Some(hidden) {
            desk.set_taskbar_hidden(hidden);
            self.taskbar_hidden = Some(hidden);
        }
    }

    fn is_exception(&self, w: &Window) -> bool {
        self.exceptions.contains(&w.process)
    }

    /// One 500 ms step. Returns what the daemon must pass on.
    pub fn tick<D: WindowSystem + FullscreenControl + ?Sized>(
        &mut self,
        desk: &mut D,
        scene: &Scene<'_>,
        state: &State,
    ) -> Vec<Event> {
        let mut out = Vec::new();
        let enforce = match state {
            State::Home | State::Booting { .. } => {
                // A UI restart from home is `Booting`; no app is open either way.
                self.home(desk);
                return out;
            }
            // Home always wins: no restoring while apps close.
            State::Returning { .. } => return out,
            State::Launching { app, .. } => {
                if self.app() != Some(app.as_str()) {
                    return out;
                }
                false
            }
            State::App { apps } => {
                if !self.app().is_some_and(|a| apps.iter().any(|x| x == a)) {
                    return out;
                }
                true
            }
        };
        let Some(mut run) = self.run.take() else { return out };
        self.find_main_window(desk, scene, &mut run, &mut out);
        if run.target.is_some() {
            self.set_taskbar(desk, true);
        }
        if std::mem::take(&mut run.coming_back)
            && let Some(t) = &run.target
            && scene.foreground != Some(t.id)
        {
            desk.raise(t.id);
        }
        self.first_apply(desk, scene.now, &mut run, &mut out);
        if enforce {
            self.enforce(desk, scene, &mut run, &mut out);
        }
        self.run = Some(run);
        out
    }

    fn is_candidate(&self, run: &Run, scene: &Scene<'_>, w: &Window) -> bool {
        if scene.ui_pids.contains(&w.pid) || self.is_exception(w) {
            return false;
        }
        scene.tree.contains(&w.pid) || (run.kind == AppKind::OutsideTree && !run.before.contains(&w.id))
    }

    fn find_main_window<D: WindowSystem + FullscreenControl + ?Sized>(
        &self,
        desk: &mut D,
        scene: &Scene<'_>,
        run: &mut Run,
        out: &mut Vec<Event>,
    ) {
        // Candidates with their natural size, front to back.
        let mut candidates: Vec<(WindowId, i64)> = Vec::new();
        for w in scene.windows {
            if !self.is_candidate(run, scene, w) {
                continue;
            }
            let Some(rect) = desk.window_rect(w.id) else { continue };
            if !run.touched.contains(&w.id) {
                run.natural.insert(w.id, area(rect));
            }
            let size = run.natural.get(&w.id).copied().unwrap_or_default();
            let big_enough = rect.width >= MIN_SIDE && rect.height >= MIN_SIDE;
            if big_enough || run.touched.contains(&w.id) {
                candidates.push((w.id, size));
            }
        }
        let alive: BTreeSet<WindowId> = scene.windows.iter().map(|w| w.id).collect();
        run.natural.retain(|id, _| alive.contains(id));
        run.touched.retain(|id| alive.contains(id));

        if let Some(t) = &run.target
            && !candidates.iter().any(|(id, _)| *id == t.id)
        {
            out.push(Event::Log(format!("{}: its window closed; looking for another", run.app)));
            run.target = None;
            run.problem = None;
        }
        // The largest; the front-most wins a tie.
        let best = candidates.iter().fold(None::<(WindowId, i64)>, |best, &(id, size)| match best {
            Some((_, b)) if b >= size => best,
            _ => Some((id, size)),
        });
        let Some((best_id, best_size)) = best else { return };
        let seeking = scene.now.saturating_sub(run.started) < SEEK_MS;
        let adopt = match &run.target {
            None => true,
            Some(t) => {
                let current = run.natural.get(&t.id).copied().unwrap_or_default();
                seeking && best_id != t.id && best_size > current
            }
        };
        if !adopt {
            return;
        }
        if run.target.is_some() {
            out.push(Event::Log(format!("{}: a larger window appeared; using it as the main window", run.app)));
        }
        run.target = Some(Target { id: best_id, found_at: scene.now, applied: false });
        run.problem = None;
        // What a splash screen would not do says nothing about this window.
        run.use_f11 = false;
        run.gave_up = false;
        run.restores.clear();
        desk.raise(best_id);
        if !run.announced {
            run.announced = true;
            out.push(Event::Found { app: run.app.clone(), window: best_id });
        }
    }

    /// Browsers and F11 apps get time to go fullscreen by themselves.
    fn apply_delay(run: &Run) -> Millis {
        match (run.mode, run.kind) {
            (FullscreenMode::SendF11, _) | (FullscreenMode::Auto, AppKind::Browser) => SETTLE_MS,
            _ => 0,
        }
    }

    fn first_apply<D: WindowSystem + FullscreenControl + ?Sized>(
        &self,
        desk: &mut D,
        now: Millis,
        run: &mut Run,
        out: &mut Vec<Event>,
    ) {
        let Some(t) = &run.target else { return };
        if t.applied || now.saturating_sub(t.found_at) < Self::apply_delay(run) {
            return;
        }
        let id = t.id;
        if let Some(t) = run.target.as_mut() {
            t.applied = true;
        }
        Self::apply(desk, run, id, out);
    }

    /// The mode's fullscreen step for window `id`.
    fn apply<D: WindowSystem + FullscreenControl + ?Sized>(
        desk: &mut D,
        run: &mut Run,
        id: WindowId,
        out: &mut Vec<Event>,
    ) {
        let result = match (run.mode, run.kind) {
            (FullscreenMode::Off, _) => Ok(()),
            (FullscreenMode::MaximiseOnly, _) => desk.maximise(id),
            (FullscreenMode::SendF11, _) | (FullscreenMode::Auto, AppKind::Browser) => {
                if desk.is_fullscreen(id) {
                    Ok(())
                } else {
                    desk.send_f11(id)
                }
            }
            // Already fullscreen by its own toggle (Electron's F11, a game's
            // setting): leave it as it is.
            (FullscreenMode::Auto, _) if desk.is_fullscreen(id) => Ok(()),
            (FullscreenMode::Auto, _) if run.use_f11 => desk.send_f11(id),
            (FullscreenMode::Auto, _) => {
                let monitor = desk.tv_monitor();
                match desk.make_borderless_fullscreen(id, monitor) {
                    Ok(()) if !desk.is_fullscreen(id) => {
                        run.use_f11 = true;
                        out.push(Event::Log(format!("{}: borderless fullscreen did not stick; pressing F11", run.app)));
                        desk.send_f11(id)
                    }
                    other => other,
                }
            }
        };
        if run.mode != FullscreenMode::Off {
            run.touched.insert(id);
        }
        if let Err(e) = result {
            out.push(Event::Log(format!("{}: could not make its window fill the screen: {e}", run.app)));
        }
    }

    fn shape_ok<D: FullscreenControl + ?Sized>(desk: &D, run: &Run, id: WindowId) -> bool {
        match run.mode {
            FullscreenMode::Off => true,
            FullscreenMode::MaximiseOnly => {
                let monitor = area(desk.tv_monitor());
                let covered = desk.window_rect(id).map(area).unwrap_or_default();
                monitor > 0 && covered * 100 >= monitor * MAXIMISED_SHARE
            }
            FullscreenMode::Auto | FullscreenMode::SendF11 => desk.is_fullscreen(id),
        }
    }

    fn focus_ok(&self, run: &Run, scene: &Scene<'_>, target: WindowId) -> bool {
        let Some(fg) = scene.foreground else { return false };
        if fg == target {
            return true;
        }
        match scene.windows.iter().find(|w| w.id == fg) {
            // The app's own dialogs, the launcher, Task Manager and sign-in are expected.
            Some(w) => self.is_candidate(run, scene, w) || scene.ui_pids.contains(&w.pid) || self.is_exception(w),
            // The desktop or the taskbar took the focus.
            None => false,
        }
    }

    fn enforce<D: WindowSystem + FullscreenControl + ?Sized>(
        &self,
        desk: &mut D,
        scene: &Scene<'_>,
        run: &mut Run,
        out: &mut Vec<Event>,
    ) {
        let now = scene.now;
        let Some(t) = run.target.clone() else { return };
        if run.gave_up || !t.applied {
            return;
        }
        let problem = if !Self::shape_ok(desk, run, t.id) {
            Some(Problem::Shape)
        } else if self.keep_in_front && !self.focus_ok(run, scene, t.id) {
            Some(Problem::Focus)
        } else {
            None
        };
        let Some(problem) = problem else {
            run.problem = None;
            return;
        };
        let since = match run.problem {
            Some((p, since)) if p == problem => since,
            _ => {
                run.problem = Some((problem, now));
                now
            }
        };
        if now.saturating_sub(since) < RESTORE_AFTER {
            return;
        }
        if run.restores.back().is_some_and(|&last| now.saturating_sub(last) < RESTORE_COOLDOWN) {
            return;
        }
        while run.restores.front().is_some_and(|&first| now.saturating_sub(first) >= RESTORE_WINDOW) {
            run.restores.pop_front();
        }
        if run.restores.len() >= RESTORE_LIMIT {
            run.gave_up = true;
            out.push(Event::Log(format!(
                "{}: restored {RESTORE_LIMIT} times in {} s; leaving its window alone until it is opened again",
                run.app,
                RESTORE_WINDOW / 1_000
            )));
            return;
        }
        run.restores.push_back(now);
        run.problem = None;
        desk.raise(t.id);
        match problem {
            Problem::Shape => {
                out.push(Event::Log(format!("{}: its window left fullscreen; restoring it", run.app)));
                // It undid the borderless style once: the style does not stick
                // for this app (Electron resets its frame), so use F11 instead.
                if run.mode == FullscreenMode::Auto && run.kind != AppKind::Browser && run.touched.contains(&t.id) {
                    run.use_f11 = true;
                }
                Self::apply(desk, run, t.id, out);
            }
            Problem::Focus => {
                out.push(Event::Log(format!("{}: something else took the screen; bringing the app back", run.app)));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::AppProcesses;
    use crate::platform::fake::windows::{Call, FakeDesktop};
    use std::path::Path;

    const UI_PID: u32 = 10;
    const UI_WIN: WindowId = 1;

    /// An installed web app in the person's own browser profile hands over to
    /// a browser that may already run: its window is matched by being new, and
    /// Home closes only that window, never the person's browser.
    #[test]
    fn a_web_app_in_the_users_own_profile_is_matched_like_a_shortcut() {
        use launcher_core::apps::{BrowserChoice, UserAgent, WindowMode};
        let web = |profile| Launch::Website {
            url: String::new(),
            browser: BrowserChoice::Chrome,
            window_mode: WindowMode::App,
            user_agent: UserAgent::Default,
            profile,
            installed_app_id: Some("abcdefghijklmnopabcdefghijklmnop".into()),
            block_ads: None,
        };
        assert_eq!(AppKind::of(&web(ProfileMode::UserProfile("Default".into()))), AppKind::OutsideTree);
        assert_eq!(AppKind::of(&web(ProfileMode::Separate)), AppKind::Browser);
    }

    struct World {
        desk: FakeDesktop,
        fs: Takeover,
        ui: BTreeSet<u32>,
        app: String,
        pid: u32,
        now: Millis,
        state: State,
        events: Vec<Event>,
    }

    impl World {
        /// The launcher at home, then `app` launched at t = 1 s.
        fn launch(mode: FullscreenMode, kind: AppKind) -> World {
            let mut desk = FakeDesktop::new();
            desk.open(UI_WIN, UI_PID, "tenfoot.exe").rect = desk.monitor;
            let pid = desk.spawn("app", Path::new("app.exe"), &[], None).unwrap();
            let mut fs = Takeover::new();
            let now = 1_000;
            fs.start("app", mode, kind, &desk.windows(), now);
            World {
                desk,
                fs,
                ui: [UI_PID].into(),
                app: "app".into(),
                pid,
                now,
                state: State::Launching { app: "app".into(), since: now },
                events: Vec::new(),
            }
        }

        fn open(&mut self, id: WindowId, pid: u32, w: i32, h: i32) {
            let win = self.desk.open(id, pid, "app.exe");
            win.rect = Rect { left: 50, top: 50, width: w, height: h };
        }

        /// Advances to `t` ms after the launch, ticking every 500 ms like the daemon.
        fn run_to(&mut self, t: Millis) {
            let end = 1_000 + t;
            while self.now < end {
                self.now += 500;
                self.step();
            }
        }

        fn step(&mut self) {
            let windows = self.desk.windows();
            let tree = self.desk.pids(&self.app);
            let scene = Scene {
                now: self.now,
                windows: &windows,
                foreground: self.desk.foreground,
                tree: &tree,
                ui_pids: &self.ui,
            };
            let ev = self.fs.tick(&mut self.desk, &scene, &self.state);
            for e in &ev {
                if let Event::Found { app, .. } = e {
                    self.state = State::App { apps: vec![app.clone()] };
                }
            }
            self.events.extend(ev);
        }

        fn count(&self, call: &Call) -> usize {
            self.desk.calls.iter().filter(|c| *c == call).count()
        }

        fn restores(&self) -> usize {
            self.events
                .iter()
                .filter(|e| matches!(e, Event::Log(m) if m.contains("restoring") || m.contains("bringing")))
                .count()
        }

        fn gave_up_logged(&self) -> bool {
            self.events.iter().any(|e| matches!(e, Event::Log(m) if m.contains("leaving its window alone")))
        }
    }

    #[test]
    fn program_auto_goes_borderless_fullscreen_in_front_and_hides_the_taskbar() {
        let mut w = World::launch(FullscreenMode::Auto, AppKind::Program);
        w.run_to(500);
        assert!(w.events.is_empty(), "no window yet");
        assert!(!w.desk.calls.contains(&Call::Taskbar(true)));
        w.open(5, w.pid, 800, 600);
        w.desk.foreground = Some(UI_WIN);
        w.run_to(1_000);
        assert_eq!(w.events[0], Event::Found { app: "app".into(), window: 5 });
        assert!(w.desk.calls.contains(&Call::Raise(5)));
        assert!(w.desk.calls.contains(&Call::Borderless(5)));
        assert!(w.desk.calls.contains(&Call::Taskbar(true)));
        assert!(w.desk.is_fullscreen(5));
        assert_eq!(w.desk.foreground, Some(5));
        // Quiet afterwards: nothing more happens while all is well.
        let calls = w.desk.calls.len();
        w.run_to(20_000);
        assert_eq!(w.desk.calls.len(), calls, "{:?}", &w.desk.calls[calls..]);
        assert_eq!(w.restores(), 0);
    }

    #[test]
    fn t23_splash_then_main_window_ends_fullscreen_and_in_front() {
        let mut w = World::launch(FullscreenMode::Auto, AppKind::Program);
        w.open(5, w.pid, 400, 300); // splash
        w.run_to(500);
        assert_eq!(w.events[0], Event::Found { app: "app".into(), window: 5 });
        assert!(w.desk.is_fullscreen(5), "the splash is handled at once");
        // The main window appears 6 s later, behind the splash.
        w.run_to(6_000);
        w.desk.windows.insert(
            1,
            crate::platform::fake::windows::FakeWindow {
                window: Window { id: 6, pid: w.pid, process: "app.exe".into(), title: "Main".into() },
                rect: Rect { left: 0, top: 0, width: 1280, height: 720 },
                visible: true,
                minimized: false,
                fullscreen: false,
                refuses_raise: false,
                rejects_borderless: false,
            },
        );
        w.run_to(6_500);
        assert!(w.desk.is_fullscreen(6));
        assert_eq!(w.desk.foreground, Some(6));
        assert_eq!(w.fs.target(), Some(("app", 6)));
        // The splash closes; still one Found, the main window stays.
        w.desk.close(5);
        w.desk.foreground = Some(6);
        w.run_to(15_000);
        assert_eq!(w.events.iter().filter(|e| matches!(e, Event::Found { .. })).count(), 1);
        assert_eq!(w.fs.target(), Some(("app", 6)));
        assert!(w.desk.is_fullscreen(6));
        assert_eq!(w.desk.foreground, Some(6));
    }

    #[test]
    fn a_splash_that_refuses_fullscreen_does_not_spoil_the_main_window() {
        let mut w = World::launch(FullscreenMode::Auto, AppKind::Program);
        w.open(5, w.pid, 400, 300);
        w.desk.window_mut(5).unwrap().rejects_borderless = true;
        w.run_to(1_000);
        assert!(w.desk.calls.contains(&Call::F11(5)));
        w.open(6, w.pid, 1280, 720);
        w.run_to(2_000);
        assert_eq!(w.fs.target(), Some(("app", 6)));
        assert!(w.desk.calls.contains(&Call::Borderless(6)) && !w.desk.calls.contains(&Call::F11(6)));
        assert!(w.desk.is_fullscreen(6));
    }

    #[test]
    fn after_fifteen_seconds_a_larger_window_does_not_take_over() {
        let mut w = World::launch(FullscreenMode::Auto, AppKind::Program);
        w.open(5, w.pid, 1000, 700);
        w.run_to(16_000);
        w.open(6, w.pid, 1400, 900); // e.g. a settings window opened by the user
        w.run_to(17_000);
        assert_eq!(w.fs.target(), Some(("app", 5)));
        assert!(!w.desk.calls.contains(&Call::Borderless(6)));
    }

    #[test]
    fn a_closed_target_is_replaced_even_late() {
        // A launcher that closes after starting the game.
        let mut w = World::launch(FullscreenMode::Auto, AppKind::Program);
        w.open(5, w.pid, 800, 600);
        w.run_to(1_000);
        w.open(6, w.pid, 640, 480);
        w.run_to(20_000);
        assert_eq!(w.fs.target(), Some(("app", 5)), "smaller window ignored");
        w.desk.close(5);
        w.run_to(20_500);
        assert_eq!(w.fs.target(), Some(("app", 6)));
        assert!(w.desk.is_fullscreen(6));
    }

    #[test]
    fn small_ui_and_admin_windows_are_never_the_main_window() {
        let mut w = World::launch(FullscreenMode::Auto, AppKind::OutsideTree);
        w.desk.open(7, 70, "taskmgr.exe");
        w.desk.open(8, UI_PID, "tenfoot.exe");
        w.open(9, w.pid, 60, 40); // a tiny helper window in the tree
        w.run_to(3_000);
        assert_eq!(w.fs.target(), None);
        assert!(w.events.is_empty());
    }

    #[test]
    fn store_app_window_outside_the_tree_is_matched_by_being_new() {
        let mut w = World::launch(FullscreenMode::Auto, AppKind::OutsideTree);
        // A window that was there before the launch and one that is new.
        w.desk.open(30, 300, "applicationframehost.exe").rect = Rect { left: 0, top: 0, width: 1024, height: 768 };
        let before: Vec<Window> = w.desk.windows();
        w.fs.start("app", FullscreenMode::Auto, AppKind::OutsideTree, &before, w.now);
        w.desk.open(31, 301, "applicationframehost.exe").rect = Rect { left: 0, top: 0, width: 900, height: 700 };
        w.run_to(500);
        assert_eq!(w.fs.target(), Some(("app", 31)));
        assert!(w.desk.is_fullscreen(31));
        // A program launched normally does not take windows outside its tree.
        let mut p = World::launch(FullscreenMode::Auto, AppKind::Program);
        p.desk.open(31, 301, "other.exe");
        p.run_to(2_000);
        assert_eq!(p.fs.target(), None);
    }

    #[test]
    fn browser_profile_process_counts_as_the_tree() {
        // The platform layer adds the browser process that has the app's profile
        // folder to `pids(app)`; the rules then treat its window as the app's.
        let mut w = World::launch(FullscreenMode::Auto, AppKind::Browser);
        w.desk.trees.get_mut("app").unwrap().insert(4242);
        let monitor = w.desk.monitor;
        let win = w.desk.open(12, 4242, "brave.exe");
        win.rect = monitor;
        win.fullscreen = true;
        w.run_to(3_000);
        assert_eq!(w.fs.target(), Some(("app", 12)));
        assert!(!w.desk.calls.iter().any(|c| matches!(c, Call::F11(_) | Call::Borderless(_))), "{:?}", w.desk.calls);
    }

    #[test]
    fn browser_that_comes_up_windowed_gets_one_f11_after_settling() {
        let mut w = World::launch(FullscreenMode::Auto, AppKind::Browser);
        w.open(5, w.pid, 1200, 800);
        w.run_to(500);
        assert!(!w.desk.calls.contains(&Call::F11(5)), "not before it had time");
        w.run_to(500 + SETTLE_MS);
        assert_eq!(w.count(&Call::F11(5)), 1);
        assert!(w.desk.is_fullscreen(5));
        w.run_to(10_000);
        assert_eq!(w.count(&Call::F11(5)), 1);
    }

    #[test]
    fn send_f11_mode_is_not_toggled_back() {
        let mut w = World::launch(FullscreenMode::SendF11, AppKind::Program);
        w.open(5, w.pid, 1200, 800);
        w.run_to(4_000);
        assert_eq!(w.count(&Call::F11(5)), 1);
        assert!(!w.desk.calls.contains(&Call::Borderless(5)));
    }

    #[test]
    fn maximise_only_and_off() {
        let mut m = World::launch(FullscreenMode::MaximiseOnly, AppKind::Program);
        m.open(5, m.pid, 800, 600);
        m.run_to(5_000);
        assert_eq!(m.count(&Call::Maximise(5)), 1);
        assert!(!m.desk.calls.iter().any(|c| matches!(c, Call::Borderless(_) | Call::F11(_))));

        let mut o = World::launch(FullscreenMode::Off, AppKind::Program);
        o.open(5, o.pid, 800, 600);
        o.desk.foreground = Some(UI_WIN);
        o.run_to(5_000);
        assert!(o.desk.calls.contains(&Call::Raise(5)), "still brought to the front");
        assert!(!o.desk.calls.iter().any(|c| matches!(c, Call::Borderless(_) | Call::F11(_) | Call::Maximise(_))));
        assert!(o.desk.calls.contains(&Call::Taskbar(true)));
    }

    #[test]
    fn window_that_leaves_fullscreen_is_restored() {
        let mut w = World::launch(FullscreenMode::Auto, AppKind::Program);
        w.open(5, w.pid, 800, 600);
        w.run_to(5_000);
        let win = w.desk.window_mut(5).unwrap();
        win.fullscreen = false;
        win.rect = Rect { left: 10, top: 10, width: 800, height: 600 };
        w.run_to(5_500);
        assert_eq!(w.restores(), 0, "waits RESTORE_AFTER first");
        w.run_to(6_500);
        assert_eq!(w.restores(), 1);
        assert!(w.desk.is_fullscreen(5));
    }

    #[test]
    fn a_user_who_keeps_unfullscreening_wins_after_three_restores() {
        let mut w = World::launch(FullscreenMode::Auto, AppKind::Program);
        w.open(5, w.pid, 800, 600);
        w.run_to(2_000);
        for _ in 0..10 {
            if let Some(win) = w.desk.window_mut(5) {
                win.fullscreen = false;
            }
            let t = w.now - 1_000 + 500;
            w.run_to(t + 500);
        }
        w.run_to(25_000);
        assert_eq!(w.restores(), RESTORE_LIMIT);
        assert!(w.gave_up_logged());
        assert!(w.fs.gave_up());
        assert!(!w.desk.is_fullscreen(5), "left the way the user wants it");
        // Gave up for this run only; the next launch starts fresh.
        w.fs.start("app", FullscreenMode::Auto, AppKind::Program, &[], w.now);
        assert!(!w.fs.gave_up());
    }

    #[test]
    fn restores_spread_over_time_keep_working() {
        let mut w = World::launch(FullscreenMode::Auto, AppKind::Program);
        w.open(5, w.pid, 800, 600);
        w.run_to(2_000);
        for i in 1..=6 {
            w.desk.window_mut(5).unwrap().fullscreen = false;
            w.run_to(2_000 + i * 12_000);
        }
        assert_eq!(w.restores(), 6);
        assert!(!w.gave_up_logged());
    }

    #[test]
    fn with_the_desktop_switching_away_from_the_app_is_left_alone() {
        let mut w = World::launch(FullscreenMode::Auto, AppKind::Program);
        w.fs.set_keep_in_front(false);
        w.open(5, w.pid, 800, 600);
        w.run_to(2_000);
        w.desk.open(40, 400, "notepad.exe");
        w.run_to(6_000);
        assert_eq!(w.desk.foreground, Some(40));
        w.desk.foreground = None; // the desktop
        w.run_to(10_000);
        assert_eq!(w.desk.foreground, None);
        assert_eq!(w.restores(), 0);
    }

    #[test]
    fn focus_lost_to_an_intruder_or_the_desktop_is_taken_back() {
        let mut w = World::launch(FullscreenMode::Auto, AppKind::Program);
        w.open(5, w.pid, 800, 600);
        w.run_to(2_000);
        w.desk.open(40, 400, "updater.exe");
        w.run_to(2_500);
        assert_eq!(w.desk.foreground, Some(40));
        w.run_to(3_500);
        assert_eq!(w.desk.foreground, Some(5));
        w.desk.foreground = None; // the desktop
        w.run_to(8_000);
        assert_eq!(w.desk.foreground, Some(5));
        assert_eq!(w.restores(), 2);
    }

    #[test]
    fn app_dialogs_task_manager_and_the_launcher_are_not_fought() {
        let mut w = World::launch(FullscreenMode::Auto, AppKind::Program);
        w.open(5, w.pid, 800, 600);
        w.run_to(2_000);
        w.open(6, w.pid, 300, 200); // the app's own sign-in dialog
        w.run_to(6_000);
        w.desk.open(7, 70, "taskmgr.exe");
        w.run_to(10_000);
        w.desk.foreground = Some(UI_WIN);
        w.run_to(14_000);
        assert_eq!(w.restores(), 0);
    }

    #[test]
    fn home_always_wins() {
        let mut w = World::launch(FullscreenMode::Auto, AppKind::Program);
        w.open(5, w.pid, 800, 600);
        w.run_to(2_000);
        w.state = State::Returning { apps: vec!["app".into()], since: w.now, killed: false };
        w.desk.window_mut(5).unwrap().fullscreen = false;
        w.desk.open(40, 400, "updater.exe");
        let calls = w.desk.calls.len();
        w.run_to(8_000);
        assert_eq!(w.desk.calls.len(), calls, "nothing raised or restored while returning");
        w.state = State::Home;
        w.run_to(8_500);
        assert_eq!(w.desk.calls.last(), Some(&Call::Taskbar(false)));
        assert_eq!(w.fs.target(), None);
        // The taskbar call is made once, not every tick.
        w.run_to(10_000);
        assert_eq!(w.count(&Call::Taskbar(false)), 1);
    }

    #[test]
    fn an_app_that_is_not_the_one_tracked_is_left_alone() {
        let mut w = World::launch(FullscreenMode::Auto, AppKind::Program);
        w.open(5, w.pid, 800, 600);
        w.state = State::Launching { app: "other".into(), since: 0 };
        w.run_to(2_000);
        assert!(w.events.is_empty());
    }

    #[test]
    fn electron_app_with_helpers_updater_and_a_late_main_window() {
        // VacuumTube-like: the main process starts GPU and renderer helpers
        // (no windows), shows a small updater window, then the main window,
        // whose frame comes back when the daemon removes it.
        let mut w = World::launch(FullscreenMode::Auto, AppKind::Program);
        let tree = w.desk.trees.get_mut("app").unwrap();
        tree.extend([w.pid + 100, w.pid + 101, w.pid + 102]);
        w.run_to(1_500);
        assert!(w.events.is_empty());
        w.desk.open_sized(5, w.pid, "vacuumtube.exe", 360, 200); // updater
        w.run_to(2_000);
        assert_eq!(w.fs.target(), Some(("app", 5)));
        let main = w.desk.open_sized(6, w.pid, "vacuumtube.exe", 1280, 720);
        main.rejects_borderless = true;
        w.run_to(4_000);
        assert_eq!(w.fs.target(), Some(("app", 6)));
        assert!(w.desk.calls.contains(&Call::Borderless(6)));
        assert_eq!(w.count(&Call::F11(6)), 1, "F11 when the style does not stick");
        assert!(w.desk.is_fullscreen(6));
        assert_eq!(w.desk.foreground, Some(6));
        w.desk.close(5);
        w.run_to(12_000);
        assert_eq!(w.restores(), 0, "{:?}", w.events);
        // The app's own fullscreen toggle: it leaves fullscreen and the user
        // puts it back with F11 within a second: nothing is done.
        w.desk.window_mut(6).unwrap().fullscreen = false;
        w.run_to(12_500);
        w.desk.window_mut(6).unwrap().fullscreen = true;
        w.run_to(20_000);
        assert_eq!(w.restores(), 0);
        // If it stays windowed, it is restored with F11, not by re-styling it.
        let borderless = w.count(&Call::Borderless(6));
        w.desk.window_mut(6).unwrap().fullscreen = false;
        w.run_to(22_000);
        assert_eq!(w.restores(), 1);
        assert_eq!(w.count(&Call::Borderless(6)), borderless);
        assert!(w.desk.is_fullscreen(6));
        // Home: ending the tree ends every helper (the job object on Windows).
        w.desk.kill_tree("app");
        assert!(w.desk.pids("app").is_empty());
        assert!(w.desk.windows().iter().all(|x| x.pid == UI_PID));
    }

    #[test]
    fn a_window_already_fullscreen_by_itself_is_not_restyled() {
        let mut w = World::launch(FullscreenMode::Auto, AppKind::Program);
        let win = w.desk.open_sized(5, w.pid, "game.exe", 1920, 1080);
        win.rect = Rect { left: 0, top: 0, width: 1920, height: 1080 };
        win.fullscreen = true;
        w.run_to(5_000);
        assert!(!w.desk.calls.iter().any(|c| matches!(c, Call::Borderless(_) | Call::F11(_))));
    }

    #[test]
    fn kinds_follow_the_launch_type() {
        use launcher_core::apps::Launch;
        assert_eq!(AppKind::of(&Launch::Shortcut { path: "a.lnk".into() }), AppKind::OutsideTree);
        assert_eq!(AppKind::of(&Launch::StoreApp { app_user_model_id: "a!b".into() }), AppKind::OutsideTree);
        assert_eq!(
            AppKind::of(&Launch::Program { command: "a.exe".into(), args: vec![], working_dir: None }),
            AppKind::Program
        );
    }
}
