//! The six watchdog rules of plan §3.5, written against a window list.
//!
//! The daemon takes a [`Snapshot`] every 500 ms and calls [`Watchdog::check`].
//! The watchdog only decides; the daemon carries out the [`Action`]s through the
//! platform layer. Rule 4 (Home always ends in `Home`) and rule 5 (restart
//! backoff) are in the state machine (`state.rs`); this module reports UI
//! failures to it with `Action::UiFailed`.
//!
//! Frozen contract: `docs/contracts.md` §7.

use std::collections::{BTreeMap, BTreeSet};

use crate::state::Millis;

/// The loop period (plan §3.5).
pub const PERIOD: Millis = 500;
/// Rule 2: raise attempts before an intruding window is closed.
pub const RAISE_ATTEMPTS: u32 = 3;
/// Rule 3: how long an unexpected window may stay in front of an app.
pub const INTRUDER_GRACE: Millis = 2_000;
/// Rule 6: heartbeats come every 2 s; missing for this long means frozen.
pub const HEARTBEAT_TIMEOUT: Millis = 6_000;

/// A top-level window, as the platform layer reports it.
pub type WindowId = u64;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Window {
    pub id: WindowId,
    pub pid: u32,
    /// Lower-case executable name, for example `taskmgr.exe`.
    pub process: String,
    pub title: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UiProcess {
    pub pid: u32,
    pub started_at: Millis,
}

/// What the screen looks like right now.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Snapshot {
    pub now: Millis,
    pub ui_processes: Vec<UiProcess>,
    /// Every top-level window that is not hidden, minimized ones included
    /// (rule 3 remembers windows it minimized until they are gone).
    pub windows: Vec<Window>,
    pub foreground: Option<WindowId>,
    /// Every process in a launched app's tree (job object).
    pub app_pids: BTreeSet<u32>,
    /// When the last heartbeat arrived, if any since the UI started.
    pub last_heartbeat: Option<Millis>,
}

/// What the state machine says, reduced to what the rules need.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    /// Booting or restarting the UI: rules 2, 3 and 6 wait.
    Starting,
    /// Home: no app runs, the UI must be in front.
    Home,
    /// An app is starting or closing: nothing is enforced.
    Busy,
    /// An app runs: only the UI or the app may be in front.
    App,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    /// Rule 1 or 6: tell the state machine (it restarts with backoff).
    UiFailed(&'static str),
    /// Rule 1: more than one UI; end this one (never the oldest).
    EndUi(u32),
    /// Rule 2.
    RaiseUi,
    /// Rule 3.
    Minimize(WindowId),
    /// Rules 2 and 3.
    Close(WindowId),
    Log(String),
}

/// Programs the watchdog never touches: the administrator's way out (plan
/// §4.6, T5) and the parts of Windows that sign in and ask for permission.
pub const DEFAULT_EXCEPTIONS: &[&str] = &[
    "taskmgr.exe",
    "logonui.exe",
    "lockapp.exe",
    "consent.exe",
    "credentialuibroker.exe",
    "osk.exe",
    "launcherd.exe",
    "launcherctl.exe",
];

#[derive(Clone, Debug)]
pub struct Watchdog {
    exceptions: BTreeSet<String>,
    /// Rule 2: consecutive raise attempts against the same window, by its
    /// handle and process (Windows reuses handles), while it exists.
    raise_attempts: BTreeMap<Option<(WindowId, u32)>, u32>,
    /// Rule 3: unexpected window in front and since when.
    intruder: Option<(WindowId, Millis)>,
    /// Rule 3: windows already minimized once.
    minimized: BTreeSet<WindowId>,
    /// While a UI restart is scheduled, rules 1 and 6 do not report again.
    ui_restart_until: Millis,
    /// Rules 2 and 3 run only when Tenfoot keeps the screen (TV-only mode). With the
    /// Windows desktop there, the person may switch to other windows (Alt+Tab).
    keep_in_front: bool,
}

impl Default for Watchdog {
    fn default() -> Self {
        Watchdog::new(DEFAULT_EXCEPTIONS)
    }
}

impl Watchdog {
    pub fn new(exceptions: &[&str]) -> Watchdog {
        Watchdog {
            exceptions: exceptions.iter().map(|e| e.to_ascii_lowercase()).collect(),
            raise_attempts: BTreeMap::new(),
            intruder: None,
            minimized: BTreeSet::new(),
            ui_restart_until: 0,
            keep_in_front: true,
        }
    }

    /// True in TV-only mode: other windows are pushed back (rules 2 and 3). False when
    /// the Windows desktop is there: other windows are left alone.
    pub fn set_keep_in_front(&mut self, keep: bool) {
        self.keep_in_front = keep;
    }

