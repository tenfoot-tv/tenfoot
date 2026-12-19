//! The run loop under stress, on the fake desktop with a fake clock: the UI
//! crashing again and again, a hung UI, an app that never shows a window, a
//! launcher stub that exits while its window lives on, rapid launch / Home /
//! launch, and random sequences of all of it (seeded; shrunk to a minimal
//! case on failure). After every step: one app at a time, at most one UI
//! process, the UI shown whenever the session is home; and at the end the
//! session always finds its way home with one UI running.
//!
//!   cargo test -p launcherd --test stress
//!   TENFOOT_SEED=7 cargo test -p launcherd --test stress   (other random cases)

use std::path::PathBuf;
use std::sync::mpsc::{Receiver, channel};

use launcher_core::apps::{AppEntry, FullscreenMode, Launch};
use launcher_core::config::ConfigPaths;
use launcher_core::protocol::{Action, CtlRequest, DaemonMessage, PROTOCOL_VERSION, SessionState, UiMessage};
use launcherd::ipc::Incoming;
use launcherd::platform::AppProcesses;
use launcherd::platform::fake::windows::FakeDesktop;
use launcherd::state::{BACKOFF_MAX, BOOT_TIMEOUT, LAUNCH_TIMEOUT, Millis, SAFE_MODE_AFTER, State};
use launcherd::supervisor::{Daemon, FORCE_HOME_AFTER, NoSession, Options, SAFE_THEME_FLAG, UI_KEY, UiCommand};
use launcherd::watchdog::{HEARTBEAT_TIMEOUT, WindowId};
use proptest::prelude::*;
use proptest::test_runner::{Config, RngAlgorithm, TestRng, TestRunner};

const UI_WIN: WindowId = 1;
const APPS: [&str; 2] = ["alpha", "beta"];

fn runner(cases: u32) -> TestRunner {
    let seed: u64 = std::env::var("TENFOOT_SEED").ok().and_then(|s| s.parse().ok()).unwrap_or(20_261_207);
    println!("seed {seed} (replay with TENFOOT_SEED={seed})");
    let mut bytes = [0u8; 32];
    bytes[..8].copy_from_slice(&seed.to_le_bytes());
    let config = Config { cases, failure_persistence: None, ..Config::default() };
    TestRunner::new_with_rng(config, TestRng::from_seed(RngAlgorithm::ChaCha, &bytes))
}

fn program(id: &str) -> AppEntry {
    AppEntry {
        schema: 1,
        id: id.into(),
        name: id.into(),
        launch: Launch::Program { command: format!("{id}.exe"), args: vec![], working_dir: None },
        icon: Default::default(),
        tile: Default::default(),
        fullscreen: FullscreenMode::Auto,
        keep_open: false,
        start_hidden: false,
    }
}

/// The daemon, its fake desktop and clock, and a UI that answers like tenfoot.exe:
/// it draws its window when started, says `ready`, and beats every 2 s while the
/// session is not `app` (unless the test hangs it).
struct Rig {
    d: Daemon<FakeDesktop>,
    out: Receiver<DaemonMessage>,
    now: Millis,
    root: PathBuf,
    /// The UI process the fake UI last drew a window for.
    ui_drawn: Option<u32>,
    ui_hung: bool,
    last_beat: Millis,
    next_window: WindowId,
}

