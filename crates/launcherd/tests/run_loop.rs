//! The daemon's run loop on the fake desktop with a fake clock: the session
//! state machine, the watchdog, feature C and the IPC seam working together.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, channel};

use launcher_core::apps::{AppEntry, BrowserChoice, FullscreenMode, Launch, ProfileMode, UserAgent, WindowMode};
use launcher_core::browsers::BrowserKind;
use launcher_core::config::{ConfigPaths, TemperatureUnit};
use launcher_core::protocol::{
    Action, ConfigFile, CtlRequest, CtlResponse, DaemonMessage, InstallChoice, PROTOCOL_VERSION, SessionState,
    SetupEvent, SetupRequest, ThemeRequest, UiMessage, WeatherRequest,
};
use launcherd::ipc::Incoming;
use launcherd::platform::fake::windows::{Call, FakeDesktop};
use launcherd::platform::{AppProcesses, FullscreenControl, WindowSystem};
use launcherd::setup::FakeScripts;
use launcherd::state::{CLOSE_GRACE, Millis, State};
use launcherd::supervisor::{
    Clock, Daemon, FORCE_HOME_AFTER, NoSession, Options, SAFE_THEME_FLAG, SETUP_FLAG, Services, UI_KEY, UiCommand,
    run_loop,
};
use launcherd::watchdog::WindowId;

const UI_WIN: WindowId = 1;

struct Rig {
    d: Daemon<FakeDesktop>,
    out: Receiver<DaemonMessage>,
    now: Millis,
    root: PathBuf,
}

impl Drop for Rig {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn program(id: &str, mode: FullscreenMode) -> AppEntry {
    AppEntry {
        schema: 1,
        id: id.into(),
        name: id.into(),
        launch: Launch::Program { command: format!("{id}.exe"), args: vec![], working_dir: None },
        icon: Default::default(),
        tile: Default::default(),
        fullscreen: mode,
        keep_open: false,
        start_hidden: false,
    }
}

fn website(id: &str, browser: BrowserChoice) -> AppEntry {
    AppEntry {
        launch: Launch::Website {
            url: "https://www.youtube.com/tv".into(),
            browser,
            window_mode: WindowMode::Fullscreen,
            user_agent: UserAgent::Television,
            profile: ProfileMode::Separate,
            installed_app_id: None,
            block_ads: None,
        },
        ..program(id, FullscreenMode::Auto)
    }
}

impl Rig {
    fn new(name: &str, apps: &[AppEntry], browsers: &[(BrowserKind, &str)]) -> Rig {
        Rig::build(name, apps, browsers, vec![], false, Vec::new())
    }

    /// Every browser on the PC too old for streaming sites.
    fn with_too_old(name: &str, apps: &[AppEntry], too_old: Vec<(BrowserKind, u32)>) -> Rig {
        Rig::build(name, apps, &[], vec![], false, too_old)
    }

    fn with_ui_args(name: &str, apps: &[AppEntry], browsers: &[(BrowserKind, &str)], ui_args: Vec<String>) -> Rig {
        Rig::build(name, apps, browsers, ui_args, false, Vec::new())
    }

    /// TV-only mode on (config.json `shellMode`): Tenfoot keeps the screen.
    fn tv_only(name: &str) -> Rig {
        Rig::build(name, &[], &[], vec![], true, Vec::new())
    }