    /// The daemon calls this when it schedules a UI (re)start, with the time
    /// by which the new UI should be running.
    pub fn ui_restart_scheduled(&mut self, until: Millis) {
        self.ui_restart_until = until;
    }

    fn is_exception(&self, w: &Window) -> bool {
        self.exceptions.contains(&w.process)
    }

    pub fn check(&mut self, snap: &Snapshot, phase: Phase) -> Vec<Action> {
        let mut out = Vec::new();
        let restarting = snap.now < self.ui_restart_until;

        // Rule 1: exactly one UI process.
        let mut uis = snap.ui_processes.clone();
        uis.sort_by_key(|u| (u.started_at, u.pid));
        if uis.is_empty() {
            if !restarting && phase != Phase::Starting {
                out.push(Action::UiFailed("the launcher window is not running"));
            }
        } else {
            for extra in &uis[1..] {
                out.push(Action::EndUi(extra.pid));
            }
        }
        let ui_pid = uis.first().map(|u| u.pid);

        // Rule 6: heartbeat while the UI should be visible.
        if phase == Phase::Home && !restarting && ui_pid.is_some() {
            let silent_since = snap.last_heartbeat.unwrap_or(0);
            if snap.now.saturating_sub(silent_since) >= HEARTBEAT_TIMEOUT {
                out.push(Action::UiFailed("the launcher window stopped responding"));
            }
        }

        let fg = snap.foreground.and_then(|id| snap.windows.iter().find(|w| w.id == id));
        let fg_is_ui = fg.is_some_and(|w| Some(w.pid) == ui_pid);
        let fg_is_exception = fg.is_some_and(|w| self.is_exception(w));

        // Rule 2: no app running, so the UI must be in front.
        if self.keep_in_front && phase == Phase::Home && ui_pid.is_some() && !fg_is_ui && !fg_is_exception {
            let key = fg.map(|w| (w.id, w.pid));
            // A window that is gone takes its attempts with it: a new window
            // given its handle starts again from none.
            self.raise_attempts.retain(|k, _| {
                k.is_none_or(|(id, pid)| snap.windows.iter().any(|w| w.id == id && w.pid == pid))
            });
            let attempts = self.raise_attempts.entry(key).or_insert(0);
            *attempts += 1;
            if *attempts > RAISE_ATTEMPTS {
                if let Some(w) = fg {
                    out.push(Action::Close(w.id));
                    out.push(Action::Log(format!(
                        "closed \"{}\" ({}): it stayed in front of the home screen",
                        w.title, w.process
                    )));
                }
                self.raise_attempts.remove(&key);
            } else {
                out.push(Action::RaiseUi);
            }
        } else {
            self.raise_attempts.clear();
        }

        // Rule 3: an app runs, so only the UI or the app's tree may be in front.
        let intruding = self.keep_in_front
            && phase == Phase::App
            && fg.is_some_and(|w| !fg_is_ui && !fg_is_exception && !snap.app_pids.contains(&w.pid));
        match (intruding, fg) {
            (true, Some(w)) => {
                if self.minimized.contains(&w.id) {
                    out.push(Action::Close(w.id));
                    out.push(Action::Log(format!(
                        "closed \"{}\" ({}): it came back in front of the app",
                        w.title, w.process
                    )));
                    self.minimized.remove(&w.id);
                    self.intruder = None;
                } else {
                    let since = match self.intruder {
                        Some((id, since)) if id == w.id => since,
                        _ => {
                            self.intruder = Some((w.id, snap.now));
                            snap.now
                        }
                    };
                    if snap.now.saturating_sub(since) >= INTRUDER_GRACE {
                        out.push(Action::Minimize(w.id));
                        out.push(Action::Log(format!(
                            "minimized \"{}\" ({}): it was in front of the app",
                            w.title, w.process
                        )));
                        self.minimized.insert(w.id);
                        self.intruder = None;
                    }
                }
            }
            _ => self.intruder = None,
        }

        // Forget windows that no longer exist.
        let alive: BTreeSet<WindowId> = snap.windows.iter().map(|w| w.id).collect();
        self.minimized.retain(|id| alive.contains(id));
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const UI: u32 = 100;
    const APP: u32 = 200;

    fn win(id: WindowId, pid: u32, process: &str) -> Window {
        Window { id, pid, process: process.into(), title: format!("window {id}") }
    }

    /// The home screen in front, heartbeat fresh.
    fn home_snapshot(now: Millis) -> Snapshot {
        Snapshot {
            now,
            ui_processes: vec![UiProcess { pid: UI, started_at: 0 }],
            windows: vec![win(1, UI, "launcher.exe")],
            foreground: Some(1),
            app_pids: BTreeSet::new(),
            last_heartbeat: Some(now),
        }
    }

    fn with_front(mut snap: Snapshot, w: Window) -> Snapshot {
        snap.foreground = Some(w.id);
        snap.windows.push(w);
        snap
    }

    /// An app running and in front.
    fn app_snapshot(now: Millis) -> Snapshot {
        let mut s = with_front(home_snapshot(now), win(2, APP, "msedge.exe"));
        s.app_pids.insert(APP);
        s.app_pids.insert(APP + 1);
        s
    }

    #[test]
    fn all_quiet_at_home() {
        let mut w = Watchdog::default();
        assert!(w.check(&home_snapshot(1_000), Phase::Home).is_empty());
    }

    #[test]
    fn rule1_missing_ui_is_reported_once_per_restart() {
        let mut w = Watchdog::default();
        let mut s = home_snapshot(1_000);
        s.ui_processes.clear();
        s.windows.clear();
        s.foreground = None;
        let out = w.check(&s, Phase::Home);
        assert!(matches!(out[..], [Action::UiFailed(_)]), "{out:?}");
        w.ui_restart_scheduled(5_000);
        s.now = 3_000;
        assert!(w.check(&s, Phase::Home).is_empty());
        s.now = 5_000;
        assert!(matches!(w.check(&s, Phase::Home)[..], [Action::UiFailed(_)]));
    }

    #[test]
    fn rule1_missing_ui_while_starting_is_not_a_failure() {
        let mut w = Watchdog::default();
        let mut s = home_snapshot(1_000);
        s.ui_processes.clear();
        assert!(w.check(&s, Phase::Starting).is_empty());
    }

    #[test]
    fn rule1_extra_uis_end_and_the_oldest_stays() {
        let mut w = Watchdog::default();
        let mut s = home_snapshot(1_000);
        s.ui_processes = vec![
            UiProcess { pid: 300, started_at: 900 },
            UiProcess { pid: UI, started_at: 0 },
            UiProcess { pid: 301, started_at: 950 },
        ];
        let out = w.check(&s, Phase::Home);
        assert_eq!(out, vec![Action::EndUi(300), Action::EndUi(301)]);
    }

    #[test]
    fn rule2_raise_three_times_then_close_the_intruder() {
        let mut w = Watchdog::default();
        let s = with_front(home_snapshot(1_000), win(7, 777, "updater.exe"));
        for _ in 0..RAISE_ATTEMPTS {
            assert_eq!(w.check(&s, Phase::Home), vec![Action::RaiseUi]);
        }
        let out = w.check(&s, Phase::Home);
        assert_eq!(out[0], Action::Close(7));
        assert!(matches!(&out[1], Action::Log(m) if m.contains("updater.exe")));
    }

    #[test]
    fn with_the_desktop_other_windows_are_left_alone() {
        let mut w = Watchdog::default();
        w.set_keep_in_front(false);
        let home = with_front(home_snapshot(0), win(9, 900, "notepad.exe"));
        for _ in 0..10 {
            assert!(w.check(&home, Phase::Home).is_empty());
        }
        let app = with_front(app_snapshot(0), win(9, 900, "notepad.exe"));
        let mut s = app.clone();
        for t in 0..20 {
            s.now = t * PERIOD;
            assert!(w.check(&s, Phase::App).is_empty());
        }
    }

    #[test]
    fn rule2_desktop_in_front_is_raised_but_nothing_closed() {
        let mut w = Watchdog::default();
        let mut s = home_snapshot(1_000);
        s.foreground = None;
        for _ in 0..10 {
            let out = w.check(&s, Phase::Home);
            assert!(out.is_empty() || out == vec![Action::RaiseUi], "{out:?}");
        }
    }

    /// Audit 19 December, #11: window A was raised against three times and
    /// vanished; window B came forward; Windows then gave A's handle to a new
    /// window. That window is raised against first, not closed at once.
    #[test]
    fn rule2_a_new_window_on_a_reused_handle_starts_from_no_attempts() {
        let mut w = Watchdog::default();
        let a = with_front(home_snapshot(1_000), win(7, 777, "updater.exe"));
        for _ in 0..RAISE_ATTEMPTS {
            assert_eq!(w.check(&a, Phase::Home), vec![Action::RaiseUi]);
        }
        let b = with_front(home_snapshot(1_500), win(8, 888, "other.exe"));
        assert_eq!(w.check(&b, Phase::Home), vec![Action::RaiseUi]);
        let reused = with_front(home_snapshot(2_000), win(7, 999, "new.exe"));
        assert_eq!(w.check(&reused, Phase::Home), vec![Action::RaiseUi], "not closed at once");
        // Same handle, new process, even without a tick in between.
        let mut w = Watchdog::default();
        for _ in 0..RAISE_ATTEMPTS {
            w.check(&a, Phase::Home);
        }
        assert_eq!(w.check(&reused, Phase::Home), vec![Action::RaiseUi]);
    }

    #[test]
    fn rule2_successful_raise_resets_the_count() {
        let mut w = Watchdog::default();
        let intruded = with_front(home_snapshot(1_000), win(7, 777, "x.exe"));
        w.check(&intruded, Phase::Home);
        w.check(&intruded, Phase::Home);
        w.check(&home_snapshot(1_500), Phase::Home);
        for _ in 0..RAISE_ATTEMPTS {
            assert_eq!(w.check(&intruded, Phase::Home), vec![Action::RaiseUi]);
        }
    }

    #[test]
    fn rule2_and_3_never_touch_task_manager() {
        // T5: Ctrl+Alt+Del > Task Manager must stay usable.
        let mut w = Watchdog::default();
        let home = with_front(home_snapshot(1_000), win(9, 900, "taskmgr.exe"));
        let mut app = with_front(app_snapshot(1_000), win(9, 900, "taskmgr.exe"));
        for t in 0..20 {
            assert!(w.check(&home, Phase::Home).is_empty());
            app.now = 1_000 + t * PERIOD;
            assert!(w.check(&app, Phase::App).is_empty());
        }
    }

    #[test]
    fn rule3_app_and_its_children_may_be_in_front() {
        let mut w = Watchdog::default();
        let child = with_front(app_snapshot(1_000), win(3, APP + 1, "msedge.exe"));
        assert!(w.check(&app_snapshot(1_000), Phase::App).is_empty());
        assert!(w.check(&child, Phase::App).is_empty());
        // The home screen in front while an app runs is fine too.
        let mut ui_front = app_snapshot(1_000);
        ui_front.foreground = Some(1);
        assert!(w.check(&ui_front, Phase::App).is_empty());
    }

    #[test]
    fn rule3_intruder_minimized_after_two_seconds_closed_if_it_returns() {
        let mut w = Watchdog::default();
        let at = |now| with_front(app_snapshot(now), win(5, 555, "werfault.exe"));
        assert!(w.check(&at(10_000), Phase::App).is_empty());
        assert!(w.check(&at(10_000 + INTRUDER_GRACE - 1), Phase::App).is_empty());
        let out = w.check(&at(10_000 + INTRUDER_GRACE), Phase::App);
        assert_eq!(out[0], Action::Minimize(5));
        // The app is back in front for a while (the window still exists,
        // minimized), then the same window returns.
        let mut back = at(13_000);
        back.foreground = Some(2);
        assert!(w.check(&back, Phase::App).is_empty());
        let out = w.check(&at(14_000), Phase::App);
        assert_eq!(out[0], Action::Close(5));
    }

    #[test]
    fn rule3_a_new_intruder_restarts_the_timer() {
        let mut w = Watchdog::default();
        w.check(&with_front(app_snapshot(0), win(5, 555, "a.exe")), Phase::App);
        let out = w.check(&with_front(app_snapshot(1_900), win(6, 666, "b.exe")), Phase::App);
        assert!(out.is_empty());
        let out = w.check(&with_front(app_snapshot(2_100), win(6, 666, "b.exe")), Phase::App);
        assert!(out.is_empty(), "b.exe has been in front only 200 ms");
    }

    #[test]
    fn rule3_not_enforced_while_launching_or_returning() {
        let mut w = Watchdog::default();
        for t in 0..10 {
            let s = with_front(app_snapshot(t * 1_000), win(5, 555, "splash.exe"));
            assert!(w.check(&s, Phase::Busy).is_empty());
        }
    }

    #[test]
    fn rule6_missing_heartbeat_restarts_the_ui() {
        let mut w = Watchdog::default();
        let mut s = home_snapshot(20_000);
        s.last_heartbeat = Some(20_000 - HEARTBEAT_TIMEOUT + 1);
        assert!(w.check(&s, Phase::Home).is_empty());
        s.last_heartbeat = Some(20_000 - HEARTBEAT_TIMEOUT);
        let out = w.check(&s, Phase::Home);
        assert!(matches!(out[..], [Action::UiFailed(m)] if m.contains("responding")), "{out:?}");
    }

    #[test]
    fn rule6_hidden_ui_needs_no_heartbeat() {
        // The UI stops its timers while an app runs (plan §6.4 rule 7).
        let mut w = Watchdog::default();
        let mut s = app_snapshot(60_000);
        s.last_heartbeat = Some(0);
        assert!(w.check(&s, Phase::App).is_empty());
    }
}