impl Drop for Rig {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

impl Rig {
    fn new(name: &str) -> Rig {
        let root = std::env::temp_dir().join(format!("tvl-stress-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let paths = ConfigPaths::new(&root);
        for app in APPS {
            paths.save_app(&program(app)).expect("an app file");
        }
        let opts = Options {
            paths,
            profiles_root: root.join("profiles"),
            ui: UiCommand { program: "tenfoot.exe".into(), args: vec![] },
            browsers: Default::default(),
            too_old: Vec::new(),
            echo_log: false,
        };
        let (tx, out) = channel();
        let d = Daemon::new(FakeDesktop::new(), opts, tx, Box::new(NoSession), 0);
        let mut rig = Rig { d, out, now: 0, root, ui_drawn: None, ui_hung: false, last_beat: 0, next_window: 100 };
        rig.wait(4_000);
        rig
    }

    fn ui_pid(&self) -> Option<u32> {
        self.d.desktop().pids(UI_KEY).iter().next().copied()
    }

    fn ui(&mut self, m: UiMessage) {
        self.d.handle(Incoming::Ui(m), self.now);
    }

    fn ctl(&mut self, request: CtlRequest) {
        let (reply, rx) = channel();
        self.d.handle(Incoming::ctl(request, reply), self.now);
        let _ = rx.recv();
    }

    /// What the real UI does on its own: a new process draws its window and says ready.
    fn ui_lives(&mut self) {
        let Some(pid) = self.ui_pid() else { return };
        if self.ui_drawn != Some(pid) && !self.ui_hung {
            self.ui_drawn = Some(pid);
            let monitor = self.d.desktop().monitor;
            let desk = self.d.desktop_mut();
            desk.windows.retain(|w| w.window.id != UI_WIN);
            desk.open(UI_WIN, pid, "tenfoot.exe").rect = monitor;
            self.ui(UiMessage::Ready { protocol: PROTOCOL_VERSION, shell: "living-room".into() });
        }
    }

    /// Advances `ms` in 500 ms ticks; the fake UI beats every 2 s unless an app is in front.
    fn wait(&mut self, ms: Millis) {
        let end = self.now + ms;
        while self.now < end {
            self.now += 500;
            self.ui_lives();
            let in_app = matches!(self.d.state(), State::App { .. });
            if self.now - self.last_beat >= 2_000 && !in_app && !self.ui_hung && self.ui_pid().is_some() {
                self.last_beat = self.now;
                self.ui(UiMessage::Heartbeat { frame_ms: 16.0 });
            }
            self.d.tick(self.now);
        }
    }

    fn main_pid(&self, app: &str) -> Option<u32> {
        let pid = self.d.desktop().spawned.iter().rev().find(|s| s.app == app).map(|s| s.pid)?;
        self.d.desktop().pids(app).contains(&pid).then_some(pid)
    }

    /// The app's main process opens its full-screen window.
    fn app_window(&mut self, app: &str) {
        if let Some(pid) = self.main_pid(app) {
            self.next_window += 1;
            let id = self.next_window;
            self.d.desktop_mut().open_sized(id, pid, &format!("{app}.exe"), 1920, 1080);
        }
    }

    /// A launcher stub: the window belongs to a child, then the stub itself ends.
    fn stub_exits(&mut self, app: &str) {
        let Some(pid) = self.main_pid(app) else { return };
        let child = pid + 50_000;
        self.next_window += 1;
        let id = self.next_window;
        let desk = self.d.desktop_mut();
        desk.trees.entry(app.into()).or_default().insert(child);
        desk.open_sized(id, child, &format!("{app}.exe"), 1920, 1080);
        desk.end_process(app, pid);
    }

    fn drain(&mut self) -> Vec<DaemonMessage> {
        self.out.try_iter().collect()
    }

    fn apps_running(&self) -> Vec<String> {
        self.d.desktop().running().into_iter().filter(|a| a != UI_KEY).collect()
    }

    fn ui_window_visible(&self) -> Option<bool> {
        self.d.desktop().windows.iter().find(|w| w.window.id == UI_WIN).map(|w| w.visible)
    }

    /// The rules that hold after every step.
    fn check(&self) -> Result<(), String> {
        let running = self.apps_running();
        if running.len() > 1 {
            return Err(format!("{} apps running at once: {running:?}", running.len()));
        }
        let uis = self.d.desktop().pids(UI_KEY);
        if uis.len() > 1 {
            return Err(format!("{} UI processes: {uis:?}", uis.len()));
        }
        if let State::App { apps } = self.d.state()
            && apps.len() != 1
        {
            return Err(format!("{apps:?} in front"));
        }
        if *self.d.state() == State::Home && self.ui_window_visible() == Some(false) {
            return Err("home, but the UI window is hidden".into());
        }
        Ok(())
    }

    /// Whatever happened, the session finds its way home: Home, apps gone, a UI running.
    fn check_recovers(&mut self) -> Result<(), String> {
        self.ui_hung = false;
        self.d.handle(Incoming::Input(Action::Home), self.now);
        self.wait(FORCE_HOME_AFTER + BACKOFF_MAX + 10_000);
        if *self.d.state() != State::Home {
            return Err(format!("not home after recovering: {:?}", self.d.state()));
        }
        if self.ui_pid().is_none() {
            return Err("no UI running after recovering".into());
        }
        if self.ui_window_visible() != Some(true) {
            return Err("the UI window is not shown after recovering".into());
        }
        if !self.apps_running().is_empty() {
            return Err(format!("apps left running: {:?}", self.apps_running()));
        }
        self.check()
    }
}

fn states(messages: &[DaemonMessage]) -> Vec<SessionState> {
    messages
        .iter()
        .filter_map(|m| if let DaemonMessage::State { state } = m { Some(state.clone()) } else { None })
        .collect()
}

#[test]
fn a_ui_that_crashes_over_and_over_backs_off_to_a_minute_in_safe_theme() {
    let mut r = Rig::new("crashloop");
    let mut delays = Vec::new();
    for _ in 0..10 {
        let before = r.d.desktop().spawned.iter().filter(|s| s.app == UI_KEY).count();
        // Crashes as soon as it starts, before it says ready.
        r.d.desktop_mut().end_tree(UI_KEY, 1);
        r.ui_drawn = r.ui_pid();
        let crashed_at = r.now;
        while r.d.desktop().spawned.iter().filter(|s| s.app == UI_KEY).count() == before {
            r.now += 500;
            r.d.tick(r.now);
            assert!(
                r.now - crashed_at <= BOOT_TIMEOUT + BACKOFF_MAX + 1_000,
                "no restart within the boot time and a minute after {delays:?}: {:?}
{}",
                r.d.state(),
                r.d.log_lines().collect::<Vec<_>>().join(
                    "
"
                )
            );
        }
        delays.push(r.now - crashed_at);
        r.check().unwrap();
    }
    println!("restart delays after each crash (ms): {delays:?}");
    // A UI that dies before it is ready is noticed by the boot timeout (15 s),
    // then restarted after 1, 2, 4 ... 60 s.
    for pair in delays.windows(2) {
        assert!(pair[1] >= pair[0], "the backoff never shrinks while it keeps failing: {delays:?}");
    }
    assert!(*delays.last().unwrap() >= BACKOFF_MAX, "{delays:?}");
    let last = r.d.desktop().spawned.iter().rev().find(|s| s.app == UI_KEY).unwrap();
    assert!(last.args.iter().any(|a| a == SAFE_THEME_FLAG), "safe theme after {SAFE_MODE_AFTER} failures");
    // Once it stays up for a while, the session is home again and the count resets.
    r.wait(70_000);
    assert_eq!(*r.d.state(), State::Home);
    r.check_recovers().unwrap();
}

#[test]
fn a_hung_ui_is_restarted_and_a_hung_ui_behind_an_app_is_left_alone() {
    let mut r = Rig::new("hung");
    let first = r.ui_pid().unwrap();
    r.ui_hung = true;
    r.wait(HEARTBEAT_TIMEOUT + 2_000);
    r.ui_hung = false;
    r.wait(4_000);
    let second = r.ui_pid().unwrap();
    assert_ne!(first, second, "a UI without heartbeat at home is replaced");
    assert_eq!(*r.d.state(), State::Home);

    // With an app in front the UI is hidden and silent: no restart for that.
    r.ui(UiMessage::Launch { app_id: "alpha".into() });
    r.app_window("alpha");
    r.wait(1_000);
    assert!(matches!(r.d.state(), State::App { .. }));
    r.wait(HEARTBEAT_TIMEOUT * 3);
    assert_eq!(r.ui_pid(), Some(second), "the silent UI behind an app is not restarted");
    // Back home, the heartbeat clock starts again: no restart for the silence before.
    r.d.handle(Incoming::Input(Action::Home), r.now);
    r.wait(FORCE_HOME_AFTER + 2_000);
    assert_eq!(*r.d.state(), State::Home);
    assert_eq!(r.ui_pid(), Some(second), "coming home does not count the app's time as silence");
    r.check_recovers().unwrap();
}

#[test]
fn an_app_that_never_shows_a_window_times_out_once() {
    let mut r = Rig::new("nowindow");
    r.drain();
    r.ui(UiMessage::Launch { app_id: "alpha".into() });
    r.wait(LAUNCH_TIMEOUT + FORCE_HOME_AFTER + 2_000);
    let out = r.drain();
    let failures = out.iter().filter(|m| matches!(m, DaemonMessage::LaunchFailed { .. })).count();
    assert_eq!(failures, 1, "one plain message: {out:?}");
    assert_eq!(states(&out).last(), Some(&SessionState::Home));
    assert!(r.apps_running().is_empty());
    r.check_recovers().unwrap();
}

#[test]
fn a_stub_that_exits_while_its_window_lives_is_still_the_app() {
    let mut r = Rig::new("stub");
    r.ui(UiMessage::Launch { app_id: "beta".into() });
    r.stub_exits("beta");
    r.wait(3_000);
    assert!(matches!(r.d.state(), State::App { .. }), "{:?}", r.d.state());
    let out = r.drain();
    assert!(!out.iter().any(|m| matches!(m, DaemonMessage::AppExited { .. })), "the stub's exit is not the app's");
    r.d.handle(Incoming::Input(Action::Home), r.now);
    r.wait(FORCE_HOME_AFTER + 1_000);
    assert_eq!(*r.d.state(), State::Home);
    assert!(r.apps_running().is_empty(), "Home ended the child too");
    r.check_recovers().unwrap();
}

#[test]
fn rapid_launch_home_launch_keeps_one_app_at_a_time() {
    let mut r = Rig::new("rapid");
    for round in 0..20 {
        let (a, b) = (APPS[round % 2], APPS[(round + 1) % 2]);
        r.ui(UiMessage::Launch { app_id: a.into() });
        r.ui(UiMessage::Home);
        r.ui(UiMessage::Launch { app_id: b.into() });
        r.ctl(CtlRequest::Launch { app_id: a.into() });
        r.d.handle(Incoming::Input(Action::Home), r.now);
        r.ui(UiMessage::Launch { app_id: a.into() });
        r.check().unwrap_or_else(|e| panic!("round {round}: {e}"));
        r.wait(500);
        r.check().unwrap_or_else(|e| panic!("round {round}: {e}"));
        r.wait(FORCE_HOME_AFTER);
    }
    r.check_recovers().unwrap();
}

// ----- Random sequences -----

#[derive(Clone, Debug)]
enum Op {
    Launch(usize),
    CtlLaunch(usize),
    UiHome,
    RemoteHome,
    OtherKey,
    AppWindow(usize),
    AppEnds(usize, i32),
    StubExits(usize),
    UiCrashes,
    UiHangs(bool),
    UiReconnects,
    Wait(Millis),
}

fn op() -> impl Strategy<Value = Op> {
    let app = 0..APPS.len();
    prop_oneof![
        3 => app.clone().prop_map(Op::Launch),
        1 => app.clone().prop_map(Op::CtlLaunch),
        2 => Just(Op::UiHome),
        2 => Just(Op::RemoteHome),
        1 => Just(Op::OtherKey),
        3 => app.clone().prop_map(Op::AppWindow),
        2 => (app.clone(), -1..2i32).prop_map(|(a, c)| Op::AppEnds(a, c)),
        1 => app.prop_map(Op::StubExits),
        1 => Just(Op::UiCrashes),
        1 => any::<bool>().prop_map(Op::UiHangs),
        1 => Just(Op::UiReconnects),
        4 => prop_oneof![0..1_000u64, 1_000..25_000u64].prop_map(Op::Wait),
    ]
}

fn run_op(r: &mut Rig, op: &Op) {
    match op {
        Op::Launch(a) => r.ui(UiMessage::Launch { app_id: APPS[*a].into() }),
        Op::CtlLaunch(a) => r.ctl(CtlRequest::Launch { app_id: APPS[*a].into() }),
        Op::UiHome => r.ui(UiMessage::Home),
        Op::RemoteHome => r.d.handle(Incoming::Input(Action::Home), r.now),
        Op::OtherKey => r.d.handle(Incoming::Input(Action::Down), r.now),
        Op::AppWindow(a) => r.app_window(APPS[*a]),
        Op::AppEnds(a, code) => {
            if r.main_pid(APPS[*a]).is_some() {
                r.d.desktop_mut().end_tree(APPS[*a], *code);
            }
        }
        Op::StubExits(a) => r.stub_exits(APPS[*a]),
        Op::UiCrashes => {
            r.d.desktop_mut().end_tree(UI_KEY, 1);
            r.d.desktop_mut().windows.retain(|w| w.window.id != UI_WIN);
        }
        Op::UiHangs(on) => r.ui_hung = *on,
        Op::UiReconnects => {
            r.d.handle(Incoming::UiDisconnected, r.now);
            r.d.handle(Incoming::UiConnected, r.now);
            if !r.ui_hung {
                r.ui(UiMessage::Ready { protocol: PROTOCOL_VERSION, shell: "living-room".into() });
            }
        }
        Op::Wait(ms) => r.wait(*ms),
    }
    // Messages the daemon sends between steps are not part of the check.
    r.drain();
}

#[test]
fn random_sessions_keep_one_app_one_ui_and_always_find_home() {
    let mut runner = runner(400);
    let result = runner.run(&prop::collection::vec(op(), 1..60), |ops| {
        let mut r = Rig::new("random");
        for (i, op) in ops.iter().enumerate() {
            run_op(&mut r, op);
            r.check().map_err(|e| TestCaseError::fail(format!("after step {i} ({op:?}): {e}")))?;
        }
        r.check_recovers().map_err(|e| TestCaseError::fail(format!("recovering: {e}")))?;
        Ok(())
    });
    if let Err(e) = result {
        panic!("{e}");
    }
}