    fn build(
        name: &str,
        apps: &[AppEntry],
        browsers: &[(BrowserKind, &str)],
        ui_args: Vec<String>,
        tv_only: bool,
        too_old: Vec<(BrowserKind, u32)>,
    ) -> Rig {
        let root = std::env::temp_dir().join(format!("tvl-runloop-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let paths = ConfigPaths::new(&root);
        for app in apps {
            paths.save_app(app).unwrap();
        }
        if tv_only {
            let mut config = paths.load_config().unwrap();
            config.shell_mode = true;
            paths.save_config(&config).unwrap();
        }
        let opts = Options {
            paths,
            profiles_root: root.join("profiles"),
            ui: UiCommand { program: "tenfoot.exe".into(), args: ui_args },
            browsers: browsers.iter().map(|(k, p)| (*k, PathBuf::from(p))).collect::<HashMap<_, _>>(),
            too_old,
            echo_log: false,
        };
        let (tx, out) = channel();
        let d = Daemon::new(FakeDesktop::new(), opts, tx, Box::new(NoSession), 0);
        let mut rig = Rig { d, out, now: 0, root };
        rig.ui_appears();
        rig.ui(UiMessage::Ready { protocol: PROTOCOL_VERSION, shell: "living-room".into() });
        // Past the UI's start allowance, so rules 1 and 6 are watching.
        rig.wait(4_000);
        rig.drain();
        rig
    }

    fn ui_pid(&self) -> u32 {
        *self.d.desktop().pids(UI_KEY).iter().next().expect("UI running")
    }

    /// The UI's process draws its window.
    fn ui_appears(&mut self) {
        let pid = self.ui_pid();
        let monitor = self.d.desktop().monitor;
        let desk = self.d.desktop_mut();
        desk.windows.retain(|w| w.window.id != UI_WIN);
        desk.open(UI_WIN, pid, "tenfoot.exe").rect = monitor;
        self.tick();
    }

    fn ui(&mut self, m: UiMessage) {
        self.d.handle(Incoming::Ui(m), self.now);
    }

    fn ctl(&mut self, request: CtlRequest) -> CtlResponse {
        let (reply, rx) = channel();
        self.d.handle(Incoming::ctl(request, reply), self.now);
        rx.recv().unwrap()
    }

    fn tick(&mut self) {
        self.d.tick(self.now);
    }

    /// Advances `ms`, ticking every 500 ms, with a heartbeat every 2 s.
    fn wait(&mut self, ms: Millis) {
        let end = self.now + ms;
        while self.now < end {
            self.now += 500;
            if self.now.is_multiple_of(2_000) && *self.d.state() == State::Home {
                self.ui(UiMessage::Heartbeat { frame_ms: 16.0 });
            }
            self.tick();
        }
    }

    fn drain(&mut self) -> Vec<DaemonMessage> {
        self.out.try_iter().collect()
    }

    fn app_pid(&self, app: &str) -> u32 {
        self.d.desktop().spawned.iter().rev().find(|s| s.app == app).unwrap().pid
    }

    fn calls(&self) -> &[Call] {
        &self.d.desktop().calls
    }
}

fn states(messages: &[DaemonMessage]) -> Vec<SessionState> {
    messages
        .iter()
        .filter_map(|m| match m {
            DaemonMessage::State { state } => Some(state.clone()),
            _ => None,
        })
        .collect()
}

#[test]
fn boots_starts_the_ui_and_goes_home() {
    let mut r = Rig::new("boot", &[], &[]);
    assert_eq!(*r.d.state(), State::Home);
    assert_eq!(r.d.desktop().spawned[0].app, UI_KEY);
    assert!(r.calls().contains(&Call::Raise(UI_WIN)));
    // Quiet at home with heartbeats.
    r.wait(30_000);
    assert_eq!(*r.d.state(), State::Home);
    assert_eq!(r.d.desktop().spawned.len(), 1, "no restarts");
    let status = r.ctl(CtlRequest::Status).status.unwrap();
    assert_eq!(status.state, SessionState::Home);
    assert!(status.running.is_empty());
    assert!(!status.safe_theme);
    assert!(status.foreground.unwrap().contains("tenfoot.exe"));
}

#[test]
fn wake_while_an_app_is_open_respects_the_setting() {
    let mut r = Rig::new("wake", &[program("game", FullscreenMode::Auto)], &[]);
    r.ui(UiMessage::HomeAfterWake { on: false });
    r.ui(UiMessage::Launch { app_id: "game".into() });
    let pid = r.app_pid("game");
    r.wait(1_000);
    r.d.desktop_mut().open_sized(50, pid, "game.exe", 1024, 768);
    r.wait(500);
    r.d.desktop().resumed.set(true);
    r.tick();
    assert!(matches!(r.d.state(), State::App { .. }));
    assert_eq!(r.d.desktop().foreground, Some(50));
    r.ui(UiMessage::HomeAfterWake { on: true });
    r.tick();
    assert!(matches!(r.d.state(), State::App { .. }), "ignore an old wake");
    r.drain();
    r.d.desktop().resumed.set(true);
    r.tick();
    assert!(matches!(r.d.state(), State::Returning { .. }));
    assert!(r.calls().contains(&Call::Close(50)));
    r.wait(CLOSE_GRACE + 1_000);
    assert_eq!(*r.d.state(), State::Home);
    assert_eq!(r.d.desktop().foreground, Some(UI_WIN));
    assert_eq!(r.drain().iter().filter(|m| matches!(m, DaemonMessage::Input { action: Action::Home })).count(), 1);
}

#[test]
fn launch_fullscreen_home_and_back() {
    let mut r = Rig::new("cycle", &[program("game", FullscreenMode::Auto)], &[]);
    r.ui(UiMessage::Launch { app_id: "game".into() });
    assert!(matches!(r.d.state(), State::Launching { .. }));
    let pid = r.app_pid("game");
    r.wait(1_000);
    r.d.desktop_mut().open_sized(50, pid, "game.exe", 1024, 768);
    r.wait(500);
    assert_eq!(*r.d.state(), State::App { apps: vec!["game".into()] });
    assert!(r.calls().contains(&Call::SetVisible(UI_WIN, false)), "UI hidden");
    assert!(r.calls().contains(&Call::Borderless(50)));
    assert!(r.calls().contains(&Call::Taskbar(true)));
    assert_eq!(r.d.desktop().foreground, Some(50));
    let m = r.drain();
    assert!(states(&m).contains(&SessionState::App { app_ids: vec!["game".into()] }), "{m:?}");

    // Home from the remote: graceful close, then the whole tree after 3 s.
    assert!(r.ctl(CtlRequest::Inject { action: Action::Home }).ok);
    assert!(matches!(r.d.state(), State::Returning { .. }));
    assert!(r.calls().contains(&Call::Close(50)));
    r.wait(CLOSE_GRACE + 500);
    assert!(r.calls().contains(&Call::Kill("game".into())));
    r.wait(500);
    assert_eq!(*r.d.state(), State::Home);
    assert!(r.calls().contains(&Call::SetVisible(UI_WIN, true)));
    assert!(r.calls().contains(&Call::Taskbar(false)));
    assert_eq!(r.d.desktop().foreground, Some(UI_WIN));
    assert_eq!(states(&r.drain()).last(), Some(&SessionState::Home));
}

/// Audit 19 December, #5: a request that waited in the queue past the time
/// `launcherctl` waits for its answer was already reported as failed; it is
/// dropped, never carried out late.
#[test]
fn a_control_request_that_waited_too_long_is_dropped() {
    let mut r = Rig::new("ctl-late", &[program("game", FullscreenMode::Auto)], &[]);
    let (reply, answers) = channel();
    let deadline = std::time::Instant::now() - std::time::Duration::from_millis(1);
    let late = Incoming::Ctl { request: CtlRequest::Launch { app_id: "game".into() }, reply, deadline };
    r.d.handle(late, r.now);
    assert!(answers.try_recv().is_err(), "nobody waits for the answer any more");
    assert!(!r.d.desktop().spawned.iter().any(|s| s.app == "game"), "the late launch did not start");
    assert_eq!(*r.d.state(), State::Home);
    assert!(r.ctl(CtlRequest::Launch { app_id: "game".into() }).ok, "a request in time still works");
    assert!(r.d.desktop().spawned.iter().any(|s| s.app == "game"));
}

#[test]
fn an_app_that_closes_itself_returns_home() {
    let mut r = Rig::new("selfexit", &[program("game", FullscreenMode::Auto)], &[]);
    r.ctl(CtlRequest::Launch { app_id: "game".into() });
    let pid = r.app_pid("game");
    r.d.desktop_mut().open_sized(50, pid, "game.exe", 1024, 768);
    r.wait(1_000);
    r.d.desktop_mut().end_tree("game", 0);
    r.wait(1_000);
    assert_eq!(*r.d.state(), State::Home);
    let m = r.drain();
    assert!(
        m.iter().any(|x| matches!(x, DaemonMessage::AppExited { app_id, code: Some(0) } if app_id == "game")),
        "{m:?}"
    );
}

/// Review 12 December, #2: the UI's "Still open" follows the daemon's running
/// set, so a change to it is said without being asked (launch and exit).
#[test]
fn the_running_apps_are_said_whenever_they_change() {
    let running = |m: &[DaemonMessage]| -> Vec<Vec<String>> {
        m.iter()
            .filter_map(|x| match x {
                DaemonMessage::Running { app_ids, .. } => Some(app_ids.clone()),
                _ => None,
            })
            .collect()
    };
    let mut r = Rig::new("runningsaid", &[program("game", FullscreenMode::Auto)], &[]);
    r.ctl(CtlRequest::Launch { app_id: "game".into() });
    let pid = r.app_pid("game");
    r.d.desktop_mut().open_sized(50, pid, "game.exe", 1024, 768);
    r.wait(1_000);
    let m = r.drain();
    assert_eq!(running(&m), vec![vec!["game".to_string()]], "said once when it starts: {m:?}");
    r.wait(2_000);
    assert!(running(&r.drain()).is_empty(), "nothing changed, nothing said");
    r.d.desktop_mut().end_tree("game", 0);
    r.wait(1_000);
    let m = r.drain();
    assert_eq!(running(&m), vec![Vec::<String>::new()], "said once when it ends: {m:?}");
}

/// Second review 12 December, #1: asking which apps run may cost a process
/// snapshot, so a tick asks once, also on a tick where the list changed.
#[test]
fn a_tick_asks_once_which_apps_run() {
    let mut r = Rig::new("runningonce", &[program("game", FullscreenMode::Auto)], &[]);
    r.wait(1_000);
    r.ctl(CtlRequest::Launch { app_id: "game".into() });
    let before = r.d.desktop().running_looks.get();
    r.wait(500);
    assert!(running_of(&r.drain()).iter().any(|ids| ids == &vec!["game".to_string()]), "the change is said");
    assert_eq!(r.d.desktop().running_looks.get() - before, 1, "one look on the tick that said the change");
    let before = r.d.desktop().running_looks.get();
    r.wait(2_000);
    assert_eq!(r.d.desktop().running_looks.get() - before, 4, "one look per quiet tick");
}

/// Second review 12 December, #4: an app that hands over to a process outside
/// its tree (Spotify from the Store) stays "running" while its window is open,
/// so its "Still open" never flickers off a second after it starts.
#[test]
fn an_app_that_hands_over_outside_its_tree_stays_running() {
    let store = AppEntry {
        launch: Launch::StoreApp { app_user_model_id: "Contoso.Music_abc!App".into() },
        ..program("music", FullscreenMode::Auto)
    };
    let mut r = Rig::new("store-running", &[store], &[]);
    r.ctl(CtlRequest::Launch { app_id: "music".into() });
    r.wait(500);
    r.d.desktop_mut().end_tree("music", 0);
    r.wait(1_000);
    r.d.desktop_mut().open_sized(72, 7_200, "music.exe", 1200, 800);
    r.wait(2_000);
    assert_eq!(*r.d.state(), State::App { apps: vec!["music".into()] });
    let said = running_of(&r.drain());
    assert!(!said.is_empty(), "said at least once");
    assert!(said.iter().all(|ids| ids == &vec!["music".to_string()]), "never said as ended: {said:?}");
}

/// Owner, 12 December: two website apps that share one browser profile run in
/// one browser, so the browser's processes count for both. Only the tile that
/// started the browser last says "Still open".
#[test]
fn a_shared_browser_profile_is_still_open_for_the_last_app_only() {
    let shared = |id: &str| {
        let mut app = website(id, BrowserChoice::Auto);
        if let Launch::Website { profile, .. } = &mut app.launch {
            *profile = ProfileMode::Shared("family".into());
        }
        app
    };
    let mut r = Rig::new(
        "sharedprofile",
        &[shared("yt"), shared("tv"), website("solo", BrowserChoice::Auto)],
        &[(BrowserKind::Edge, "msedge.exe")],
    );
    r.ctl(CtlRequest::Launch { app_id: "yt".into() });
    let pid = r.app_pid("yt");
    r.d.desktop_mut().open_sized(80, pid, "msedge.exe", 1920, 1080);
    r.wait(1_000);
    // Back home with the browser left open (its own launcher process ended).
    r.d.desktop_mut().end_tree("yt", 0);
    r.wait(1_000);
    assert_eq!(*r.d.state(), State::Home);
    r.ctl(CtlRequest::Launch { app_id: "tv".into() });
    let tv = r.app_pid("tv");
    r.d.desktop_mut().open_sized(81, tv, "msedge.exe", 1920, 1080);
    // The shared browser's processes match yt's profile too.
    r.d.desktop_mut().trees.entry("yt".into()).or_default().insert(tv);
    r.wait(1_000);
    let said = running_of(&r.drain());
    assert_eq!(said.last(), Some(&vec!["tv".to_string()]), "only the app that opened the browser last: {said:?}");
}

fn running_of(m: &[DaemonMessage]) -> Vec<Vec<String>> {
    m.iter()
        .filter_map(|x| match x {
            DaemonMessage::Running { app_ids, .. } => Some(app_ids.clone()),
            _ => None,
        })
        .collect()
}

/// Review 12 December, #7: a UI that starts again after the music stopped is
/// told that nothing plays, so an old song card never stays.
#[test]
fn a_new_ui_is_told_when_nothing_plays() {
    let mut r = Rig::new("nothingplays", &[], &[]);
    r.ui(UiMessage::Ready { protocol: PROTOCOL_VERSION, shell: "living-room".into() });
    let m = r.drain();
    assert!(m.contains(&DaemonMessage::NowPlaying { session: None }), "{m:?}");
}

#[test]
fn a_launcher_process_that_exits_after_starting_its_game_is_not_an_exit() {
    let mut r = Rig::new("handover", &[program("launcher", FullscreenMode::Auto)], &[]);
    r.ctl(CtlRequest::Launch { app_id: "launcher".into() });
    let pid = r.app_pid("launcher");
    r.d.desktop_mut().trees.get_mut("launcher").unwrap().insert(9_999);
    r.d.desktop_mut().open_sized(50, pid, "launcher.exe", 500, 300);
    r.wait(2_000);
    r.d.desktop_mut().open_sized(51, 9_999, "game.exe", 1280, 720);
    r.wait(500);
    r.d.desktop_mut().end_process("launcher", pid);
    r.wait(3_000);
    assert_eq!(*r.d.state(), State::App { apps: vec!["launcher".into()] });
    assert_eq!(r.d.takeover().target(), Some(("launcher", 51)));
    assert!(r.d.desktop().is_fullscreen(51));
}

#[test]
fn website_uses_the_browser_profile_and_falls_back_when_the_choice_is_missing() {
    let mut r =
        Rig::new("web", &[website("youtube", BrowserChoice::Edge)], &[(BrowserKind::Brave, r"C:\Brave\brave.exe")]);
    r.ctl(CtlRequest::Launch { app_id: "youtube".into() });
    let s = r.d.desktop().spawned.last().unwrap().clone();
    assert_eq!(s.program, PathBuf::from(r"C:\Brave\brave.exe"));
    assert!(s.args.iter().any(|a| a == "--app=https://www.youtube.com/tv"));
    assert!(s.args.iter().any(|a| a == "--start-fullscreen"));
    assert!(s.args.iter().any(|a| a.starts_with("--user-data-dir=") && a.ends_with("youtube-brave")));
    assert!(s.args.iter().any(|a| a == "--window-size=1920,1080"));
    assert!(r.d.log_lines().any(|l| l.contains("Edge is not installed")));
}

/// Brother, 9 December: once Brave is there, website tiles use it (it blocks
/// ads); Edge stands in only when Brave and Chrome are missing.
#[test]
fn an_automatic_website_prefers_brave_over_edge() {
    let browsers = [(BrowserKind::Edge, r"C:\Edge\msedge.exe"), (BrowserKind::Brave, r"C:\Brave\brave.exe")];
    let mut r = Rig::new("brave-first", &[website("youtube", BrowserChoice::Auto)], &browsers);
    r.ctl(CtlRequest::Launch { app_id: "youtube".into() });
    let s = r.d.desktop().spawned.last().unwrap().clone();
    assert_eq!(s.program, PathBuf::from(r"C:\Brave\brave.exe"));
}

/// Helium comes before Brave (owner's benchmark, 12 December 2026), but a
/// site already signed in under Brave stays there.
#[test]
fn an_automatic_website_prefers_helium_and_keeps_a_brave_sign_in() {
    let browsers = [
        (BrowserKind::Edge, r"C:\Edge\msedge.exe"),
        (BrowserKind::Brave, r"C:\Brave\brave.exe"),
        (BrowserKind::Helium, r"C:\imput\Helium\Application\chrome.exe"),
    ];
    let apps = [website("youtube", BrowserChoice::Auto), website("netflix", BrowserChoice::Auto)];
    let mut r = Rig::new("brave-signed-in", &apps, &browsers);
    std::fs::create_dir_all(r.root.join("profiles").join("youtube-brave")).unwrap();
    r.ctl(CtlRequest::Launch { app_id: "youtube".into() });
    let s = r.d.desktop().spawned.last().unwrap().clone();
    assert_eq!(s.program, PathBuf::from(r"C:\Brave\brave.exe"), "signed in under Brave: stays in Brave");

    let mut r = Rig::new("helium-first", &apps, &browsers);
    r.ctl(CtlRequest::Launch { app_id: "netflix".into() });
    let s = r.d.desktop().spawned.last().unwrap().clone();
    assert_eq!(s.program, PathBuf::from(r"C:\imput\Helium\Application\chrome.exe"), "new: Helium");
    assert!(s.args.iter().any(|a| a.ends_with("netflix-helium")), "{:?}", s.args);
}

/// Review #1: installing Brave must not sign the family out. A site that
/// already has an Edge profile folder (signed in there) stays in Edge; a site
/// never opened before gets Brave.
#[test]
fn an_automatic_website_keeps_the_browser_it_is_signed_in_with() {
    let browsers = [(BrowserKind::Edge, r"C:\Edge\msedge.exe"), (BrowserKind::Brave, r"C:\Brave\brave.exe")];
    let apps = [website("youtube", BrowserChoice::Auto), website("netflix", BrowserChoice::Auto)];
    let mut r = Rig::new("keep-profile", &apps, &browsers);
    std::fs::create_dir_all(r.root.join("profiles").join("youtube-edge")).unwrap();
    r.ctl(CtlRequest::Launch { app_id: "youtube".into() });
    let s = r.d.desktop().spawned.last().unwrap().clone();
    assert_eq!(s.program, PathBuf::from(r"C:\Edge\msedge.exe"), "signed in under Edge: stays in Edge");
    assert!(s.args.iter().any(|a| a.ends_with("youtube-edge")), "{:?}", s.args);

    let mut r = Rig::new("fresh-profile", &apps, &browsers);
    r.ctl(CtlRequest::Launch { app_id: "netflix".into() });
    assert_eq!(r.d.desktop().spawned.last().unwrap().program, PathBuf::from(r"C:\Brave\brave.exe"), "new: Brave");
}

/// Find a picture online (owner, 20 December 2026): nothing is sent before
/// the person says OK; the OK is saved once and the tile menu hears it.
/// (No search after the OK here: the tests never use the real network.)
#[test]
fn online_pictures_wait_for_the_ok_and_remember_it() {
    use launcher_core::icons::requests::{IconsReply, IconsRequest};
    let apps = [website("stremio", BrowserChoice::Auto)];
    let mut r = Rig::new("online-ok", &apps, &[]);
    let describe = |r: &mut Rig| {
        r.ui(UiMessage::Icons { request: IconsRequest::Describe { app_id: "stremio".into() } });
        r.drain().into_iter().find_map(|m| match m {
            DaemonMessage::Icons { reply: IconsReply::Tile { online_pictures, .. } } => Some(online_pictures),
            _ => None,
        })
    };
    assert_eq!(describe(&mut r), Some(false));
    r.ui(UiMessage::Icons { request: IconsRequest::Search { query: "film".into() } });
    let found = r.drain().into_iter().find_map(|m| match m {
        DaemonMessage::Icons { reply: IconsReply::Found { query, icons, reachable } } => {
            Some((query, icons, reachable))
        }
        _ => None,
    });
    assert_eq!(found, Some(("film".into(), Vec::new(), false)), "before the OK nothing is searched");
    assert!(!ConfigPaths::new(&r.root).load_config().unwrap().online_pictures);

    r.ui(UiMessage::Icons { request: IconsRequest::AllowOnline });
    assert!(ConfigPaths::new(&r.root).load_config().unwrap().online_pictures, "the OK is saved");
    assert_eq!(describe(&mut r), Some(true), "and asked only once");
}

/// The tile menu's "Browser": Describe offers Automatic and the browsers
/// here (in Auto's order); the choice is saved in the app file and used.
#[test]
fn an_added_program_gets_its_picture_at_once_and_a_website_is_not_looked_up() {
    let mut r = Rig::new("added-icon", &[], &[]);
    let mut kodi = program("kodi", FullscreenMode::Auto);
    kodi.name = "Kodi".into();
    r.ui(UiMessage::AddApp { app: Box::new(kodi), row_id: None });
    r.ui(UiMessage::AddApp { app: Box::new(website("site", BrowserChoice::Auto)), row_id: None });
    let icon = |id: &str| -> Option<launcher_core::apps::ResolvedIcon> {
        let file = ConfigPaths::new(&r.root).app_file(id);
        launcher_core::config::read_json::<AppEntry>(&file).unwrap().unwrap().icon.resolved
    };
    assert!(icon("kodi").is_some());
    assert!(icon("site").is_none());
}

#[test]
fn a_website_tile_chooses_its_browser() {
    use launcher_core::icons::requests::{IconsReply, IconsRequest};
    let browsers = [(BrowserKind::Edge, r"C:\Edge\msedge.exe"), (BrowserKind::Brave, r"C:\Brave\brave.exe")];
    let apps = [website("stremio", BrowserChoice::Auto), program("game", FullscreenMode::Auto)];
    let mut r = Rig::new("choose-browser", &apps, &browsers);
    r.ui(UiMessage::Icons { request: IconsRequest::Describe { app_id: "stremio".into() } });
    let offered = r.drain().into_iter().find_map(|m| match m {
        DaemonMessage::Icons { reply: IconsReply::Tile { browser, browsers, .. } } => Some((browser, browsers)),
        _ => None,
    });
    assert_eq!(
        offered,
        Some((Some(BrowserChoice::Auto), vec![BrowserChoice::Auto, BrowserChoice::Brave, BrowserChoice::Edge]))
    );
    r.ui(UiMessage::Icons { request: IconsRequest::Describe { app_id: "game".into() } });
    let program_offer = r.drain().into_iter().find_map(|m| match m {
        DaemonMessage::Icons { reply: IconsReply::Tile { browser, browsers, .. } } => Some((browser, browsers)),
        _ => None,
    });
    assert_eq!(program_offer, Some((None, vec![])), "a program has no browser");

    r.ui(UiMessage::SetAppBrowser { app_id: "stremio".into(), browser: BrowserChoice::Edge });
    assert!(r.drain().contains(&DaemonMessage::ConfigChanged { what: ConfigFile::Apps }));
    r.ui(UiMessage::Launch { app_id: "stremio".into() });
    assert_eq!(r.d.desktop().spawned.last().unwrap().program, PathBuf::from(r"C:\Edge\msedge.exe"));
    // A program refuses, plainly.
    r.ui(UiMessage::SetAppBrowser { app_id: "game".into(), browser: BrowserChoice::Edge });
    assert!(
        r.drain().iter().any(
            |m| matches!(m, DaemonMessage::Notice { message } if message.starts_with("The browser was not changed"))
        )
    );
}

/// Brother's report (12 December 2026): Pluto TV said "Error Code 3304"
/// because Helium and Brave block its adverts. A site Tenfoot's list says
/// refuses ad blockers opens with blocking off: Automatic skips Helium (its
/// blocker cannot be turned off) and Brave gets Shields down for the site in
/// the tile's own profile. "Block adverts" in the tile menu changes it.
#[test]
fn a_site_that_refuses_ad_blockers_opens_without_blocking() {
    use launcher_core::icons::requests::{IconsReply, IconsRequest};
    let pluto = AppEntry {
        launch: Launch::Website {
            url: "https://pluto.tv/live-tv".into(),
            browser: BrowserChoice::Auto,
            window_mode: WindowMode::Fullscreen,
            user_agent: UserAgent::Television,
            profile: ProfileMode::Separate,
            installed_app_id: None,
            block_ads: None,
        },
        ..program("pluto-tv", FullscreenMode::Auto)
    };
    let describe = |r: &mut Rig, id: &str| {
        r.ui(UiMessage::Icons { request: IconsRequest::Describe { app_id: id.into() } });
        r.drain().into_iter().find_map(|m| match m {
            DaemonMessage::Icons { reply: IconsReply::Tile { block_ads, browsers, .. } } => Some((block_ads, browsers)),
            _ => None,
        })
    };
    let both = [(BrowserKind::Helium, r"C:\Helium\chrome.exe"), (BrowserKind::Brave, r"C:\Brave\brave.exe")];
    let mut r = Rig::new("refuses-ad-blockers", &[pluto.clone(), website("youtube", BrowserChoice::Auto)], &both);
    assert_eq!(describe(&mut r, "pluto-tv").unwrap().0, Some(false));
    assert_eq!(describe(&mut r, "youtube").unwrap().0, Some(true), "other sites keep blocking");
    assert_eq!(describe(&mut r, "game"), None);
    r.ui(UiMessage::Launch { app_id: "pluto-tv".into() });
    assert_eq!(r.d.desktop().spawned.last().unwrap().program, PathBuf::from(r"C:\Brave\brave.exe"));
    let prefs = r.root.join("profiles").join("pluto-tv-brave").join("Default").join("Preferences");
    let text = std::fs::read_to_string(&prefs).expect("Brave's settings for the tile");
    assert!(text.contains("[*.]pluto.tv,*"), "Shields down for Pluto TV: {text}");

    // Turned back on in the tile menu: saved, and said so.
    r.ui(UiMessage::SetAppBlockAds { app_id: "pluto-tv".into(), block: true });
    assert!(r.drain().contains(&DaemonMessage::ConfigChanged { what: ConfigFile::Apps }));
    assert_eq!(describe(&mut r, "pluto-tv").unwrap().0, Some(true));

    // Only Helium: it still opens there (the menu says Helium blocks anyway).
    let mut h = Rig::new("refuses-ad-blockers-helium", &[pluto], &both[..1]);
    assert_eq!(describe(&mut h, "pluto-tv"), Some((Some(false), vec![BrowserChoice::Auto, BrowserChoice::Helium])));
    h.ui(UiMessage::Launch { app_id: "pluto-tv".into() });
    assert_eq!(h.d.desktop().spawned.last().unwrap().program, PathBuf::from(r"C:\Helium\chrome.exe"));
}

/// Owner, 12 December 2026: LibreWolf and Waterfox are browsers Tenfoot
/// recognises. A tile can choose either (each gets its own Firefox-style
/// profile folder); Automatic still prefers the Chromium browsers and uses
/// one of them only when nothing else is there.
#[test]
fn librewolf_and_waterfox_are_browsers_tenfoot_knows() {
    use launcher_core::icons::requests::{IconsReply, IconsRequest};
    let browsers = [
        (BrowserKind::Edge, r"C:\Edge\msedge.exe"),
        (BrowserKind::LibreWolf, r"C:\LibreWolf\librewolf.exe"),
        (BrowserKind::Waterfox, r"C:\Waterfox\waterfox.exe"),
    ];
    let apps = [
        website("youtube", BrowserChoice::LibreWolf),
        website("netflix", BrowserChoice::Waterfox),
        website("tubi", BrowserChoice::Auto),
    ];
    let mut r = Rig::new("gecko-browsers", &apps, &browsers);
    r.ui(UiMessage::Icons { request: IconsRequest::Describe { app_id: "tubi".into() } });
    let choices = r.drain().into_iter().find_map(|m| match m {
        DaemonMessage::Icons { reply: IconsReply::Tile { browsers, .. } } => Some(browsers),
        _ => None,
    });
    assert_eq!(
        choices,
        Some(vec![BrowserChoice::Auto, BrowserChoice::Edge, BrowserChoice::LibreWolf, BrowserChoice::Waterfox])
    );
    r.ctl(CtlRequest::Launch { app_id: "youtube".into() });
    let s = r.d.desktop().spawned.last().unwrap().clone();
    assert_eq!(s.program, PathBuf::from(r"C:\LibreWolf\librewolf.exe"));
    assert_eq!(s.args[0], "-profile");
    assert!(s.args[1].ends_with("youtube-librewolf"), "{:?}", s.args);
    let mut r = Rig::new("gecko-waterfox", &apps, &browsers);
    r.ctl(CtlRequest::Launch { app_id: "netflix".into() });
    let s = r.d.desktop().spawned.last().unwrap().clone();
    assert_eq!(s.program, PathBuf::from(r"C:\Waterfox\waterfox.exe"));

    let mut r = Rig::new("gecko-auto", &apps, &browsers);
    r.ctl(CtlRequest::Launch { app_id: "tubi".into() });
    assert_eq!(r.d.desktop().spawned.last().unwrap().program, PathBuf::from(r"C:\Edge\msedge.exe"));
    let mut r = Rig::new("gecko-only", &apps, &browsers[1..]);
    r.ctl(CtlRequest::Launch { app_id: "tubi".into() });
    assert_eq!(r.d.desktop().spawned.last().unwrap().program, PathBuf::from(r"C:\LibreWolf\librewolf.exe"));
}

/// Brother's report (12 December 2026): a site opened in a Windows Edge too
/// old for it. Too-old browsers are never used (`find_browsers` leaves them
/// out); when nothing else is there, the failure says so and how to fix it.
#[test]
fn only_browsers_too_old_means_a_plain_how_to_fix() {
    let mut r = Rig::with_too_old("too-old", &[website("stremio", BrowserChoice::Auto)], vec![(BrowserKind::Edge, 95)]);
    r.ui(UiMessage::Launch { app_id: "stremio".into() });
    assert_eq!(*r.d.state(), State::Home);
    let started: Vec<PathBuf> = r.d.desktop().spawned.iter().map(|s| s.program.clone()).collect();
    assert_eq!(started, [PathBuf::from("tenfoot.exe")], "only Tenfoot's screen: no browser is started");
    let m = r.drain();
    let failures: Vec<&String> = m
        .iter()
        .filter_map(|x| match x {
            DaemonMessage::LaunchFailed { message, .. } => Some(message),
            _ => None,
        })
        .collect();
    assert_eq!(failures, [&launcher_core::sentences::browsers_too_old()], "{m:?}");
    assert_eq!(
        launcherd::supervisor::too_old_what(&[(BrowserKind::Edge, 95)]),
        "a web browser new enough for streaming sites (Microsoft Edge 95 is too old)"
    );
}

/// Brother's report (12 December 2026): a site's pop-up took the screen and
/// the remote could not get back. Home closes the pop-up and brings the site
/// back; the next Home goes home.
#[test]
fn home_first_closes_a_websites_pop_up() {
    let browsers = [(BrowserKind::Brave, r"C:\Brave\brave.exe")];
    let mut r = Rig::new("popup", &[website("catflix", BrowserChoice::Auto)], &browsers);
    r.ui(UiMessage::Launch { app_id: "catflix".into() });
    let pid = r.app_pid("catflix");
    r.wait(1_000);
    r.d.desktop_mut().open_sized(50, pid, "brave.exe", 1920, 1080);
    r.wait(500);
    assert_eq!(*r.d.state(), State::App { apps: vec!["catflix".into()] });
    // An advert opens a window of its own in front.
    r.d.desktop_mut().open_sized(51, pid, "brave.exe", 800, 600);
    r.wait(200);
    r.d.desktop_mut().foreground = Some(51);
    assert!(r.ctl(CtlRequest::Inject { action: Action::Home }).ok);
    assert!(r.calls().contains(&Call::Close(51)), "the pop-up is closed");
    assert!(!r.calls().contains(&Call::Close(50)), "the site stays");
    assert_eq!(*r.d.state(), State::App { apps: vec!["catflix".into()] });
    assert_eq!(r.d.desktop().foreground, Some(50));
    // No pop-up in front: Home goes home.
    assert!(r.ctl(CtlRequest::Inject { action: Action::Home }).ok);
    assert!(matches!(r.d.state(), State::Returning { .. }));
}

#[test]
fn no_browser_means_one_plain_launch_failed_and_home() {
    let mut r = Rig::new("nobrowser", &[website("youtube", BrowserChoice::Auto)], &[]);
    r.ui(UiMessage::Launch { app_id: "youtube".into() });
    assert_eq!(*r.d.state(), State::Home);
    let m = r.drain();
    let failures: Vec<_> = m.iter().filter(|x| matches!(x, DaemonMessage::LaunchFailed { .. })).collect();
    assert_eq!(failures.len(), 1, "{m:?}");
    assert!(matches!(failures[0], DaemonMessage::LaunchFailed { message, .. } if message.contains("browser")));
    assert_eq!(states(&m).last(), Some(&SessionState::Home));
}

#[test]
fn unknown_app_and_second_launch_are_refused() {
    let mut r = Rig::new("refuse", &[program("game", FullscreenMode::Auto)], &[]);
    assert!(!r.ctl(CtlRequest::Launch { app_id: "nope".into() }).ok);
    r.ui(UiMessage::Launch { app_id: "nope".into() });
    assert!(r.drain().iter().any(|x| matches!(x, DaemonMessage::LaunchFailed { .. })));
    let second = r.ctl(CtlRequest::Launch { app_id: "game".into() });
    assert!(second.ok, "{:?}", second.message);
    assert!(!r.ctl(CtlRequest::Launch { app_id: "game".into() }).ok);
}

#[test]
fn a_window_that_never_appears_times_out_and_goes_home() {
    let mut r = Rig::new("timeout", &[program("slow", FullscreenMode::Auto)], &[]);
    r.ctl(CtlRequest::Launch { app_id: "slow".into() });
    r.wait(21_000);
    assert!(r.calls().contains(&Call::Kill("slow".into())));
    assert_eq!(*r.d.state(), State::Home);
    assert!(r.drain().iter().any(|x| matches!(x, DaemonMessage::LaunchFailed { .. })));
}

#[test]
fn t23_splash_then_main_window_through_the_whole_daemon() {
    let mut r = Rig::new("t23", &[program("splashy", FullscreenMode::Auto)], &[]);
    r.ctl(CtlRequest::Launch { app_id: "splashy".into() });
    let pid = r.app_pid("splashy");
    r.wait(500);
    r.d.desktop_mut().open_sized(60, pid, "splashy.exe", 480, 270);
    r.wait(3_000);
    r.d.desktop_mut().open_behind(61, pid, "splashy.exe", 1280, 720);
    r.wait(500);
    r.d.desktop_mut().close(60);
    r.wait(1_000);
    assert_eq!(r.d.takeover().target(), Some(("splashy", 61)));
    assert!(r.d.desktop().is_fullscreen(61));
    assert_eq!(r.d.desktop().foreground, Some(61));
    assert!(r.now <= 15_000 + 1_000);
    // Home still closes it.
    r.ctl(CtlRequest::Inject { action: Action::Home });
    assert!(r.calls().contains(&Call::Close(61)));
    r.d.desktop_mut().end_tree("splashy", 0);
    r.wait(500);
    assert_eq!(*r.d.state(), State::Home);
}

#[test]
fn a_store_app_window_outside_the_tree_is_closed_and_home_is_forced_if_it_stays() {
    let store = AppEntry {
        launch: Launch::StoreApp { app_user_model_id: "Contoso.Tv_abc!App".into() },
        ..program("tvapp", FullscreenMode::Auto)
    };
    let mut r = Rig::new("store", &[store], &[]);
    r.ctl(CtlRequest::Launch { app_id: "tvapp".into() });
    assert!(r.d.desktop().spawned.last().unwrap().program.to_string_lossy().starts_with("shell:AppsFolder\\"));
    // The activated process ends at once; the frame window belongs to another process.
    r.d.desktop_mut().trees.remove("tvapp");
    r.d.desktop_mut().open_sized(70, 7_000, "applicationframehost.exe", 1200, 800);
    r.wait(500);
    assert!(matches!(r.d.state(), State::App { .. }), "{:?}", r.d.state());
    // A window that ignores WM_CLOSE: Home still ends in Home.
    r.ctl(CtlRequest::Inject { action: Action::Home });
    assert!(r.calls().contains(&Call::Close(70)));
    // The fake removes closed windows; put it back to model one that refused.
    r.d.desktop_mut().open_sized(70, 7_000, "applicationframehost.exe", 1200, 800);
    r.wait(FORCE_HOME_AFTER + 1_000);
    assert_eq!(*r.d.state(), State::Home);
    assert!(r.d.log_lines().any(|l| l.contains("going home anyway")));
}

/// Real-app test, 8 December 2026 (Spotify from the Store): the activated
/// process hands over to another one and ends with code 0 before any window;
/// the app's window comes a moment later from a process outside the tree.
#[test]
fn a_store_app_whose_activated_process_hands_over_before_its_window_still_opens() {
    let store = AppEntry {
        launch: Launch::StoreApp { app_user_model_id: "Contoso.Music_abc!App".into() },
        ..program("music", FullscreenMode::Auto)
    };
    let mut r = Rig::new("store-handover", &[store], &[]);
    r.ctl(CtlRequest::Launch { app_id: "music".into() });
    r.d.desktop_mut().end_tree("music", 0);
    r.wait(1_500);
    assert!(matches!(r.d.state(), State::Launching { .. }), "still waiting for its window: {:?}", r.d.state());
    r.d.desktop_mut().open_sized(72, 7_200, "music.exe", 1200, 800);
    r.wait(500);
    assert_eq!(*r.d.state(), State::App { apps: vec!["music".into()] });
    assert!(!r.drain().iter().any(|m| matches!(m, DaemonMessage::LaunchFailed { .. })));
}

/// ... and one whose window never comes still times out with a message.
#[test]
fn a_store_app_that_hands_over_and_never_shows_a_window_times_out() {
    let store = AppEntry {
        launch: Launch::StoreApp { app_user_model_id: "Contoso.Music_abc!App".into() },
        ..program("music", FullscreenMode::Auto)
    };
    let mut r = Rig::new("store-never", &[store], &[]);
    r.ctl(CtlRequest::Launch { app_id: "music".into() });
    r.d.desktop_mut().end_tree("music", 0);
    r.wait(21_000);
    assert_eq!(*r.d.state(), State::Home);
    let m = r.drain();
    assert!(
        m.iter().any(|x| matches!(x, DaemonMessage::LaunchFailed { message, .. } if message.contains("did not open"))),
        "{m:?}"
    );
}

/// `launcherd --setup` (the installer's last page) opens the wizard once. A restarted window
/// (closed by hand, or crashed) must open home, not the wizard again.
#[test]
fn setup_flag_reaches_only_the_first_ui_start() {
    let mut r = Rig::with_ui_args("setuponce", &[], &[], vec![SETUP_FLAG.into()]);
    let first = r.d.desktop().spawned.first().unwrap();
    assert_eq!(first.app, UI_KEY);
    assert!(first.args.iter().any(|a| a == SETUP_FLAG), "first start opens setup");

    r.d.desktop_mut().end_tree(UI_KEY, 1);
    r.wait(500);
    r.wait(1_000);
    let last = r.d.desktop().spawned.last().unwrap();
    assert_eq!(last.app, UI_KEY);
    assert_eq!(r.d.desktop().spawned.iter().filter(|s| s.app == UI_KEY).count(), 2, "restarted once");
    assert!(!last.args.iter().any(|a| a == SETUP_FLAG), "a restart opens home: {:?}", last.args);
}

#[test]
fn ui_crash_restarts_with_backoff_and_safe_theme_after_three() {
    let mut r = Rig::new("uicrash", &[], &[]);
    for round in 1..=3u32 {
        r.d.desktop_mut().end_tree(UI_KEY, 1);
        r.wait(500);
        let before = r.d.desktop().spawned.len();
        r.wait(1_000u64 << (round - 1));
        assert_eq!(r.d.desktop().spawned.len(), before + 1, "round {round}");
        let last = r.d.desktop().spawned.last().unwrap();
        assert_eq!(last.app, UI_KEY);
        assert_eq!(last.args.iter().any(|a| a == SAFE_THEME_FLAG), round == 3, "round {round}");
        r.ui_appears();
        r.ui(UiMessage::Ready { protocol: PROTOCOL_VERSION, shell: "living-room".into() });
        r.wait(4_000);
    }
    assert!(r.drain().iter().any(|m| matches!(m, DaemonMessage::ThemeReset { .. })));
    let status = r.ctl(CtlRequest::Status).status.unwrap();
    assert!(status.safe_theme);
    assert_eq!(status.ui_failures, 3);
    assert_eq!(*r.d.state(), State::Home);
}

#[test]
fn missing_heartbeat_restarts_the_ui() {
    let mut r = Rig::new("heartbeat", &[], &[]);
    let first = r.ui_pid();
    for _ in 0..16 {
        r.now += 500;
        r.tick();
    }
    assert!(r.d.log_lines().any(|l| l.contains("stopped responding")));
    r.wait(1_500);
    assert_ne!(r.ui_pid(), first);
}

/// An app chosen while Tenfoot is still starting said "Another app is still
/// open or starting" (STATUS, wording to fix): it says Tenfoot is starting.
#[test]
fn opening_an_app_while_tenfoot_starts_says_so() {
    let mut r = Rig::new("launch-while-booting", &[website("youtube", BrowserChoice::Auto)], &[]);
    r.d.desktop_mut().end_tree(UI_KEY, 1);
    r.wait(2_000);
    r.ui_appears();
    r.ui(UiMessage::Ready { protocol: PROTOCOL_VERSION + 1, shell: "x".into() });
    assert!(matches!(r.d.state(), State::Booting { .. }));
    let now = r.now;
    assert_eq!(r.d.launch("youtube", now), Err("Tenfoot is still starting. Try again in a moment.".into()));
}

#[test]
fn wrong_protocol_is_not_ready() {
    let mut r = Rig::new("protocol", &[], &[]);
    r.d.desktop_mut().end_tree(UI_KEY, 1);
    r.wait(2_000);
    r.ui_appears();
    r.ui(UiMessage::Ready { protocol: PROTOCOL_VERSION + 1, shell: "x".into() });
    assert!(matches!(r.d.state(), State::Booting { .. }));
}

#[test]
fn input_goes_to_the_ui_only_at_home() {
    let mut r = Rig::new("input", &[program("game", FullscreenMode::Off)], &[]);
    r.ctl(CtlRequest::Inject { action: Action::Down });
    assert!(r.drain().contains(&DaemonMessage::Input { action: Action::Down }));
    r.ctl(CtlRequest::Launch { app_id: "game".into() });
    let pid = r.app_pid("game");
    r.d.desktop_mut().open_sized(50, pid, "game.exe", 800, 600);
    r.wait(500);
    r.drain();
    r.ctl(CtlRequest::Inject { action: Action::Down });
    assert!(!r.drain().iter().any(|m| matches!(m, DaemonMessage::Input { .. })));
}

#[test]
fn intruder_at_home_is_raised_over_then_closed() {
    let mut r = Rig::tv_only("intruder");
    r.d.desktop_mut().open(90, 900, "updater.exe").refuses_raise = false;
    r.d.desktop_mut().window_mut(UI_WIN).unwrap().refuses_raise = true;
    r.wait(3_000);
    assert!(r.calls().contains(&Call::Minimize(90)), "the ladder minimizes the intruder");
}

/// Settings > General > Close Tenfoot: the window ends, the taskbar is shown, the loop stops.
#[test]
fn close_tenfoot_ends_the_window_and_shows_the_taskbar() {
    let mut r = Rig::new("exit", &[], &[]);
    r.ui(UiMessage::ExitToDesktop);
    assert!(r.d.exit_requested());
    assert!(r.calls().contains(&Call::Kill(UI_KEY.into())), "{:?}", r.calls());
    assert!(r.calls().contains(&Call::Taskbar(false)));
}

/// With the Windows desktop there (TV-only mode off), Alt+Tab to another program
/// is left alone: nothing is raised over it, minimized or closed.
#[test]
fn with_the_desktop_another_window_at_home_is_left_alone() {
    let mut r = Rig::new("alttab", &[], &[]);
    r.d.desktop_mut().open(90, 900, "notepad.exe");
    r.d.desktop_mut().foreground = Some(90);
    r.wait(5_000);
    let calls = r.calls();
    assert!(!calls.contains(&Call::Minimize(90)) && !calls.contains(&Call::Close(90)), "{calls:?}");
    assert_eq!(r.d.desktop().foreground, Some(90));
}

// ----- Shared PC, TV box and going to the desktop (Saturday list items 1 to 3) -----

/// The rig with an input context the test can read.
fn with_input(r: &mut Rig) -> launcherd::input::InputShared {
    let shared = launcherd::input::InputShared::default();
    r.d.set_services(Services { input: shared.clone(), ..Services::default() });
    shared
}

fn input(r: &mut Rig, action: Action) {
    r.d.handle(Incoming::Input(action), r.now);
}

/// Shared PC: another program in front at home means Tenfoot stepped aside.
/// The desktop gets its keys (the Windows key opens Start) and the controller
/// stops driving the hidden home screen; Home brings Tenfoot back.
#[test]
fn shared_pc_steps_aside_for_another_program_and_home_comes_back() {
    use launcherd::input::Context;
    let mut r = Rig::new("shared-aside", &[], &[]);
    let shared = with_input(&mut r);
    assert_eq!(shared.context(), Context::Home);
    r.d.desktop_mut().open(90, 900, "notepad.exe");
    r.d.desktop_mut().foreground = Some(90);
    r.wait(1_000);
    assert_eq!(shared.context(), Context::Desktop);
    // No heartbeats while it is aside (a hidden window may go quiet): no restart.
    let first = r.ui_pid();
    for _ in 0..30 {
        r.now += 500;
        r.tick();
    }
    assert_eq!(r.ui_pid(), first, "the screen was not restarted while aside");
    input(&mut r, Action::Home);
    r.tick();
    assert_eq!(r.d.desktop().foreground, Some(UI_WIN));
    assert_eq!(shared.context(), Context::Home);
    let calls = r.calls();
    assert!(!calls.contains(&Call::Minimize(90)) && !calls.contains(&Call::Close(90)), "{calls:?}");
}

/// Settings > General > Go to the desktop, and the desktop key: Tenfoot steps
/// aside without closing; the key again (or Home) brings it back.
#[test]
fn go_to_the_desktop_steps_aside_without_quitting() {
    use launcherd::input::Context;
    let mut r = Rig::new("go-desktop", &[], &[]);
    let shared = with_input(&mut r);
    r.ui(UiMessage::GoToDesktop);
    assert!(!r.d.exit_requested(), "Tenfoot keeps running");
    assert!(r.calls().contains(&Call::Minimize(UI_WIN)), "{:?}", r.calls());
    assert!(!r.calls().contains(&Call::Kill(UI_KEY.into())));
    assert_eq!(shared.context(), Context::Desktop);
    r.wait(3_000);
    assert_eq!(shared.context(), Context::Desktop, "it stays aside");
    input(&mut r, Action::Desktop);
    r.tick();
    assert_eq!((r.d.desktop().foreground, shared.context()), (Some(UI_WIN), Context::Home));
    // The key at home steps aside too.
    input(&mut r, Action::Desktop);
    assert_eq!(shared.context(), Context::Desktop);
    assert_eq!(r.calls().iter().filter(|c| **c == Call::Minimize(UI_WIN)).count(), 2);
    // While the Buttons screen records a key, the desktop key is only a key.
    input(&mut r, Action::Desktop);
    shared.set_testing(true);
    input(&mut r, Action::Desktop);
    assert_eq!(r.calls().iter().filter(|c| **c == Call::Minimize(UI_WIN)).count(), 2, "not a third time");
}

/// TV box: other windows are pushed back, except when the person switches on
/// purpose (Alt+Tab): that pauses until Tenfoot is in front again.
#[test]
fn a_tv_box_keeps_the_screen_until_alt_tab_pauses_it() {
    use launcher_core::config::ScreenMode;
    use launcherd::input::Context;
    let mut r = Rig::new("tv-box", &[], &[]);
    let shared = with_input(&mut r);
    r.ui(UiMessage::ScreenMode { mode: ScreenMode::TvBox });
    assert_eq!(ConfigPaths::new(&r.root).load_config().unwrap().screen_mode, Some(ScreenMode::TvBox), "saved");
    assert!(
        r.drain().iter().any(|m| matches!(m, DaemonMessage::UiSettings { screen_mode: Some(ScreenMode::TvBox), .. })),
        "the UI hears it"
    );
    r.d.desktop_mut().open(90, 900, "updater.exe");
    r.d.desktop_mut().foreground = Some(90);
    r.wait(500);
    assert_eq!(r.d.desktop().foreground, Some(UI_WIN), "pushed back");
    assert_eq!(shared.context(), Context::Home);
    // Alt+Tab to it: left alone.
    r.d.handle(Incoming::AltTab, r.now);
    r.d.desktop_mut().foreground = Some(90);
    r.wait(5_000);
    assert_eq!(r.d.desktop().foreground, Some(90));
    assert_eq!(shared.context(), Context::Desktop);
    assert!(!r.calls().contains(&Call::Close(90)));
    // Back in Tenfoot (clicked, or Alt+Tab back): kept in front again.
    r.d.desktop_mut().foreground = Some(UI_WIN);
    r.tick();
    assert_eq!(shared.context(), Context::Home);
    r.d.desktop_mut().foreground = Some(90);
    r.wait(500);
    assert_eq!(r.d.desktop().foreground, Some(UI_WIN), "pushed back again");
}

/// TV-only mode has no desktop: Go to the desktop and Alt+Tab change nothing.
#[test]
fn tv_only_mode_never_steps_aside() {
    use launcherd::input::Context;
    let mut r = Rig::tv_only("tv-only-aside");
    let shared = with_input(&mut r);
    r.ui(UiMessage::GoToDesktop);
    r.d.handle(Incoming::AltTab, r.now);
    input(&mut r, Action::Desktop);
    assert!(!r.calls().contains(&Call::Minimize(UI_WIN)));
    assert_eq!(shared.context(), Context::Home);
}

#[test]
fn config_requests_are_written_by_the_daemon() {
    let mut r = Rig::new("config", &[program("game", FullscreenMode::Auto)], &[]);
    let mut app = program("game", FullscreenMode::Auto);
    app.fullscreen = FullscreenMode::SendF11;
    r.ui(UiMessage::SaveApp { app: Box::new(app) });
    let saved = launcher_core::config::read_json::<AppEntry>(&r.root.join("apps").join("game.json")).unwrap().unwrap();
    assert_eq!(saved.fullscreen, FullscreenMode::SendF11);
    r.ui(UiMessage::Theme(launcher_core::protocol::ThemeRequest::Lite { on: true }));
    let config = ConfigPaths::new(&r.root).load_config().unwrap();
    assert!(config.lite);
    r.ui(UiMessage::DeleteApp { app_id: "game".into() });
    assert!(!r.root.join("apps").join("game.json").exists());
    let m = r.drain();
    assert_eq!(m.iter().filter(|x| matches!(x, DaemonMessage::ConfigChanged { .. })).count(), 3);
    assert!(!r.ctl(CtlRequest::Launch { app_id: "game".into() }).ok, "reloaded after delete");
    assert!(!r.ctl(CtlRequest::Autolaunch(launcher_core::protocol::AutolaunchRequest::Status)).ok);
}

/// The tile menu (Saturday items 5 and 7): a tile and a row get new names,
/// written by the daemon; a name that is empty or too long is refused with a
/// notice and nothing changes.
#[test]
fn tiles_and_rows_are_renamed_by_the_daemon() {
    use launcher_core::apps::RowsFile;
    let mut r = Rig::new("rename", &[program("game", FullscreenMode::Auto)], &[]);
    let paths = ConfigPaths::new(&r.root);
    launcher_core::config::write_json(&paths.rows_file(), &RowsFile::single_row(vec!["game".into()])).unwrap();
    r.drain();
    let app = |r: &Rig| {
        launcher_core::config::read_json::<AppEntry>(&r.root.join("apps").join("game.json")).unwrap().unwrap()
    };
    r.ui(UiMessage::RenameApp { app_id: "game".into(), name: "  Weekend game ".into() });
    assert_eq!(app(&r).name, "Weekend game", "trimmed and saved");
    assert!(r.drain().contains(&DaemonMessage::ConfigChanged { what: ConfigFile::Apps }));
    for bad in ["   ", &"n".repeat(41)] {
        r.ui(UiMessage::RenameApp { app_id: "game".into(), name: bad.into() });
        assert_eq!(app(&r).name, "Weekend game");
        assert!(r.drain().iter().any(|m| matches!(m, DaemonMessage::Notice { .. })), "{bad:?} refused");
    }
    r.ui(UiMessage::RenameApp { app_id: "nothing".into(), name: "X".into() });
    assert!(r.drain().iter().any(|m| matches!(m, DaemonMessage::Notice { .. })));

    let row_id = RowsFile::single_row(vec![]).rows[0].id.clone();
    r.ui(UiMessage::RenameRow { row_id: row_id.clone(), title: "Games".into() });
    let rows: RowsFile = launcher_core::config::read_json(&paths.rows_file()).unwrap().unwrap();
    assert_eq!((rows.rows[0].title.as_str(), &rows.rows[0].apps[..]), ("Games", &["game".to_string()][..]));
    assert!(r.drain().contains(&DaemonMessage::ConfigChanged { what: ConfigFile::Rows }));
    r.ui(UiMessage::RenameRow { row_id: "nowhere".into(), title: "X".into() });
    assert!(r.drain().iter().any(|m| matches!(m, DaemonMessage::Notice { .. })));
}

/// Rows your way (Projectivy): the daemon adds, removes and moves rows and
/// moves tiles; removing a row keeps its apps; the last row stays.
/// Order by use (owner, 9 December): every start that worked is counted in
/// launches.json (one that failed is not), and a row's order is saved.
#[test]
fn launches_are_counted_and_a_row_orders_by_use() {
    use launcher_core::apps::{RowOrder, RowsFile};
    let mut r =
        Rig::new("by-use", &[program("game", FullscreenMode::Auto), program("news", FullscreenMode::Auto)], &[]);
    let paths = ConfigPaths::new(&r.root);
    launcher_core::config::write_json(&paths.rows_file(), &RowsFile::single_row(vec!["game".into(), "news".into()]))
        .unwrap();
    assert_eq!(paths.load_launches().unwrap().count("news"), 0, "nothing counted yet");
    assert!(r.ctl(CtlRequest::Launch { app_id: "news".into() }).ok);
    assert_eq!(paths.load_launches().unwrap().count("news"), 1);
    assert_eq!(paths.load_launches().unwrap().count("game"), 0);
    assert!(!r.ctl(CtlRequest::Launch { app_id: "nope".into() }).ok);
    assert!(!paths.load_launches().unwrap().counts.contains_key("nope"), "a refused launch is not counted");

    r.drain();
    r.ui(UiMessage::SetRowOrder { row_id: "watch".into(), order: RowOrder::MostUsed });
    assert!(r.drain().contains(&DaemonMessage::ConfigChanged { what: ConfigFile::Rows }));
    let rows: RowsFile = launcher_core::config::read_json(&paths.rows_file()).unwrap().unwrap();
    assert_eq!(rows.rows[0].order, RowOrder::MostUsed);
    r.ui(UiMessage::SetRowOrder { row_id: "nothing".into(), order: RowOrder::Own });
    assert!(r.drain().iter().any(|m| matches!(m, DaemonMessage::Notice { .. })), "an unknown row is refused");
}

/// The Recently used row: launches.json keeps the apps opened, newest first,
/// and `recentRow` switches the row on and off in rows.json.
#[test]
fn the_recently_used_row_is_switched_and_fed_by_the_daemon() {
    use launcher_core::apps::RowsFile;
    let mut r =
        Rig::new("recent", &[program("game", FullscreenMode::Auto), program("news", FullscreenMode::Auto)], &[]);
    let paths = ConfigPaths::new(&r.root);
    launcher_core::config::write_json(&paths.rows_file(), &RowsFile::single_row(vec!["game".into(), "news".into()]))
        .unwrap();
    let second = r.ctl(CtlRequest::Launch { app_id: "game".into() });
    assert!(second.ok, "{:?}", second.message);
    assert_eq!(paths.load_launches().unwrap().recent, ["game"], "the app just opened");

    r.drain();
    let rows = || -> RowsFile { launcher_core::config::read_json(&paths.rows_file()).unwrap().unwrap() };
    assert!(!rows().recently_used, "off by default");
    r.ui(UiMessage::RecentRow { on: true });
    assert!(r.drain().contains(&DaemonMessage::ConfigChanged { what: ConfigFile::Rows }));
    assert!(rows().recently_used);
    r.ui(UiMessage::RecentRow { on: false });
    assert!(!rows().recently_used);
}

#[test]
fn rows_are_added_removed_and_moved_by_the_daemon() {
    use launcher_core::apps::RowsFile;
    let mut r = Rig::new("rows", &[program("game", FullscreenMode::Auto), program("news", FullscreenMode::Auto)], &[]);
    let paths = ConfigPaths::new(&r.root);
    launcher_core::config::write_json(&paths.rows_file(), &RowsFile::single_row(vec!["game".into(), "news".into()]))
        .unwrap();
    r.drain();
    let rows = || -> RowsFile { launcher_core::config::read_json(&paths.rows_file()).unwrap().unwrap() };
    let changed = |r: &mut Rig| r.drain().contains(&DaemonMessage::ConfigChanged { what: ConfigFile::Rows });
    let refused = |r: &mut Rig| r.drain().iter().any(|m| matches!(m, DaemonMessage::Notice { .. }));

    r.ui(UiMessage::AddRow { title: " Games ".into(), app_id: None });
    assert!(changed(&mut r));
    assert_eq!(
        rows().rows.iter().map(|r| (r.id.as_str(), r.title.as_str())).collect::<Vec<_>>(),
        [("watch", "Watch"), ("games", "Games")]
    );
    r.ui(UiMessage::AddRow { title: "  ".into(), app_id: None });
    assert!(refused(&mut r));

    r.ui(UiMessage::MoveApp { app_id: "game".into(), row_id: "games".into(), index: None, by: None });
    assert!(changed(&mut r));
    assert_eq!((rows().rows[0].apps.clone(), rows().rows[1].apps.clone()), (vec!["news".into()], vec!["game".into()]));
    r.ui(UiMessage::MoveApp { app_id: "nothing".into(), row_id: "games".into(), index: None, by: None });
    assert!(refused(&mut r));

    r.ui(UiMessage::MoveRow { row_id: "games".into(), by: -1, past_hidden: false });
    assert!(changed(&mut r));
    assert_eq!(rows().rows[0].id, "games");

    r.ui(UiMessage::RemoveRow { row_id: "games".into() });
    assert!(changed(&mut r));
    let left = rows();
    assert_eq!((left.rows.len(), left.rows[0].apps.clone()), (1, vec!["news".to_string(), "game".into()]));
    r.ui(UiMessage::RemoveRow { row_id: "watch".into() });
    assert!(refused(&mut r), "the last row stays");
    assert_eq!(rows().rows.len(), 1);

    // A new row that starts with a tile (the tile menu's "A new row").
    r.ui(UiMessage::AddRow { title: "Films".into(), app_id: Some("news".into()) });
    assert!(changed(&mut r));
    let now = rows();
    assert_eq!(
        (now.rows[0].apps.clone(), now.rows[1].id.as_str(), now.rows[1].apps.clone()),
        (vec!["game".to_string()], "films", vec!["news".to_string()])
    );
}

/// Review #2/#3/#8: Move left/right is relative and resolved by the daemon
/// against rows.json, past tiles whose app file does not load ("ghost"),
/// so two quick presses move twice. Review #7: home's Move the row steps
/// over rows home hides; the Rows list (no `pastHidden`) moves one place.
#[test]
fn tiles_and_rows_move_past_what_home_hides() {
    use launcher_core::apps::{Row, RowOrder, RowsFile};
    let mut r = Rig::new(
        "move-by",
        &[program("a", FullscreenMode::Auto), program("b", FullscreenMode::Auto), program("c", FullscreenMode::Auto)],
        &[],
    );
    let paths = ConfigPaths::new(&r.root);
    let row = |id: &str, apps: &[&str]| Row {
        id: id.into(),
        title: id.into(),
        apps: apps.iter().map(|a| (*a).to_string()).collect(),
        order: RowOrder::Own,
    };
    let mut file = RowsFile::single_row(vec!["a".into(), "ghost".into(), "b".into()]);
    file.rows.push(row("empty", &[]));
    file.rows.push(row("games", &["c"]));
    launcher_core::config::write_json(&paths.rows_file(), &file).unwrap();
    r.drain();
    let rows = || -> RowsFile { launcher_core::config::read_json(&paths.rows_file()).unwrap().unwrap() };
    let changed = |r: &mut Rig| r.drain().contains(&DaemonMessage::ConfigChanged { what: ConfigFile::Rows });
    let refused = |r: &mut Rig| r.drain().iter().any(|m| matches!(m, DaemonMessage::Notice { .. }));
    let by = |app: &str, by: i32| UiMessage::MoveApp {
        app_id: app.into(),
        row_id: "watch".into(),
        index: None,
        by: Some(by),
    };

    r.ui(by("b", -1));
    assert!(changed(&mut r));
    assert_eq!(rows().rows[0].apps, ["b", "ghost", "a"], "past the ghost, one shown tile");
    r.ui(by("b", 1));
    r.ui(by("b", 1));
    assert!(refused(&mut r), "the second press finds it already last");
    assert_eq!(rows().rows[0].apps, ["a", "ghost", "b"]);

    let ids = || rows().rows.iter().map(|r| r.id.clone()).collect::<Vec<_>>();
    r.ui(UiMessage::MoveRow { row_id: "watch".into(), by: 1, past_hidden: true });
    assert!(changed(&mut r));
    assert_eq!(ids(), ["empty", "games", "watch"], "past the empty row home hides");
    r.ui(UiMessage::MoveRow { row_id: "watch".into(), by: -1, past_hidden: false });
    assert!(changed(&mut r));
    assert_eq!(ids(), ["empty", "watch", "games"], "the Rows list moves one place");
}

/// Review #12: a launches.json that does not read is left alone (not
/// overwritten with one count). A missing file starts empty: see
/// `launches_are_counted_and_a_row_orders_by_use`.
#[test]
fn a_launches_file_that_does_not_read_is_not_overwritten() {
    let mut r = Rig::new("bad-launches", &[program("news", FullscreenMode::Auto)], &[]);
    let paths = ConfigPaths::new(&r.root);
    std::fs::write(paths.launches_file(), b"{ not json").unwrap();
    assert!(r.ctl(CtlRequest::Launch { app_id: "news".into() }).ok, "the app still starts");
    assert_eq!(std::fs::read(paths.launches_file()).unwrap(), b"{ not json");
    assert!(paths.load_launches().is_err());
}

/// The owner's "adding our own apps doesn't add apps": a new app saved by the
/// UI gets a place in `rows.json`, or the home screen has no tile for it.
#[test]
fn a_new_app_gets_a_place_in_the_rows() {
    use launcher_core::apps::RowsFile;
    let mut r = Rig::new("newapp", &[program("game", FullscreenMode::Auto)], &[]);
    let paths = ConfigPaths::new(&r.root);
    launcher_core::config::write_json(&paths.rows_file(), &RowsFile::single_row(vec!["game".into()])).unwrap();
    r.drain();

    r.ui(UiMessage::SaveApp { app: Box::new(website("news", BrowserChoice::Auto)) });
    let rows: RowsFile = launcher_core::config::read_json(&paths.rows_file()).unwrap().unwrap();
    assert_eq!(rows.rows[0].apps, ["game", "news"]);
    assert!(r.drain().contains(&DaemonMessage::ConfigChanged { what: ConfigFile::Apps }));
    assert!(r.ctl(CtlRequest::Launch { app_id: "news".into() }).ok, "the daemon reloaded its apps");

    // Saving it again (a changed setting) does not add it twice, and an app
    // taken out of the rows stays out when it is saved again.
    r.ui(UiMessage::SaveApp { app: Box::new(website("news", BrowserChoice::Auto)) });
    launcher_core::config::write_json(&paths.rows_file(), &RowsFile::single_row(vec!["news".into()])).unwrap();
    r.ui(UiMessage::SaveApp { app: Box::new(program("game", FullscreenMode::SendF11)) });
    let rows: RowsFile = launcher_core::config::read_json(&paths.rows_file()).unwrap().unwrap();
    assert_eq!(rows.rows[0].apps, ["news"]);

    // No rows.json: every app shows already, and none is written.
    std::fs::remove_file(paths.rows_file()).unwrap();
    r.ui(UiMessage::SaveApp { app: Box::new(program("radio", FullscreenMode::Auto)) });
    assert!(!paths.rows_file().exists());
    // A rows.json with no rows: the new app starts the first row.
    launcher_core::config::write_json(&paths.rows_file(), &RowsFile { schema: 1, rows: vec![], recently_used: false })
        .unwrap();
    r.ui(UiMessage::SaveApp { app: Box::new(program("music", FullscreenMode::Auto)) });
    let rows: RowsFile = launcher_core::config::read_json(&paths.rows_file()).unwrap().unwrap();
    assert_eq!(rows.rows[0].apps, ["music"]);
}

/// A clock that moves 100 ms each time it is read.
struct Stepping(std::cell::Cell<Millis>);

impl Clock for Stepping {
    fn now(&self) -> Millis {
        let t = self.0.get();
        self.0.set(t + 100);
        t
    }
}

#[test]
fn run_loop_handles_messages_and_ends_when_the_pipes_close() {
    let root = std::env::temp_dir().join(format!("tvl-runloop-loop-{}", std::process::id()));
    let opts = Options {
        paths: ConfigPaths::new(&root),
        profiles_root: root.join("profiles"),
        ui: UiCommand { program: "tenfoot.exe".into(), args: vec![] },
        browsers: HashMap::new(),
        too_old: Vec::new(),
        echo_log: false,
    };
    let (out_tx, out_rx) = channel();
    let mut d = Daemon::new(FakeDesktop::new(), opts, out_tx, Box::new(NoSession), 0);
    let (tx, rx) = channel();
    let (reply, replies) = channel();
    tx.send(Incoming::UiConnected).unwrap();
    tx.send(Incoming::Ui(UiMessage::Ready { protocol: PROTOCOL_VERSION, shell: "living-room".into() })).unwrap();
    tx.send(Incoming::ctl(CtlRequest::Status, reply)).unwrap();
    drop(tx);
    run_loop(&mut d, &rx, &Stepping(std::cell::Cell::new(0)));
    assert_eq!(*d.state(), State::Home);
    assert!(replies.recv().unwrap().status.is_some());
    assert!(out_rx.try_iter().any(|m| m == DaemonMessage::State { state: SessionState::Home }));
    // The loop's end shows the taskbar and ends what it started.
    assert!(d.desktop().calls.contains(&Call::Kill(UI_KEY.into())));
    assert!(d.desktop().running().is_empty());
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn exit_to_desktop_ends_the_loop() {
    let root = std::env::temp_dir().join(format!("tvl-runloop-exit-{}", std::process::id()));
    let opts = Options {
        paths: ConfigPaths::new(&root),
        profiles_root: root.join("profiles"),
        ui: UiCommand { program: "tenfoot.exe".into(), args: vec![] },
        browsers: HashMap::new(),
        too_old: Vec::new(),
        echo_log: false,
    };
    let (out_tx, _out_rx) = channel();
    let mut d = Daemon::new(FakeDesktop::new(), opts, out_tx, Box::new(NoSession), 0);
    let (tx, rx) = channel();
    tx.send(Incoming::Ui(UiMessage::ExitToDesktop)).unwrap();
    run_loop(&mut d, &rx, &Stepping(std::cell::Cell::new(0)));
    assert!(d.exit_requested());
    assert!(d.desktop().running().is_empty());
    drop(tx);
}

// ----- the requests wired between waves -----------------------------------------

fn setup_replies(messages: &[DaemonMessage]) -> Vec<(u64, bool, String)> {
    messages
        .iter()
        .filter_map(|m| match m {
            DaemonMessage::SetupReply { id, ok, result, message } => {
                Some((*id, *ok, result.as_ref().map(|r| r.to_string()).or_else(|| message.clone()).unwrap_or_default()))
            }
            _ => None,
        })
        .collect()
}

#[test]
fn ready_sends_the_skin_and_display() {
    let root = std::env::temp_dir().join(format!("tvl-runloop-ready-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let opts = Options {
        paths: ConfigPaths::new(&root),
        profiles_root: root.join("profiles"),
        ui: UiCommand { program: "tenfoot.exe".into(), args: vec![] },
        browsers: HashMap::new(),
        too_old: Vec::new(),
        echo_log: false,
    };
    let (tx, out) = channel();
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(root.join("input.json"), r#"{"schema":1,"keyboard":[{"vk":166,"action":"back"}]}"#).unwrap();
    let mut d = Daemon::new(FakeDesktop::new(), opts, tx, Box::new(NoSession), 0);
    // The wizard asks for its progress straight after connecting, maybe before `ready`.
    d.handle(Incoming::UiConnected, 5);
    d.handle(Incoming::Ui(UiMessage::Setup { id: 1, request: SetupRequest::LoadProgress }), 6);
    let m: Vec<DaemonMessage> = out.try_iter().collect();
    assert!(m.iter().any(|x| matches!(x, DaemonMessage::SetupReply { id: 1, ok: true, .. })), "{m:?}");
    d.handle(Incoming::Ui(UiMessage::Ready { protocol: PROTOCOL_VERSION, shell: "living-room".into() }), 10);
    let m: Vec<DaemonMessage> = out.try_iter().collect();
    assert!(m.contains(&DaemonMessage::InputMap { remapped_keys: vec![166] }), "{m:?}");
    assert!(
        m.iter().any(|x| matches!(x, DaemonMessage::Skin { skin: None, safe: false, shell } if shell == "one-row")),
        "a new install"
    );
    assert!(m.iter().any(|x| matches!(x, DaemonMessage::Display { text_scale, .. } if *text_scale == 1.0)));
    assert!(m.iter().any(|x| matches!(x, DaemonMessage::Running { .. })));
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn theme_display_and_weather_requests() {
    let mut r = Rig::new("theme", &[], &[]);
    r.ui(UiMessage::Theme(ThemeRequest::Export));
    let m = r.drain();
    assert!(m.iter().any(|x| matches!(x, DaemonMessage::ThemeCode { code } if code.starts_with("TVL2-"))), "{m:?}");
    r.ui(UiMessage::Theme(ThemeRequest::Import { code: "TVL1-nonsense-00000000".into() }));
    assert!(r.drain().iter().any(|x| matches!(x, DaemonMessage::ThemeError { .. })));
    r.ui(UiMessage::Theme(ThemeRequest::Shell { shell: "lavender".into() }));
    let m = r.drain();
    assert!(m.iter().any(|x| matches!(x, DaemonMessage::Skin { shell, .. } if shell == "lavender")), "{m:?}");
    assert!(m.contains(&DaemonMessage::ConfigChanged { what: ConfigFile::Skin }));
    assert!(m.contains(&DaemonMessage::ConfigChanged { what: ConfigFile::Config }), "activeShell changed: {m:?}");

    r.ui(UiMessage::Display { text_scale: Some(1.3), reduce_motion: Some(true), lite: None });
    let m = r.drain();
    assert!(m.contains(&DaemonMessage::Display { text_scale: 1.25, reduce_motion: true, lite: false }), "{m:?}");
    let config = ConfigPaths::new(&r.root).load_config().unwrap();
    assert_eq!((config.text_scale, config.reduce_motion), (1.25, true));

    r.ui(UiMessage::Weather(WeatherRequest::Unit { unit: TemperatureUnit::Celsius }));
    assert!(r.drain().contains(&DaemonMessage::ConfigChanged { what: ConfigFile::Config }));
    assert_eq!(ConfigPaths::new(&r.root).load_config().unwrap().temperature_unit, TemperatureUnit::Celsius);
}

/// Saturday item 10: the daemon copies the person's own picture into the
/// wallpapers folder and makes it the background; anything else is refused.
#[test]
fn own_picture_as_the_background() {
    let mut r = Rig::new("wallpaper", &[], &[]);
    let paths = ConfigPaths::new(&r.root);
    let pics = r.root.join("usb");
    std::fs::create_dir_all(&pics).unwrap();
    let file = pics.join("garden.png");
    image::RgbImage::from_pixel(40, 30, image::Rgb([40, 160, 90])).save(&file).unwrap();
    r.drain();
    r.ui(UiMessage::Theme(ThemeRequest::Wallpaper { file: Some(file.to_string_lossy().into()) }));
    let m = r.drain();
    let uses = |m: &[DaemonMessage], user: bool| {
        m.iter().any(|x| {
            matches!(x, DaemonMessage::Skin { skin: Some(s), .. } if s.wallpaper.reference.starts_with("user:") == user)
        })
    };
    assert!(uses(&m, true), "{m:?}");
    assert!(m.contains(&DaemonMessage::ConfigChanged { what: ConfigFile::Skin }));
    let kept: Vec<_> = std::fs::read_dir(paths.wallpapers_dir()).unwrap().flatten().map(|e| e.file_name()).collect();
    assert_eq!(kept.len(), 1, "copied under a name made from its content: {kept:?}");

    // Review #5: a network path is refused before anything is opened.
    r.ui(UiMessage::Theme(ThemeRequest::Wallpaper { file: Some(r"\\server\share\a.png".into()) }));
    assert!(r.drain().iter().any(|x| matches!(x, DaemonMessage::ThemeError { .. })), "network path");

    // A picture a worker prepared is applied when its job comes back.
    let prepared = launcher_core::theme::prepare_wallpaper(&paths, &file).unwrap();
    r.d.handle(
        Incoming::JobDone(launcherd::ipc::JobDone { wallpaper: Some(Ok(prepared)), ..Default::default() }),
        r.now,
    );
    assert!(uses(&r.drain(), true), "applied from the job");

    std::fs::write(pics.join("list.txt"), "x").unwrap();
    r.ui(UiMessage::Theme(ThemeRequest::Wallpaper { file: Some(pics.join("list.txt").to_string_lossy().into()) }));
    assert!(r.drain().iter().any(|x| matches!(x, DaemonMessage::ThemeError { .. })), "not a picture");

    r.ui(UiMessage::Theme(ThemeRequest::Wallpaper { file: None }));
    let m = r.drain();
    assert!(uses(&m, false), "{m:?}");
}

/// Per-shell looks (slint-rebuild): settings are kept by shell, a shell comes
/// back with its own colours, a reset touches one shell, and codes go through
/// files in `theme-codes`.
#[test]
fn shell_settings_reset_and_code_files() {
    use std::collections::BTreeMap;

    let mut r = Rig::new("shell-settings", &[], &[]);
    r.ui(UiMessage::Ready { protocol: PROTOCOL_VERSION, shell: "living-room".into() });
    let m = r.drain();
    assert!(m.iter().any(|x| matches!(x, DaemonMessage::ShellSettings { options, .. } if options.is_empty())), "{m:?}");

    // Lavender's name on; an unknown option and a bad value are dropped.
    let opts = BTreeMap::from([("name".to_string(), "on".to_string()), ("warp".to_string(), "on".to_string())]);
    r.ui(UiMessage::ShellSettings { shell: "lavender".into(), options: opts });
    let m = r.drain();
    let stored = |m: &[DaemonMessage]| {
        m.iter().find_map(|x| match x {
            DaemonMessage::ShellSettings { options, .. } => Some(options.clone()),
            _ => None,
        })
    };
    let options = stored(&m).expect("answered");
    assert_eq!(options["lavender"], BTreeMap::from([("name".to_string(), "on".to_string())]));
    r.ui(UiMessage::ShellSettings { shell: "nowhere".into(), options: BTreeMap::new() });
    r.drain();

    // Living Room colours saved, away to Lavender and back: they come back.
    let mut skin = launcher_core::theme::safe_skin("living-room");
    skin.name = "Blue".into();
    skin.colors.accent = launcher_core::skin::HexColor::parse("#7fb2ff").unwrap();
    r.ui(UiMessage::Theme(ThemeRequest::Save { skin: Box::new(skin.clone()) }));
    let m = r.drain();
    assert!(
        m.iter().any(
            |x| matches!(x, DaemonMessage::ShellSettings { skins, .. } if skins.get("living-room") == Some(&skin))
        ),
        "{m:?}"
    );
    r.ui(UiMessage::Theme(ThemeRequest::Shell { shell: "lavender".into() }));
    r.ui(UiMessage::Theme(ThemeRequest::Shell { shell: "living-room".into() }));
    let m = r.drain();
    assert!(m.iter().any(|x| matches!(x, DaemonMessage::Skin { skin: Some(s), .. } if **s == skin)), "{m:?}");

    // Export to a file, then list the files.
    r.ui(UiMessage::Theme(ThemeRequest::ExportFile));
    let m = r.drain();
    assert!(m.iter().any(|x| matches!(x, DaemonMessage::ThemeCode { code } if code.starts_with("TVL2-"))), "{m:?}");
    assert!(
        m.iter().any(|x| matches!(x, DaemonMessage::ThemeCodeFiles { files, saved: Some(f), .. } if f == "blue.txt" && files.contains(f))),
        "{m:?}"
    );
    r.ui(UiMessage::Theme(ThemeRequest::ImportFile { file: "../config.json".into() }));
    assert!(r.drain().iter().any(|x| matches!(x, DaemonMessage::ThemeError { .. })));
    r.ui(UiMessage::Theme(ThemeRequest::ImportFile { file: "blue.txt".into() }));
    assert!(r.drain().iter().any(|x| matches!(x, DaemonMessage::Skin { skin: Some(_), .. })));

    // Reset Lavender: its name setting goes, the Living Room keeps its colours.
    r.ui(UiMessage::Theme(ThemeRequest::ResetShell { shell: "lavender".into() }));
    let m = r.drain();
    assert!(stored(&m).expect("answered").is_empty(), "{m:?}");
    assert!(m.iter().any(|x| matches!(x, DaemonMessage::UiSettings { .. })), "{m:?}");
    let config = ConfigPaths::new(&r.root).load_config().unwrap();
    assert!(config.shell_skins.contains_key("living-room"));
    // Reset the Living Room: its own colours again.
    r.ui(UiMessage::Theme(ThemeRequest::ResetShell { shell: "living-room".into() }));
    let m = r.drain();
    assert!(m.iter().any(|x| matches!(x, DaemonMessage::Skin { skin: None, .. })), "{m:?}");
}

/// Makes a file impossible to write, or possible again. On Linux the folder
/// decides that: a read-only file there can still be replaced.
fn set_locked(file: &std::path::Path, locked: bool) {
    let place = if cfg!(windows) { file } else { file.parent().unwrap() };
    let mut allowed = std::fs::metadata(place).unwrap().permissions();
    #[cfg(windows)]
    allowed.set_readonly(locked);
    #[cfg(not(windows))]
    std::os::unix::fs::PermissionsExt::set_mode(&mut allowed, if locked { 0o500 } else { 0o700 });
    std::fs::set_permissions(place, allowed).unwrap();
}

/// The UI's own settings (slint-rebuild): `uiSettings` changes only what it
/// names, is kept in config.json, is answered and sent again on `ready`; the
/// system keyboard opens through the platform (a fake: never the real one).
#[test]
fn a_setting_that_could_not_be_saved_is_not_shown_as_saved() {
    use launcher_core::config::OnScreenKeyboard;
    let mut r = Rig::new("uisettings-unsaved", &[], &[]);
    r.ui(UiMessage::Ready { protocol: PROTOCOL_VERSION, shell: "living-room".into() });
    // A first save writes config.json; then it is made read-only.
    r.ui(UiMessage::UiSettings {
        on_screen_keyboard: None,
        home_widgets: None,
        code_asks: None,
        show_now_playing: None,
        ui_sounds: None,
    });
    r.drain();
    let file = ConfigPaths::new(&r.root).config_file();
    set_locked(&file, true);
    r.ui(UiMessage::UiSettings {
        on_screen_keyboard: Some(OnScreenKeyboard::Off),
        home_widgets: None,
        code_asks: None,
        show_now_playing: Some(true),
        ui_sounds: None,
    });
    r.ui(UiMessage::Display { text_scale: Some(2.0), reduce_motion: None, lite: None });
    set_locked(&file, false);
    let m = r.drain();
    assert!(
        m.iter().any(|x| matches!(x, DaemonMessage::Notice { message } if message.contains("could not be saved"))),
        "{m:?}"
    );
    let told = m.iter().rev().find_map(|x| match x {
        DaemonMessage::UiSettings { on_screen_keyboard, show_now_playing, .. } => {
            Some((*on_screen_keyboard, *show_now_playing))
        }
        _ => None,
    });
    assert_eq!(told, Some((OnScreenKeyboard::Tenfoot, false)), "the UI is told what is saved: {m:?}");
    let scale = m.iter().rev().find_map(|x| match x {
        DaemonMessage::Display { text_scale, .. } => Some(*text_scale),
        _ => None,
    });
    assert_eq!(scale, Some(1.0), "the text size that was not saved is not shown: {m:?}");
    // The next save does not carry the unsaved choice along.
    r.ui(UiMessage::UiSettings {
        on_screen_keyboard: None,
        home_widgets: None,
        code_asks: None,
        show_now_playing: None,
        ui_sounds: None,
    });
    let config = ConfigPaths::new(&r.root).load_config().unwrap();
    assert_eq!(config.on_screen_keyboard, OnScreenKeyboard::Tenfoot);
    assert!(!config.show_now_playing);
    assert!((config.text_scale - 1.0).abs() < f64::EPSILON);
}

#[test]
fn ui_settings_and_the_system_keyboard() {
    use launcher_core::admin::CodeAsks;
    use launcher_core::config::{HomeWidgets, OnScreenKeyboard, WidgetPlacement};
    use launcherd::platform::fake::keyboard::FakeSystemKeyboard;

    let mut r = Rig::new("uisettings", &[], &[]);
    r.ui(UiMessage::Ready { protocol: PROTOCOL_VERSION, shell: "living-room".into() });
    let m = r.drain();
    let default = DaemonMessage::UiSettings {
        on_screen_keyboard: OnScreenKeyboard::Tenfoot,
        home_widgets: HomeWidgets::new(),
        code_asks: CodeAsks::default(),
        show_now_playing: false,
        ui_sounds: false,
        screen_mode: None,
    };
    assert!(m.contains(&default), "ready carries the settings: {m:?}");

    r.ui(UiMessage::UiSettings {
        on_screen_keyboard: Some(OnScreenKeyboard::Off),
        home_widgets: None,
        code_asks: None,
        show_now_playing: None,
        ui_sounds: None,
    });
    let place = |w: &str, s: &str, on| WidgetPlacement { widget: w.into(), slot: s.into(), on };
    let lr = vec![place("clock", "card", true), place("weather", "main", false)];
    let widgets = HomeWidgets::from([("living-room".to_string(), lr.clone())]);
    r.ui(UiMessage::UiSettings {
        on_screen_keyboard: None,
        home_widgets: Some(widgets.clone()),
        code_asks: None,
        show_now_playing: None,
        ui_sounds: None,
    });
    let asks = CodeAsks { wifi_changes: false, on_startup: true, ..CodeAsks::default() };
    r.ui(UiMessage::UiSettings {
        on_screen_keyboard: None,
        home_widgets: None,
        code_asks: Some(asks),
        show_now_playing: None,
        ui_sounds: None,
    });
    let m = r.drain();
    let want = DaemonMessage::UiSettings {
        on_screen_keyboard: OnScreenKeyboard::Off,
        home_widgets: widgets,
        code_asks: asks,
        show_now_playing: false,
        ui_sounds: false,
        screen_mode: None,
    };
    assert!(m.contains(&want), "{m:?}");
    assert!(m.contains(&DaemonMessage::ConfigChanged { what: ConfigFile::Config }));
    let config = ConfigPaths::new(&r.root).load_config().unwrap();
    assert_eq!(config.on_screen_keyboard, OnScreenKeyboard::Off);
    assert_eq!(config.home_widgets["living-room"], lr);
    assert_eq!(config.code_asks, asks);
    // Another shell's widgets leave this one's alone.
    let bc = HomeWidgets::from([("lavender".to_string(), vec![place("date", "side", true)])]);
    r.ui(UiMessage::UiSettings {
        on_screen_keyboard: None,
        home_widgets: Some(bc),
        code_asks: None,
        show_now_playing: None,
        ui_sounds: None,
    });
    let config = ConfigPaths::new(&r.root).load_config().unwrap();
    assert_eq!(config.home_widgets.len(), 2);
    r.drain();

    // No system keyboard plugged in: a plain sentence, nothing else.
    r.ui(UiMessage::SystemKeyboard { show: true });
    assert!(matches!(r.drain().as_slice(), [DaemonMessage::Notice { .. }]));
    let fake = Arc::new(FakeSystemKeyboard::default());
    r.d.set_services(Services { keyboard: fake.clone(), ..Services::default() });
    r.ui(UiMessage::SystemKeyboard { show: true });
    r.ui(UiMessage::SystemKeyboard { show: false });
    assert_eq!(fake.calls(), vec![true, false]);
    assert!(r.drain().is_empty(), "nothing to say when it opened");
}

#[test]
fn setup_requests_run_scripts_through_the_runner() {
    let mut r = Rig::new("setup", &[], &[]);
    let scripts = Arc::new(
        FakeScripts::default()
            .answer("Test-Components.ps1", &[r#"[{"id":"mpv","present":false,"installers":["mpv"]}]"#], 0)
            .answer(
                "Install-BackWhenTV.ps1",
                &["STAGE: downloading", r#"RESULT: {"component":"backWhenTv","ok":true,"message":"Ready."}"#],
                0,
            ),
    );
    r.d.set_services(Services {
        scripts: scripts.clone(),
        scripts_dir: Some(PathBuf::from("C:/setup")),
        ..Services::default()
    });
    let setup = |r: &mut Rig, id: u64, request: SetupRequest| r.ui(UiMessage::Setup { id, request });
    setup(&mut r, 1, SetupRequest::SystemCheck);
    setup(&mut r, 2, SetupRequest::Install { installer: InstallChoice::BackWhenTv });
    setup(&mut r, 3, SetupRequest::SetAdminCode { code: "2468".into() });
    setup(&mut r, 4, SetupRequest::SetAdminCode { code: "24".into() });
    setup(&mut r, 5, SetupRequest::LoadProgress);
    setup(&mut r, 6, SetupRequest::WeatherCountries);
    setup(&mut r, 7, SetupRequest::JellyfinCheck { address: "".into() });
    setup(&mut r, 8, SetupRequest::Install { installer: InstallChoice::Mpv });
    let m = r.drain();
    let replies = setup_replies(&m);
    assert_eq!(replies[0], (1, true, r#"[{"id":"mpv","installers":["mpv"],"present":false}]"#.into()));
    assert_eq!(replies[1], (2, true, r#"{"message":"Ready.","ok":true}"#.into()));
    assert_eq!(replies[2], (3, true, "null".into()));
    assert!(!replies[3].1);
    assert_eq!(replies[4], (5, true, "null".into()));
    assert!(replies[5].2.contains("United States"));
    assert!(replies[6].2.contains(r#""ok":false"#));
    assert!(replies[7].2.contains(r#""ok":false"#), "no Install-Mpv answer set up: {:?}", replies[7]);
    assert!(m.iter().any(|x| matches!(x, DaemonMessage::SetupEvent { event: SetupEvent::InstallProgress { .. } })));
    assert_eq!(scripts.calls()[..2], ["Test-Components.ps1".to_string(), "Install-BackWhenTV.ps1".to_string()]);
    let config = ConfigPaths::new(&r.root).load_config().unwrap();
    assert!(launcher_core::admin::code_matches(config.admin_code_hash.as_deref().unwrap(), "2468"));
    assert!(config.first_run_at.is_some());
    // The UI hears that the code changed, so it counts at once.
    assert!(m.contains(&DaemonMessage::ConfigChanged { what: ConfigFile::Config }));

    // Removing the code: nothing asks any more.
    setup(&mut r, 9, SetupRequest::ClearAdminCode);
    let m = r.drain();
    assert_eq!(setup_replies(&m), vec![(9, true, "null".to_string())]);
    assert!(m.contains(&DaemonMessage::ConfigChanged { what: ConfigFile::Config }));
    assert_eq!(ConfigPaths::new(&r.root).load_config().unwrap().admin_code_hash, None);
}

/// Network status and Wi-Fi (slint-rebuild, owner's request): the watcher's
/// changes reach the UI once each, `ready` and `launcherctl status` carry the
/// last one, and Wi-Fi requests run as jobs on the fake network.
#[test]
fn network_status_and_wifi_on_the_fake() {
    use launcher_core::protocol::{ConnectionKind, NetworkStatus, WifiRequest};
    use launcherd::ipc::JobDone;
    use launcherd::platform::fake::network::{FakeNetwork, NetCall};

    let mut r = Rig::new("network", &[], &[]);
    let fake = Arc::new(FakeNetwork::sample());
    r.d.set_services(Services { wifi: fake.clone(), ..Services::default() });
    let wired = NetworkStatus { kind: ConnectionKind::Wired, internet: true, wifi_adapter: true, ..Default::default() };
    let watcher = |status: &NetworkStatus| {
        Incoming::JobDone(JobDone {
            messages: vec![DaemonMessage::Network { status: status.clone() }],
            ..Default::default()
        })
    };
    let networks = |m: &[DaemonMessage]| m.iter().filter(|x| matches!(x, DaemonMessage::Network { .. })).count();

    // Before the watcher's first look, `ready` sends no guess.
    assert!(r.d.network().is_none());
    r.d.handle(watcher(&wired), r.now);
    r.d.handle(watcher(&wired), r.now);
    assert_eq!(networks(&r.drain()), 1, "the same status is sent once");
    r.ui(UiMessage::Ready { protocol: PROTOCOL_VERSION, shell: "living-room".into() });
    assert!(r.drain().contains(&DaemonMessage::Network { status: wired.clone() }), "ready carries the status");
    assert_eq!(r.ctl(CtlRequest::Status).status.unwrap().network, wired);

    // Scan, then join a new secured network with its password.
    r.ui(UiMessage::Wifi(WifiRequest::Scan));
    let m = r.drain();
    assert!(matches!(&m[0], DaemonMessage::WifiNetworks { networks } if networks[0].ssid == "Home-5G"));
    r.ui(UiMessage::Wifi(WifiRequest::Connect { ssid: "Upstairs".into(), password: Some("correct horse".into()) }));
    let m = r.drain();
    assert!(m.contains(&DaemonMessage::WifiResult { ok: true, message: "Connected to Upstairs.".into() }), "{m:?}");
    assert!(
        fake.calls().contains(&NetCall::Connect { ssid: "Upstairs".into(), password: Some("correct horse".into()) })
    );

    // Off the cable: the job's own status reaches the UI and `launcherctl status`.
    fake.with(|n| n.status.kind = ConnectionKind::None);
    r.ui(UiMessage::Wifi(WifiRequest::Connect { ssid: "Home-5G".into(), password: None }));
    let status = r.ctl(CtlRequest::Status).status.unwrap().network;
    assert_eq!((status.kind, status.ssid.as_deref()), (ConnectionKind::Wifi, Some("Home-5G")));
    let m = r.drain();
    assert_eq!(networks(&m), 1);
    r.ui(UiMessage::Wifi(WifiRequest::Forget { ssid: "Nowhere".into() }));
    assert!(matches!(r.drain().last(), Some(DaemonMessage::WifiResult { ok: false, .. })));
}

#[test]
fn setup_self_test_opens_and_comes_back() {
    let mut r = Rig::new("selftest", &[program("game", FullscreenMode::Auto)], &[]);
    r.ui(UiMessage::Setup { id: 9, request: SetupRequest::SelfTest { app_id: "game".into() } });
    let pid = r.app_pid("game");
    r.wait(1_000);
    r.d.desktop_mut().open_sized(50, pid, "game.exe", 1024, 768);
    r.wait(1_000);
    r.wait(CLOSE_GRACE + 2_000);
    assert_eq!(*r.d.state(), State::Home);
    let replies = setup_replies(&r.drain());
    assert_eq!(replies.len(), 1, "{replies:?}");
    assert!(replies[0].1 && replies[0].2.contains(r#""ok":true"#), "{replies:?}");

    r.ui(UiMessage::Setup { id: 10, request: SetupRequest::SelfTest { app_id: "nope".into() } });
    assert!(!setup_replies(&r.drain())[0].1);
}

#[test]
fn input_admin_menu_close_app_and_the_wave_2b_stubs() {
    let mut r = Rig::new("input-2b-stubs", &[program("game", FullscreenMode::Auto)], &[]);
    r.d.handle(Incoming::Input(Action::Down), r.now);
    assert!(r.drain().contains(&DaemonMessage::Input { action: Action::Down }));
    r.d.handle(Incoming::AdminMenu, r.now);
    assert!(r.drain().contains(&DaemonMessage::AdminMenu));

    r.ui(UiMessage::Launch { app_id: "game".into() });
    let pid = r.app_pid("game");
    r.d.desktop_mut().open_sized(50, pid, "game.exe", 1024, 768);
    r.wait(1_000);
    assert!(matches!(r.d.state(), State::App { .. }));
    r.drain();
    // In an app, only Home is acted on.
    r.d.handle(Incoming::Input(Action::Down), r.now);
    assert!(r.drain().is_empty());
    r.ui(UiMessage::CloseApp { app_id: "game".into() });
    assert!(matches!(r.d.state(), State::Returning { .. }));
    r.wait(CLOSE_GRACE + 1_000);
    assert_eq!(*r.d.state(), State::Home);
    r.drain();

    r.ui(UiMessage::CloseApp { app_id: "game".into() });
    r.ui(UiMessage::Radio(launcher_core::protocol::RadioRequest::Stop));
    r.ui(UiMessage::CallForHelp { note: None });
    let m = r.drain();
    assert!(m.iter().any(|x| matches!(x, DaemonMessage::Notice { message } if message.contains("is not open"))));
    assert!(m.iter().any(|x| matches!(x, DaemonMessage::Radio { .. })));
    assert!(m.iter().any(|x| matches!(x, DaemonMessage::HelpFailed { .. })));
    let cec = r.ctl(CtlRequest::Cec(launcher_core::protocol::CecRequest::Status));
    assert!(!cec.ok && cec.message.unwrap().contains("not built yet"));
    let status = r.ctl(CtlRequest::Status).status.unwrap();
    assert!(status.background.is_empty());
}

// ----- Apps kept open in the background (`keepOpen`) -----

fn kept(id: &str) -> AppEntry {
    AppEntry { keep_open: true, ..program(id, FullscreenMode::Auto) }
}

impl Rig {
    /// Starts `id`, opens its window and waits until it is in front.
    fn open_app(&mut self, id: &str, window: WindowId) {
        self.ui(UiMessage::Launch { app_id: id.into() });
        let pid = self.app_pid(id);
        self.d.desktop_mut().open_sized(window, pid, &format!("{id}.exe"), 1024, 768);
        self.wait(1_000);
        assert_eq!(*self.d.state(), State::App { apps: vec![id.into()] });
    }

    fn home(&mut self) {
        self.d.handle(Incoming::Input(Action::Home), self.now);
    }

    /// `id` opened and hidden again.
    fn hide_app(&mut self, id: &str, window: WindowId) {
        self.open_app(id, window);
        self.home();
        assert_eq!(*self.d.state(), State::Home);
    }

    fn background(&mut self) -> Vec<String> {
        self.ctl(CtlRequest::Status).status.unwrap().background
    }

    fn starts_of(&self, id: &str) -> usize {
        self.d.desktop().spawned.iter().filter(|s| s.app == id).count()
    }

    fn minimized(&self, window: WindowId) -> bool {
        self.d.desktop().windows.iter().any(|w| w.window.id == window && w.minimized)
    }
}

/// The last `running` message: (every app, those in the background).
fn last_running(m: &[DaemonMessage]) -> Option<(Vec<String>, Vec<String>)> {
    m.iter().rev().find_map(|x| match x {
        DaemonMessage::Running { app_ids, background } => Some((app_ids.clone(), background.clone())),
        _ => None,
    })
}

fn ids(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| s.to_string()).collect()
}

#[test]
fn home_hides_an_app_kept_open_and_its_tile_brings_it_back() {
    let mut r = Rig::new("keep-hide", &[kept("tube")], &[]);
    r.open_app("tube", 50);
    r.drain();
    r.home();
    assert_eq!(*r.d.state(), State::Home, "home at once: nothing has to close");
    assert!(r.minimized(50));
    assert_eq!(r.d.desktop().foreground, Some(UI_WIN));
    assert!(!r.calls().contains(&Call::Close(50)));
    assert_eq!(r.calls().last(), Some(&Call::Taskbar(false)));
    r.wait(10_000);
    assert_eq!(*r.d.state(), State::Home);
    assert!(!r.calls().contains(&Call::Kill("tube".into())), "its processes stay");
    let m = r.drain();
    assert_eq!(states(&m), [SessionState::Home]);
    assert_eq!(last_running(&m), Some((ids(&["tube"]), ids(&["tube"]))));
    assert!(!m.iter().any(|x| matches!(x, DaemonMessage::AppExited { .. })));
    // A window that starts again hears it after `ready`.
    r.ui(UiMessage::Ready { protocol: PROTOCOL_VERSION, shell: "living-room".into() });
    assert_eq!(last_running(&r.drain()), Some((ids(&["tube"]), ids(&["tube"]))));

    // Its tile: the same window, full screen, no second start.
    let calls = r.calls().len();
    r.ui(UiMessage::Launch { app_id: "tube".into() });
    assert_eq!(*r.d.state(), State::App { apps: ids(&["tube"]) });
    assert_eq!(r.calls()[calls..], [Call::Raise(50), Call::Taskbar(true), Call::SetVisible(UI_WIN, false)]);
    assert_eq!(r.starts_of("tube"), 1);
    assert!(!r.minimized(50));
    r.wait(2_000);
    assert_eq!(*r.d.state(), State::App { apps: ids(&["tube"]) });
    assert!(r.d.desktop().is_fullscreen(50));
    assert_eq!(r.d.desktop().foreground, Some(50));
    assert_eq!(last_running(&r.drain()), Some((ids(&["tube"]), vec![])));
    let counts = ConfigPaths::new(&r.root).load_launches().unwrap().counts;
    assert_eq!(counts.get("tube"), Some(&2), "coming back counts as a use");

    // And hidden once more.
    r.home();
    assert_eq!(*r.d.state(), State::Home);
    assert!(r.minimized(50));
}

#[test]
fn a_window_that_lost_its_full_screen_behind_home_gets_it_back() {
    let mut r = Rig::new("keep-full", &[kept("tube")], &[]);
    r.hide_app("tube", 50);
    let w = r.d.desktop_mut().window_mut(50).unwrap();
    w.fullscreen = false;
    w.rect.width = 800;
    r.ui(UiMessage::Launch { app_id: "tube".into() });
    r.wait(500);
    assert!(r.d.desktop().is_fullscreen(50));
}

#[test]
fn home_while_an_app_kept_open_is_starting_closes_it() {
    let mut r = Rig::new("keep-starting", &[kept("tube")], &[]);
    r.ui(UiMessage::Launch { app_id: "tube".into() });
    r.home();
    assert!(matches!(r.d.state(), State::Returning { .. }));
    r.wait(CLOSE_GRACE + 1_000);
    assert_eq!(*r.d.state(), State::Home);
    assert!(r.background().is_empty());
}

#[test]
fn an_app_that_ends_in_the_background_is_forgotten() {
    let mut r = Rig::new("keep-exit", &[kept("tube")], &[]);
    r.hide_app("tube", 50);
    r.wait(1_000);
    r.drain();
    r.d.desktop_mut().end_tree("tube", 0);
    r.wait(1_000);
    let m = r.drain();
    assert_eq!(last_running(&m), Some((vec![], vec![])));
    // `appExited` would end the "Opening ..." of another app.
    assert!(!m.iter().any(|x| matches!(x, DaemonMessage::AppExited { .. })), "{m:?}");
    assert!(states(&m).is_empty(), "home stays home");
    r.open_app("tube", 51);
    assert_eq!(r.starts_of("tube"), 2, "a new start");
}

/// The program ended and left a helper behind: not an open app any more.
#[test]
fn what_an_ended_background_app_leaves_is_closed() {
    let mut r = Rig::new("keep-leftover", &[kept("tube")], &[]);
    r.hide_app("tube", 50);
    let pid = r.app_pid("tube");
    r.d.desktop_mut().trees.get_mut("tube").unwrap().insert(9_999);
    r.d.desktop_mut().end_process("tube", pid);
    r.wait(500);
    assert!(r.background().is_empty());
    r.wait(CLOSE_GRACE + 1_000);
    assert!(r.calls().contains(&Call::Kill("tube".into())));
    assert_eq!(last_running(&r.drain()), Some((vec![], vec![])));
}

#[test]
fn close_ends_an_app_in_front_or_in_the_background() {
    let mut r = Rig::new("keep-close", &[kept("tube")], &[]);
    let close = || UiMessage::CloseApp { app_id: "tube".into() };
    r.open_app("tube", 50);
    r.ui(close());
    assert!(matches!(r.d.state(), State::Returning { .. }), "closed for good, not hidden");
    r.wait(CLOSE_GRACE + 1_000);
    assert!(r.calls().contains(&Call::Kill("tube".into())));

    r.hide_app("tube", 51);
    r.wait(500);
    r.drain();
    r.ui(close());
    assert!(r.calls().contains(&Call::Close(51)));
    assert_eq!(*r.d.state(), State::Home);
    assert!(r.background().is_empty());
    r.ui(close());
    r.wait(500);
    let m = r.drain();
    assert_eq!(last_running(&m), Some((ids(&["tube"]), vec![])), "running until it is gone");
    assert!(!m.iter().any(|x| matches!(x, DaemonMessage::Notice { .. })), "asked twice: nothing to say");
    // Its tile chosen while it closes: it starts again once it is gone.
    r.ui(UiMessage::Launch { app_id: "tube".into() });
    assert_eq!(states(&r.drain()), [SessionState::Launching { app_id: "tube".into() }]);
    assert_eq!(r.starts_of("tube"), 2);
    r.wait(CLOSE_GRACE);
    assert_eq!(r.starts_of("tube"), 3);
    assert!(matches!(r.d.state(), State::Launching { .. }));
}

#[test]
fn home_calls_off_an_app_that_waits_for_a_close() {
    let mut r = Rig::new("keep-called-off", &[kept("tube")], &[]);
    r.hide_app("tube", 50);
    r.ui(UiMessage::CloseApp { app_id: "tube".into() });
    r.ui(UiMessage::Launch { app_id: "tube".into() });
    r.drain();
    r.home();
    assert_eq!(states(&r.drain()), [SessionState::Home], "the screen takes \"Opening\" away");
    r.wait(10_000);
    assert_eq!(r.starts_of("tube"), 1);
    assert_eq!(*r.d.state(), State::Home);
}

#[test]
fn a_second_app_runs_while_the_first_waits() {
    let mut r = Rig::new("keep-two", &[kept("tube"), program("game", FullscreenMode::Auto)], &[]);
    r.hide_app("tube", 50);
    r.open_app("game", 60);
    assert_eq!(r.background(), ["tube"]);
    assert_eq!(last_running(&r.drain()), Some((ids(&["game", "tube"]), ids(&["tube"]))));
    // On a TV box it shows itself over the game, twice: put away, never
    // closed. (On a shared PC a window in front is the person's choice.)
    r.ui(UiMessage::ScreenMode { mode: launcher_core::config::ScreenMode::TvBox });
    for _ in 0..2 {
        r.d.desktop_mut().raise(50);
        r.wait(4_000);
        assert_eq!(r.d.desktop().foreground, Some(60));
    }
    assert!(!r.calls().contains(&Call::Close(50)));
    // The game is not kept open: it closes, the other stays.
    r.home();
    r.wait(CLOSE_GRACE + 1_000);
    assert_eq!(*r.d.state(), State::Home);
    assert!(r.calls().contains(&Call::Kill("game".into())));
    assert!(!r.calls().contains(&Call::Kill("tube".into())));
    assert_eq!(r.background(), ["tube"]);
}

#[test]
fn over_the_limit_the_one_not_used_longest_closes() {
    let mut r = Rig::new("keep-limit", &[kept("a"), kept("b"), kept("c")], &[]);
    r.hide_app("a", 50);
    r.hide_app("b", 60);
    r.hide_app("c", 70);
    assert_eq!(r.background(), ["b", "c"], "two by default");
    assert!(r.calls().contains(&Call::Close(50)));
    r.wait(CLOSE_GRACE + 1_000);
    assert!(r.calls().contains(&Call::Kill("a".into())));
    assert_eq!(last_running(&r.drain()), Some((ids(&["b", "c"]), ids(&["b", "c"]))));

    // None allowed: Home closes as ever.
    let paths = ConfigPaths::new(&r.root);
    let mut config = paths.load_config().unwrap();
    config.max_background_apps = 0;
    paths.save_config(&config).unwrap();
    r.ctl(CtlRequest::Reload { what: ConfigFile::Config });
    r.wait(CLOSE_GRACE + 1_000);
    assert!(r.background().is_empty());
    r.open_app("a", 51);
    r.home();
    assert!(matches!(r.d.state(), State::Returning { .. }));
}

/// A Store app's window belongs to a process outside its tree: it is still
/// the app's window after a stay in the background.
#[test]
fn a_store_app_keeps_its_window_in_the_background() {
    let store =
        AppEntry { launch: Launch::StoreApp { app_user_model_id: "Contoso.Music_abc!App".into() }, ..kept("music") };
    let mut r = Rig::new("keep-store", &[store], &[]);
    r.ui(UiMessage::Launch { app_id: "music".into() });
    r.d.desktop_mut().end_tree("music", 0);
    r.d.desktop_mut().open_sized(72, 7_200, "music.exe", 1200, 800);
    r.wait(1_000);
    r.home();
    r.wait(3_000);
    assert_eq!(last_running(&r.drain()), Some((ids(&["music"]), ids(&["music"]))));
    r.ui(UiMessage::Launch { app_id: "music".into() });
    r.wait(1_000);
    assert_eq!((r.starts_of("music"), r.d.desktop().foreground), (1, Some(72)));
    r.home();
    r.ui(UiMessage::CloseApp { app_id: "music".into() });
    assert!(r.calls().contains(&Call::Close(72)));
    r.wait(1_000);
    assert_eq!(last_running(&r.drain()), Some((vec![], vec![])));
}

/// Two website tiles with one browser profile run in one browser, so the
/// hidden one closes before the other starts.
#[test]
fn an_app_that_shares_the_hidden_ones_browser_waits_until_it_is_closed() {
    let shared = |id: &str| {
        let mut app = AppEntry { keep_open: true, ..website(id, BrowserChoice::Auto) };
        if let Launch::Website { profile, .. } = &mut app.launch {
            *profile = ProfileMode::Shared("family".into());
        }
        app
    };
    let mut r = Rig::new("keep-shared", &[shared("news"), shared("films")], &[(BrowserKind::Edge, "msedge.exe")]);
    r.hide_app("news", 50);
    r.ui(UiMessage::Launch { app_id: "films".into() });
    assert!(r.calls().contains(&Call::Close(50)));
    assert_eq!(r.starts_of("films"), 0);
    r.d.desktop_mut().end_tree("news", 0);
    r.wait(500);
    assert_eq!(r.starts_of("films"), 1);
    assert!(matches!(r.d.state(), State::Launching { app, .. } if app == "films"));
}

#[test]
fn a_hidden_app_without_a_window_starts_again() {
    let mut r = Rig::new("keep-windowless", &[kept("tube")], &[]);
    r.hide_app("tube", 50);
    r.d.desktop_mut().windows.retain(|w| w.window.id != 50);
    r.wait(2_000);
    assert_eq!(r.background(), ["tube"], "its processes may still play");
    r.ui(UiMessage::Launch { app_id: "tube".into() });
    assert!(r.calls().contains(&Call::Kill("tube".into())));
    r.wait(500);
    assert_eq!(r.starts_of("tube"), 2);
}

#[test]
fn the_setting_is_saved_and_a_removed_tile_closes_its_hidden_app() {
    let mut r = Rig::new("keep-setting", &[program("tube", FullscreenMode::Auto)], &[]);
    let set = |on: bool| UiMessage::SetAppKeepOpen { app_id: "tube".into(), on };
    r.ui(set(true));
    assert!(r.drain().contains(&DaemonMessage::ConfigChanged { what: ConfigFile::Apps }));
    let saved = |r: &Rig| ConfigPaths::new(&r.root).load_apps().unwrap().0[0].keep_open;
    assert!(saved(&r));
    r.hide_app("tube", 50);
    r.ui(set(false));
    assert!(!saved(&r));
    r.wait(1_000);
    assert_eq!(r.background(), ["tube"], "what is open now stays open");
    r.ui(UiMessage::SetAppKeepOpen { app_id: "nope".into(), on: true });
    assert!(
        r.drain()
            .iter()
            .any(|m| matches!(m, DaemonMessage::Notice { message } if message.starts_with("The tile was not changed")))
    );
    r.ui(UiMessage::DeleteApp { app_id: "tube".into() });
    r.wait(500);
    assert!(r.background().is_empty(), "nobody could reach it any more");
    assert!(r.calls().contains(&Call::Close(50)));
}

/// What plays in a hidden app is still said: nothing in the daemon ties a
/// media session to the app in front.
#[test]
fn now_playing_goes_on_while_its_app_is_hidden() {
    use launcher_core::protocol::NowPlaying;
    use launcherd::ipc::JobDone;
    use launcherd::media::{MediaCommand, MediaLink};
    let mut r = Rig::new("keep-media", &[kept("tube")], &[]);
    let (media, commands) = MediaLink::for_test();
    r.d.set_services(Services { media, ..Services::default() });
    r.open_app("tube", 50);
    let film = NowPlaying { title: Some("Film".into()), playing: true, ..NowPlaying::default() };
    let message = DaemonMessage::NowPlaying { session: Some(film) };
    r.d.handle(Incoming::JobDone(JobDone { messages: vec![message.clone()], ..JobDone::default() }), r.now);
    r.drain();
    let _ = commands.try_iter().count();
    r.home();
    r.wait(5_000);
    let sent: Vec<MediaCommand> = commands.try_iter().collect();
    assert_eq!(sent, [MediaCommand::AtHome(true)], "only where the person is; the player is not touched");
    assert!(!r.drain().iter().any(|m| matches!(m, DaemonMessage::NowPlaying { .. })), "not taken away");
    r.ui(UiMessage::Ready { protocol: PROTOCOL_VERSION, shell: "living-room".into() });
    assert!(r.drain().contains(&message), "a new window hears it too");
}

#[test]
fn leaving_tenfoot_closes_the_hidden_apps() {
    let mut r = Rig::new("keep-leave", &[kept("tube")], &[]);
    r.hide_app("tube", 50);
    r.ui(UiMessage::ExitToDesktop);
    assert!(r.d.exit_requested());
    r.d.shutdown();
    assert!(r.calls().contains(&Call::Close(50)));
    assert!(r.d.desktop().running().is_empty());
}

fn installed_pwa(id: &str) -> AppEntry {
    AppEntry {
        launch: Launch::Website {
            url: String::new(),
            browser: BrowserChoice::Chrome,
            window_mode: WindowMode::App,
            user_agent: UserAgent::Default,
            profile: ProfileMode::UserProfile("Default".into()),
            installed_app_id: Some("abcdefghijklmnopabcdefghijklmnop".into()),
            block_ads: None,
        },
        ..program(id, FullscreenMode::Auto)
    }
}

/// An installed web app (PWA) opens in the person's own browser profile. When
/// that browser already runs, the started process hands over and ends; the
/// app's window comes from the running browser, outside the tree. Home closes
/// that window only: the person's browser is not ended.
#[test]
fn an_installed_web_app_hands_over_to_a_running_browser_and_home_closes_only_its_window() {
    let mut r = Rig::new(
        "pwa",
        &[installed_pwa("music")],
        &[(BrowserKind::Chrome, r"C:\Chrome\chrome.exe"), (BrowserKind::Edge, r"C:\Edge\msedge.exe")],
    );
    // The person's own browser, open before the launch.
    r.d.desktop_mut().open_sized(80, 8_000, "chrome.exe", 1000, 700);
    r.wait(500);
    r.ctl(CtlRequest::Launch { app_id: "music".into() });
    let s = r.d.desktop().spawned.last().unwrap().clone();
    assert_eq!(s.program, PathBuf::from(r"C:\Chrome\chrome.exe"));
    assert!(s.args.iter().any(|a| a == "--profile-directory=Default"), "{:?}", s.args);
    assert!(s.args.iter().any(|a| a == "--app-id=abcdefghijklmnopabcdefghijklmnop"));
    assert!(!s.args.iter().any(|a| a.starts_with("--user-data-dir=")), "never a Tenfoot profile: {:?}", s.args);
    r.d.desktop_mut().end_tree("music", 0);
    r.wait(1_000);
    assert!(matches!(r.d.state(), State::Launching { .. }), "a hand-over is not an exit: {:?}", r.d.state());
    r.d.desktop_mut().open_sized(81, 8_000, "chrome.exe", 1200, 800);
    r.wait(500);
    assert_eq!(*r.d.state(), State::App { apps: vec!["music".into()] });
    assert_eq!(r.d.takeover().target(), Some(("music", 81)));
    r.ctl(CtlRequest::Inject { action: Action::Home });
    assert!(r.calls().contains(&Call::Close(81)));
    assert!(!r.calls().contains(&Call::Close(80)), "the person's own browser window stays");
    r.wait(1_000);
    assert_eq!(*r.d.state(), State::Home);
}

/// The web app is installed in one browser only: another browser never stands in.
#[test]
fn an_installed_web_app_whose_browser_is_missing_fails_plainly() {
    let mut r = Rig::new("pwa-missing", &[installed_pwa("music")], &[(BrowserKind::Edge, r"C:\Edge\msedge.exe")]);
    r.ui(UiMessage::Launch { app_id: "music".into() });
    assert_eq!(*r.d.state(), State::Home);
    assert!(r.d.desktop().spawned.iter().all(|s| s.app != "music"), "Edge did not stand in");
    let m = r.drain();
    assert!(
        m.iter().any(|x| matches!(x, DaemonMessage::LaunchFailed { message, .. } if message.contains("Chrome"))),
        "{m:?}"
    );
}

/// Basic now playing (9 December 2026): the setting reaches the media worker
/// and config.json, the card's buttons go to the worker, what it says plays
/// reaches the UI (again after a restart), and it hears whether home shows.
#[test]
fn now_playing_follows_the_setting_and_home() {
    use launcher_core::protocol::{MediaRequest, NowPlaying};
    use launcherd::ipc::JobDone;
    use launcherd::media::{MediaCommand, MediaLink};

    let mut r = Rig::new("nowplaying", &[program("game", FullscreenMode::Auto)], &[]);
    let (media, commands) = MediaLink::for_test();
    r.d.set_services(Services { media, ..Services::default() });
    let got = |rx: &Receiver<MediaCommand>| rx.try_iter().collect::<Vec<_>>();
    assert_eq!(got(&commands), vec![MediaCommand::Show(false), MediaCommand::AtHome(true)], "off by default");

    r.ui(UiMessage::UiSettings {
        on_screen_keyboard: None,
        home_widgets: None,
        code_asks: None,
        show_now_playing: Some(true),
        ui_sounds: None,
    });
    assert_eq!(got(&commands), vec![MediaCommand::Show(true)]);
    assert!(ConfigPaths::new(&r.root).load_config().unwrap().show_now_playing, "saved");
    let m = r.drain();
    assert!(m.iter().any(|m| matches!(m, DaemonMessage::UiSettings { show_now_playing: true, .. })), "{m:?}");

    // The card's buttons.
    r.ui(UiMessage::Media(MediaRequest::Next));
    assert_eq!(got(&commands), vec![MediaCommand::Control(MediaRequest::Next)]);
    assert!(r.drain().is_empty(), "no 'not built yet' notice any more");

    // The worker's answer reaches the UI, and a restarted UI hears it again.
    let song = NowPlaying { title: Some("Song".into()), playing: true, ..NowPlaying::default() };
    let message = DaemonMessage::NowPlaying { session: Some(song) };
    r.d.handle(Incoming::JobDone(JobDone { messages: vec![message.clone()], ..JobDone::default() }), r.now);
    assert_eq!(r.drain(), vec![message.clone()]);
    r.ui(UiMessage::Ready { protocol: PROTOCOL_VERSION, shell: "living-room".into() });
    assert!(r.drain().contains(&message), "sent again after ready");

    // An app in front, then home again.
    r.ui(UiMessage::Launch { app_id: "game".into() });
    assert_eq!(got(&commands), vec![MediaCommand::AtHome(false)]);
    assert!(r.ctl(CtlRequest::Inject { action: Action::Home }).ok);
    r.wait(CLOSE_GRACE + 1_000);
    assert_eq!(*r.d.state(), State::Home);
    assert!(got(&commands).ends_with(&[MediaCommand::AtHome(true)]));

    // Off: the worker hears it; once it says nothing plays, a new UI hears
    // that nothing plays (review 12 December, #7: no old card stays).
    r.ui(UiMessage::UiSettings {
        on_screen_keyboard: None,
        home_widgets: None,
        code_asks: None,
        show_now_playing: Some(false),
        ui_sounds: None,
    });
    assert_eq!(got(&commands), vec![MediaCommand::Show(false)]);
    let none = DaemonMessage::NowPlaying { session: None };
    r.d.handle(Incoming::JobDone(JobDone { messages: vec![none], ..JobDone::default() }), r.now);
    r.drain();
    r.ui(UiMessage::Ready { protocol: PROTOCOL_VERSION, shell: "living-room".into() });
    let m = r.drain();
    assert!(m.contains(&DaemonMessage::NowPlaying { session: None }), "{m:?}");
    assert!(!m.iter().any(|m| matches!(m, DaemonMessage::NowPlaying { session: Some(_) })));
}

/// One text size (owner, 12 December 2026): an older saved theme with its
/// own text size starts with that size moved into Settings, General's, so the
/// UI is told the same overall size and the theme keeps none of its own.
#[test]
fn an_older_themes_text_size_moves_into_the_one_text_size_at_start() {
    let root = std::env::temp_dir().join(format!("tvl-runloop-fold-text-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let paths = ConfigPaths::new(&root);
    let mut skin = launcher_core::theme::safe_skin("living-room");
    skin.name = "Big blue".into();
    let name = launcher_core::theme::save_skin(&paths, &skin).unwrap();
    skin.text_scale = 1.5;
    launcher_core::config::write_json(&launcher_core::theme::skin_file(&paths, &name), &skin).unwrap();
    let mut config = paths.load_config().unwrap();
    config.active_shell = "living-room".into();
    config.active_skin = name.clone();
    paths.save_config(&config).unwrap();

    let opts = Options {
        paths: ConfigPaths::new(&root),
        profiles_root: root.join("profiles"),
        ui: UiCommand { program: "tenfoot.exe".into(), args: vec![] },
        browsers: HashMap::new(),
        too_old: Vec::new(),
        echo_log: false,
    };
    let (out_tx, out_rx) = channel();
    let mut d = Daemon::new(FakeDesktop::new(), opts, out_tx, Box::new(NoSession), 0);
    d.handle(Incoming::Ui(UiMessage::Ready { protocol: PROTOCOL_VERSION, shell: "living-room".into() }), 0);
    let said: Vec<DaemonMessage> = out_rx.try_iter().collect();
    assert!(
        said.iter().any(|m| matches!(m, DaemonMessage::Display { text_scale, .. } if *text_scale == 1.5)),
        "{said:?}"
    );
    assert_eq!(paths.load_config().unwrap().text_scale, 1.5);
    assert_eq!(launcher_core::theme::load_saved_skin(&paths, &name).unwrap().text_scale, 1.0);
    let _ = std::fs::remove_dir_all(&root);
}

/// App search and install from the TV (owner, 12 December 2026): `packages`
/// runs Find-Package.ps1 as a job; installing a package runs
/// Install-Package.ps1, says how far it got, then adds a tile for the app
/// that appeared. One install at a time; bad IDs never reach the script.
#[test]
fn windows_app_store_search_and_install() {
    use launcher_core::apps::RowsFile;
    use launcher_core::protocol::{CatalogReply, CatalogRequest, InstallStage, InstalledApp, InstalledKind};
    use launcherd::platform::fake::apps::FakeAppScan;

    let found = r#"RESULT: {"ok":true,"packages":[{"name":"VLC media player","id":"VideoLAN.VLC","version":"3.0.24","source":"winget"},{"name":"VLC","id":"XPDM1ZW6815MQM","source":"msstore"},{"name":"Bad","id":"-x","source":"winget"}]}"#;
    let installed = r#"RESULT: {"component":"package","ok":true,"message":"Installed.","name":"VLC media player"}"#;
    let scripts =
        Arc::new(FakeScripts::default().answer("Find-Package.ps1", &["Tenfoot: Windows app store", found], 0).answer(
            "Install-Package.ps1",
            &["STAGE: downloading", "  winget output", "STAGE: installing", "STAGE: done", installed],
            0,
        ));
    let shortcut = |name: &str| InstalledApp {
        name: name.into(),
        kind: InstalledKind::Shortcut,
        target: format!(r"C:\Start\{name}.lnk"),
    };
    let scan = Arc::new(
        FakeAppScan::new(vec![shortcut("Kodi")], vec![])
            .with_later(vec![shortcut("VLC media player"), shortcut("Uninstall VLC media player")]),
    );
    let mut r = Rig::new("packages", &[], &[]);
    let paths = ConfigPaths::new(&r.root);
    launcher_core::config::write_json(&paths.rows_file(), &RowsFile::single_row(vec![])).unwrap();
    let row = RowsFile::single_row(vec![]).rows[0].id.clone();
    let services = |scripts: Arc<FakeScripts>, apps: Arc<FakeAppScan>| Services {
        scripts,
        scripts_dir: Some(PathBuf::from("C:/setup")),
        apps,
        ..Services::default()
    };
    r.d.set_services(services(scripts.clone(), scan));
    r.drain();
    let catalog = |m: &[DaemonMessage]| -> Vec<CatalogReply> {
        m.iter()
            .filter_map(|x| match x {
                DaemonMessage::Catalog { reply } => Some(reply.clone()),
                _ => None,
            })
            .collect()
    };

    // The search: both sources, a bad ID from the script left out.
    r.ui(UiMessage::Catalog(CatalogRequest::Packages { query: "vlc".into() }));
    let replies = catalog(&r.drain());
    let [CatalogReply::Packages { query, packages, message: None }] = replies.as_slice() else { panic!("{replies:?}") };
    assert_eq!(query, "vlc");
    let ids: Vec<String> = packages.iter().map(|p| p.entry_id()).collect();
    assert_eq!(ids, ["winget:VideoLAN.VLC", "msstore:XPDM1ZW6815MQM"]);
    assert_eq!(scripts.calls(), ["Find-Package.ps1 -Query vlc"]);
    // A query that could be read as an option is refused here.
    r.ui(UiMessage::Catalog(CatalogRequest::Packages { query: "--help".into() }));
    let replies = catalog(&r.drain());
    assert!(matches!(&replies[..], [CatalogReply::Packages { message: Some(_), packages, .. }] if packages.is_empty()));
    assert_eq!(scripts.calls().len(), 1, "the script did not run");

    // Install: progress, the new shortcut found, a tile in the row.
    let install = |entry: &str| {
        UiMessage::Catalog(CatalogRequest::Install {
            entry_id: entry.into(),
            row_id: Some(row.clone()),
            name: Some("VLC media player".into()),
        })
    };
    r.ui(install("winget:VideoLAN.VLC"));
    let m = r.drain();
    let replies = catalog(&m);
    let stages: Vec<InstallStage> = replies
        .iter()
        .filter_map(|x| match x {
            CatalogReply::Progress { stage, .. } => Some(*stage),
            _ => None,
        })
        .collect();
    assert_eq!(stages, [InstallStage::Checking, InstallStage::Downloading, InstallStage::Installing]);
    let Some(CatalogReply::Done { entry_id, app_id: Some(app_id), message }) = replies.last() else {
        panic!("{replies:?}")
    };
    assert_eq!(entry_id, "winget:VideoLAN.VLC");
    assert_eq!(message, "VLC media player is installed and on your home screen.");
    assert!(m.contains(&DaemonMessage::ConfigChanged { what: ConfigFile::Apps }), "the home screen hears of it");
    let app: AppEntry = launcher_core::config::read_json(&paths.app_file(app_id)).unwrap().unwrap();
    assert_eq!(app.name, "VLC media player");
    assert!(matches!(&app.launch, Launch::Shortcut { path } if path.ends_with("VLC media player.lnk")), "{app:?}");
    let rows: RowsFile = launcher_core::config::read_json(&paths.rows_file()).unwrap().unwrap();
    assert_eq!(rows.rows[0].apps, std::slice::from_ref(app_id));
    assert_eq!(scripts.calls()[1], "Install-Package.ps1 -Id VideoLAN.VLC -Source winget");

    // Installed, but nothing new appeared (a Store app already listed, say).
    r.d.set_services(services(scripts.clone(), Arc::new(FakeAppScan::new(vec![shortcut("Kodi")], vec![]))));
    r.ui(install("msstore:XPDM1ZW6815MQM"));
    let replies = catalog(&r.drain());
    assert!(
        matches!(replies.last(), Some(CatalogReply::Done { app_id: None, message, .. })
            if message == "VLC media player is installed. Find it under Apps on this PC to add it."),
        "{replies:?}"
    );
    assert_eq!(scripts.calls()[2], "Install-Package.ps1 -Id XPDM1ZW6815MQM -Source msstore");

    // Bad IDs are refused before any script runs.
    for bad in ["winget:-h", "winget:a b", "msstore:abc", "msstore:XPDM1ZW6815MQM;calc"] {
        r.ui(install(bad));
        let replies = catalog(&r.drain());
        assert!(matches!(replies.as_slice(), [CatalogReply::Failed { .. }]), "{bad}: {replies:?}");
    }
    assert_eq!(scripts.calls().len(), 3);

    // One at a time: while the first runs (its answer not yet back on the
    // loop), a second is refused. A failed install says why, plainly.
    let failing = Arc::new(FakeScripts::default().answer(
        "Install-Package.ps1",
        &["STAGE: failed", r#"RESULT: {"ok":false,"message":"VLC could not be installed: winget stopped (code 5)."}"#],
        1,
    ));
    let (jobs, done) = channel();
    r.d.set_services(Services { jobs: Some(jobs), ..services(failing, Arc::new(FakeAppScan::default())) });
    r.ui(install("winget:VideoLAN.VLC"));
    r.ui(install("winget:Other.App"));
    let replies = catalog(&r.drain());
    assert!(
        replies.iter().any(|x| matches!(x, CatalogReply::Failed { entry_id: Some(e), message }
            if e == "winget:Other.App" && message.starts_with("Another app is still being added"))),
        "{replies:?}"
    );
    let first = done.recv_timeout(std::time::Duration::from_secs(10)).expect("the job ends");
    r.d.handle(first, r.now);
    let replies = catalog(&r.drain());
    assert!(
        matches!(replies.last(), Some(CatalogReply::Failed { message, .. }) if message.contains("code 5")),
        "{replies:?}"
    );
    // Its end lets the next one start.
    r.ui(install("winget:Other.App"));
    let next = done.recv_timeout(std::time::Duration::from_secs(10)).expect("the second install ran");
    r.d.handle(next, r.now);
    let replies = catalog(&r.drain());
    assert!(
        !replies.iter().any(|x| matches!(x, CatalogReply::Failed { message, .. } if message.starts_with("Another")))
    );
}

/// The phone remote (0.4.0): its buttons are the remote's on Tenfoot's own
/// screens, and the keys a TV remote sends in the window in front of an app.
#[test]
fn the_phones_buttons_reach_the_app_in_front() {
    use launcher_core::buttons::vk;
    use launcherd::platform::HandInput::Key;
    use launcherd::platform::fake::hand::FakeHand;
    let apps = [program("kodi", FullscreenMode::Off), website("tube", BrowserChoice::Auto)];
    let mut r = Rig::new("phone-hand", &apps, &[(BrowserKind::Edge, "msedge.exe")]);
    let hand = Arc::new(FakeHand::default());
    r.d.set_services(Services { hand: hand.clone(), ..Services::default() });

    // At home: the screen gets the button, Windows gets nothing but the volume.
    r.d.phone_button(Action::Down, r.now);
    assert!(r.drain().contains(&DaemonMessage::Input { action: Action::Down }));
    assert_eq!(hand.take(), []);
    r.d.phone_button(Action::VolumeUp, r.now);
    assert_eq!(hand.take(), [Key(vk::VOLUME_UP)]);

    for (app, back) in [("kodi", vk::ESCAPE), ("tube", vk::BROWSER_BACK)] {
        r.ui(UiMessage::Launch { app_id: app.into() });
        let pid = r.app_pid(app);
        r.d.desktop_mut().open_sized(50, pid, "app.exe", 1920, 1080);
        r.wait(1_000);
        assert!(matches!(r.d.state(), State::App { .. }), "{app}: {:?}", r.d.state());
        r.drain();
        for action in [Action::Up, Action::Ok, Action::Back] {
            r.d.phone_button(action, r.now);
        }
        assert_eq!(hand.take(), [Key(vk::UP), Key(vk::ENTER), Key(back)], "{app}");
        assert!(!r.drain().iter().any(|m| matches!(m, DaemonMessage::Input { .. })), "{app}");
        // Home is always Tenfoot's.
        r.d.phone_button(Action::Home, r.now);
        assert_eq!(hand.take(), []);
        r.wait(CLOSE_GRACE + 2_000);
        assert_eq!(*r.d.state(), State::Home, "{app}");
    }
}

/// The phone's Apps tab: opening goes through the screen, from home or from
/// another app; moving, hiding and websites are the daemon's.
#[test]
fn the_phone_opens_moves_hides_and_adds_apps() {
    use launcherd::supervisor::phone::AppChange;
    let apps = [program("kodi", FullscreenMode::Off), program("steam", FullscreenMode::Off)];
    let mut r = Rig::new("phone-apps", &apps, &[]);
    let opened =
        |m: &[DaemonMessage]| m.iter().any(|m| matches!(m, DaemonMessage::PhoneOpen { app_id } if app_id == "steam"));

    assert_eq!(r.d.phone_apps(AppChange::Open("steam".into()), r.now), "Opening steam.");
    assert!(opened(&r.drain()), "at home the screen opens it at once");
    assert!(r.d.phone_apps(AppChange::Open("nope".into()), r.now).starts_with("There is no app"));

    // From another app: that one closes first, as Home does.
    r.ui(UiMessage::Launch { app_id: "kodi".into() });
    let pid = r.app_pid("kodi");
    r.d.desktop_mut().open_sized(50, pid, "app.exe", 1920, 1080);
    r.wait(1_000);
    assert!(matches!(r.d.state(), State::App { .. }), "{:?}", r.d.state());
    assert_eq!(r.d.phone_apps(AppChange::Open("kodi".into()), r.now), "kodi is open already.");
    r.drain();
    r.d.phone_apps(AppChange::Open("steam".into()), r.now);
    r.wait(CLOSE_GRACE + 2_000);
    assert_eq!(*r.d.state(), State::Home);
    assert!(opened(&r.drain()), "once Tenfoot is back in front");

    let names = |r: &Rig| -> (Vec<String>, Vec<String>) {
        let shelf = r.d.phone_shelf();
        let ids = |apps: &[launcherd::supervisor::phone::PhoneApp]| apps.iter().map(|a| a.id.clone()).collect();
        (shelf.rows.iter().flat_map(|row| ids(&row.apps)).collect::<Vec<String>>(), ids(&shelf.hidden))
    };
    let list = |ids: &[&str]| ids.iter().map(ToString::to_string).collect::<Vec<_>>();
    assert_eq!(names(&r), (list(&["kodi", "steam"]), vec![]));
    assert_eq!(r.d.phone_apps(AppChange::Earlier("steam".into()), r.now), "steam moved.");
    assert_eq!(names(&r).0, list(&["steam", "kodi"]));
    assert_eq!(r.d.phone_apps(AppChange::Hide("kodi".into()), r.now), "kodi hidden.");
    assert_eq!(names(&r), (list(&["steam"]), list(&["kodi"])));
    r.d.phone_apps(AppChange::Show("kodi".into()), r.now);
    assert_eq!(names(&r), (list(&["steam", "kodi"]), vec![]));

    let site = |url: &str| AppChange::Site { url: url.into(), name: String::new() };
    assert!(r.d.phone_apps(site("not an address"), r.now).starts_with("That is not a website"));
    r.d.phone_apps(site("http://localhost/tv"), r.now);
    assert_eq!(names(&r).0, list(&["steam", "kodi", "localhost"]), "named after its address");
}

/// Paired phones: the screen hears of the list, the switch is kept, and with
/// no phone paired nothing listens.
#[test]
fn the_switch_for_paired_phones_is_kept_and_nothing_listens_without_a_phone() {
    let mut r = Rig::new("phone-pairs", &[], &[]);
    let paired = |m: &[DaemonMessage]| {
        m.iter().rev().find_map(|m| match m {
            DaemonMessage::PhonePaired { on, listening, phones } => Some((*on, *listening, phones.len())),
            _ => None,
        })
    };
    r.drain();
    r.ui(UiMessage::PhoneByItself { on: false });
    assert_eq!(paired(&r.drain()), Some((false, false, 0)));
    r.ui(UiMessage::PhoneByItself { on: true });
    assert_eq!(paired(&r.drain()), Some((true, false, 0)));
    r.ui(UiMessage::PhoneForget { id: "nobody".into() });
    r.ui(UiMessage::PhoneAnswer { id: 7, allow: true });
    r.wait(20_000);
    assert_eq!(paired(&r.drain()), Some((true, false, 0)), "an answer nobody asked for lets nobody in");
}
