//! The daemon's run loop (plan §3.3–3.6): starting, closing and ending app
//! process trees, starting and restarting the UI, and tying the state machine
//! (`state.rs`), the watchdog (`watchdog.rs`), feature C (`fullscreen.rs`), the
//! platform layer and IPC together.
//!
//! [`Daemon`] is written against the platform traits and takes the time as an
//! argument, so the tests run it on `FakeDesktop` with a fake clock. Every 500 ms
//! [`Daemon::tick`] takes a snapshot, feeds the state machine and the watchdog,
//! runs the fullscreen rules and carries out what they decide.
//!
//! ## Seams
//! - **Pipe servers** (`ipc/pipe.rs`): [`Hooks::start_pipes`] receives the
//!   sender for [`Incoming`] and the receiver of the UI outbox.
//! - **Input** (`input/`): [`Hooks::start_input`] receives a sender and the
//!   [`InputShared`] the loop keeps up to date (who is in front, the input
//!   test); each action arrives as `Incoming::Input` ([`send_action`]) and
//!   goes to [`Daemon::input`].
//! - **Session modes** (`session.rs`): implement [`SessionHandler`] and pass
//!   it in [`Hooks::session`]; autolaunch and shell-mode requests from the UI
//!   and `launcherctl` go to it, and its `tick` runs every 500 ms (the
//!   30-second revert).
//! - **Setup scripts** (`setup.rs`): [`Hooks::scripts`] runs PowerShell hidden.
//! - The other UI requests (icons, theme, display, weather, setup, and the
//!   Wave 2b stubs) are routed in `supervisor/requests.rs`. Slow work runs on
//!   a background thread and comes back as `Incoming::JobDone`.

mod background;
mod boot;
mod desktop;
mod files;
mod films;
mod games;
pub mod phone;
mod phone_apps;
mod phone_door;
mod phone_look;
mod phone_pairs;
mod radio;
mod requests;
mod sleep_timer;
mod update;
mod visualiser;
mod voice;

pub use files::FilesEvent;
pub use games::{FindSteam, GAME_GONE_AFTER, GAME_LAUNCH_LIMIT, GAME_WINDOWLESS_AFTER, GamesEvent};

use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::{Duration, Instant};

use launcher_core::apps::{AppEntry, BrowserChoice, Launch, ProfileMode, RowsFile};
use launcher_core::browsers::{BrowserKind, WebLaunch, backend, kind_name};
use launcher_core::config::{Config, ConfigPaths, ScreenMode};
use launcher_core::games::is_game;

#[cfg(windows)]
pub use crate::platform::windows::desktop::WinDesktop;
pub use crate::registry::{
    edit_rows, edit_rows_shown, remove_app_files, rename_app, rename_row, save_app_files, save_rows,
};
pub use boot::{USAGE, options_from_env, run_daemon, run_daemon_with, run_with_desktop};
use launcher_core::protocol::{
    Action, AutolaunchMethod, AutolaunchRequest, AutolaunchStatus, CecRequest, ConfigFile, CtlRequest, CtlResponse,
    DaemonMessage, DaemonStatus, NowPlaying, PROTOCOL_VERSION, SessionState, ShellModeRequest, ShellModeStatus,
    UiMessage, VIDEO_APP,
};

use crate::fullscreen::{self, AppKind, Scene, Takeover};
use crate::input::{Context as InputContext, InputShared};
use crate::ipc::{Incoming, JobDone, UiOutbox};
use crate::media::{MediaCommand, MediaLink};
use crate::platform::{
    AppProcesses, AppScan, FullscreenControl, HandInput, HiddenProcess, MediaSessions, NetworkControl, NoAppScan,
    NoNetworkControl, NoSounds, NoSystemKeyboard, PhoneHand, Sounds, SystemFacts, SystemKeyboard, WindowSystem,
};
use crate::setup::{NoScripts, Scripts};
use crate::state::{CLOSE_GRACE, Effect, Event, LAUNCH_TIMEOUT, Millis, Session, State};
use crate::watchdog::{self, Action as WdAction, DEFAULT_EXCEPTIONS, Phase, Snapshot, UiProcess, Watchdog, WindowId};
use launcher_core::buttons::vk;

/// The process-tree key of the launcher UI in `AppProcesses` (not a valid app ID).
pub const UI_KEY: &str = "@ui";
/// Passed to the UI when it must start with the safe theme (T8).
pub const SAFE_THEME_FLAG: &str = "--safe-theme";
/// The UI's executable (Tenfoot), next to `launcherd.exe` unless
/// `TV_LAUNCHER_UI` says otherwise.
pub const UI_EXE: &str = if cfg!(windows) { "tenfoot.exe" } else { "tenfoot" };
/// Passed to the UI by `launcherd --setup` (the installer's last page): open
/// the setup wizard.
pub const SETUP_FLAG: &str = "--setup";
/// Store apps are spawned as this prefix plus their app user model ID; the
/// Windows `AppProcesses` activates them instead of running a program.
pub const STORE_APP_PREFIX: &str = "shell:AppsFolder\\";
/// If apps still have not gone this long after the graceful close started,
/// the daemon goes home anyway (rule 4: Home always ends in `Home`).
pub const FORCE_HOME_AFTER: Millis = CLOSE_GRACE + 5_000;
/// Time a restarted UI gets before rules 1 and 6 look at it again.
pub const UI_START_ALLOWANCE: Millis = 3_000;
const LOG_LINES: usize = 500;

/// Everything all three platform traits offer: what the run loop needs.
pub trait Desktop: WindowSystem + FullscreenControl + AppProcesses {}
impl<T: WindowSystem + FullscreenControl + AppProcesses> Desktop for T {}

/// How to start the launcher UI.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UiCommand {
    pub program: PathBuf,
    pub args: Vec<String>,
}

/// What the daemon needs to know about this computer.
#[derive(Clone, Debug)]
pub struct Options {
    pub paths: ConfigPaths,
    /// `%LOCALAPPDATA%\tv-launcher\profiles` (plan §3.8).
    pub profiles_root: PathBuf,
    pub ui: UiCommand,
    /// Installed browsers new enough for streaming sites, and their executables.
    pub browsers: HashMap<BrowserKind, PathBuf>,
    /// Installed browsers too old for them, with their major version
    /// (`browsers::is_too_old`): never used, only named in messages.
    pub too_old: Vec<(BrowserKind, u32)>,
    /// Print log lines to stderr as well.
    pub echo_log: bool,
}

/// A session handler's answer: messages for the UI and, when something went
/// wrong, the reason in plain words. Both are delivered (a refused shell mode
/// still sends its self-check items and status).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SessionReply {
    pub messages: Vec<DaemonMessage>,
    pub error: Option<String>,
}

impl SessionReply {
    pub fn failed(error: impl Into<String>) -> SessionReply {
        SessionReply { messages: Vec::new(), error: Some(error.into()) }
    }
}

/// Feature B and D requests (`session.rs`).
pub trait SessionHandler {
    fn autolaunch(&mut self, request: AutolaunchRequest, now: Millis) -> SessionReply;
    fn shell_mode(&mut self, request: ShellModeRequest, now: Millis) -> SessionReply;
    /// Every 500 ms (for example the 30-second "keep these changes?" countdown).
    fn tick(&mut self, now: Millis) -> SessionReply;
    fn autolaunch_status(&self) -> AutolaunchStatus;
    fn shell_mode_status(&self) -> ShellModeStatus;
    /// Writes the real autolaunch and shell-mode state into `config`; true
    /// when it changed (the run loop then saves config.json).
    fn sync_config(&self, _config: &mut Config) -> bool {
        false
    }
    /// For the setup wizard's TV-account step.
    fn facts(&self) -> SystemFacts {
        SystemFacts::default()
    }
}

/// Stands in where there is no session code (other platforms, tests).
pub struct NoSession;

impl SessionHandler for NoSession {
    fn autolaunch(&mut self, _: AutolaunchRequest, _: Millis) -> SessionReply {
        SessionReply::failed("Starting with Windows is not built into this launcher.")
    }
    fn shell_mode(&mut self, _: ShellModeRequest, _: Millis) -> SessionReply {
        SessionReply::failed("Shell mode is not built into this launcher.")
    }
    fn tick(&mut self, _: Millis) -> SessionReply {
        SessionReply::default()
    }
    fn autolaunch_status(&self) -> AutolaunchStatus {
        AutolaunchStatus { enabled: false, method: AutolaunchMethod::None, auto_sign_in: None }
    }
    fn shell_mode_status(&self) -> ShellModeStatus {
        ShellModeStatus::Off
    }
}

/// Sends a remote, keyboard or gamepad action into the run loop (the input
/// layer's seam). False when the run loop is gone.
pub fn send_action(incoming: &Sender<Incoming>, action: Action) -> bool {
    incoming.send(Incoming::Input(action)).is_ok()
}

/// What the run loop uses besides the desktop: the setup scripts, the input
/// thread's shared state, and the channel background jobs answer on. The
/// default has no scripts and runs jobs on the loop itself (tests).
#[derive(Clone)]
pub struct Services {
    pub scripts: Arc<dyn Scripts>,
    /// `scripts/setup` (development) or `setup\` next to the daemon.
    pub scripts_dir: Option<PathBuf>,
    pub input: InputShared,
    /// `None`: jobs run at once, on the loop.
    pub jobs: Option<Sender<Incoming>>,
    /// Jellyfin discovery and address checks.
    pub network: Arc<dyn crate::jellyfin::Network>,
    /// Weather lookups (`weather::http_get` in the daemon).
    pub http_get: fn(&str) -> Result<String, String>,
    /// Network status and Wi-Fi (`network.rs`; added on slint-rebuild).
    pub wifi: Arc<dyn NetworkControl>,
    /// The system's on-screen keyboard (`systemKeyboard`; added on slint-rebuild).
    pub keyboard: Arc<dyn SystemKeyboard>,
    /// The phone remote's pointer and keys in the window in front (0.4.0).
    pub hand: Arc<dyn PhoneHand>,
    /// The apps already on this PC, read only (the app library; added on slint-rebuild).
    pub apps: Arc<dyn AppScan>,
    /// Voice to text (added on slint-rebuild): the microphones, the
    /// recognizer and the model download.
    pub microphones: Arc<dyn crate::voice::Microphones>,
    pub recognizer: Arc<dyn crate::voice::Recognizer>,
    pub download: voice::DownloadFn,
    /// The signed updater (added on slint-rebuild): the release source, the
    /// installer runner, the key and the folders.
    pub update: crate::update::UpdateServices,
    /// Basic now playing (9 December 2026): the media worker's commands.
    /// The default goes nowhere (tests, a platform without media sessions).
    pub media: MediaLink,
    /// Internet radio (16 December 2026): the station list, the hidden mpv,
    /// and the other programs' sound.
    pub radio: Arc<crate::radio::Directory>,
    pub player: crate::player::Player,
    pub sounds: Arc<dyn Sounds>,
    /// What the PC plays, for the visualizer (16 December 2026).
    pub played: Arc<dyn crate::visualiser::PlayedSound>,
    /// Where Steam is, for the Games wall (16 December 2026).
    pub steam: FindSteam,
}

fn no_http(_: &str) -> Result<String, String> {
    Err("no network in this build".into())
}

impl Default for Services {
    fn default() -> Services {
        Services {
            scripts: Arc::new(NoScripts),
            scripts_dir: None,
            input: InputShared::default(),
            jobs: None,
            network: Arc::new(crate::jellyfin::NoNetwork),
            http_get: no_http,
            wifi: Arc::new(NoNetworkControl),
            keyboard: Arc::new(NoSystemKeyboard),
            hand: Arc::new(crate::platform::NoPhoneHand),
            apps: Arc::new(NoAppScan),
            microphones: Arc::new(crate::voice::NoMicrophones),
            recognizer: Arc::new(crate::voice::NoRecognizer),
            download: Arc::new(voice::no_download),
            update: crate::update::UpdateServices::default(),
            media: MediaLink::default(),
            radio: Arc::new(crate::radio::Directory::new(Box::new(crate::radio::NoNetwork))),
            player: crate::player::Player::default(),
            sounds: Arc::new(NoSounds),
            steam: Arc::new(|| None),
            played: Arc::new(crate::visualiser::NoPlayedSound),
        }
    }
}

/// A setup self-test in progress: open the app, go home, check.
#[derive(Clone, Debug)]
struct SelfTest {
    id: u64,
    app: String,
    since: Millis,
    /// Home was pressed after the app's window appeared.
    returning: bool,
}

/// How long a self-test may take before it counts as failed.
const SELF_TEST_LIMIT: Millis = 60_000;

/// The launcher UI process the daemon started.
#[derive(Clone, Copy, Debug)]
struct UiRun {
    pid: u32,
    started_at: Millis,
}

pub struct Daemon<D: Desktop> {
    backup_busy: bool,
    phone: Option<phone::Remote>,
    phones: phone_pairs::Phones,
    /// An app chosen on the phone, until Tenfoot is in front to open it.
    phone_next: Option<(String, Millis)>,
    sleep_timer: sleep_timer::SleepTimer,
    desk: D,
    opts: Options,
    session: Session,
    watchdog: Watchdog,
    takeover: Takeover,
    handler: Box<dyn SessionHandler>,
    outbox: UiOutbox,
    config: Config,
    apps: BTreeMap<String, AppEntry>,
    ui: Option<UiRun>,
    /// A UI start waiting for its backoff: (when, safe theme).
    ui_pending: Option<(Millis, bool)>,
    ui_window: Option<WindowId>,
    safe_theme: bool,
    last_heartbeat: Option<Millis>,
    /// Foreign copies of the UI program and when they were first seen.
    foreign_ui: BTreeMap<u32, Millis>,
    /// Apps whose exit has been passed on, so it is passed on once.
    exit_reported: BTreeSet<String>,
    /// When each app was last started, as a count that only goes up: of the
    /// apps sharing one browser profile, the last one started owns the
    /// browser's "Still open" (owner, 12 December).
    launch_order: BTreeMap<String, u64>,
    /// The launch that failed before its process started, with the message
    /// already sent (so the state machine's generic message is not sent too).
    quiet_failure: Option<String>,
    exit_requested: bool,
    log: VecDeque<String>,
    services: Services,
    self_test: Option<SelfTest>,
    /// The last launch failure (app, message), for a running self-test.
    last_failure: Option<(String, String)>,
    /// The last network status the watcher reported (`None` before its first look).
    network: Option<launcher_core::protocol::NetworkStatus>,
    /// The app library (`resources/catalog.json`, or the built-in copy).
    catalog: Arc<launcher_core::catalog::Catalog>,
    /// Voice to text: listening, recognizing, the model download.
    voice: crate::voice::VoiceRun,
    /// The updater: checks, the download, installing, going back.
    update: update::UpdateRun,
    /// What the media worker last said plays (sent again to a new UI).
    now_playing: Option<NowPlaying>,
    /// The running and the background apps as last said to the UI (`None`
    /// before a UI is ready); a change is said at the next tick (review
    /// 12 December, #2).
    running_said: Option<(Vec<String>, Vec<String>)>,
    /// Tenfoot stepped aside for the desktop (`desktop.rs`).
    aside: Option<desktop::Aside>,
    /// Shared PC: the other window seen in front at the last tick.
    aside_seen: Option<WindowId>,
    /// The Windows app store package being installed (its `entryId`): one
    /// install at a time (`packages.rs`).
    package_install: Option<String>,
    /// Internet radio: the last search, what plays (`radio.rs`).
    radio: crate::radio::RadioRun,
    /// The visualizer listens while this is held (`visualiser.rs`).
    visualiser: Option<Sender<()>>,
    /// Files: the video that is open, the newest requests (`files.rs`).
    files: files::FilesRun,
    games: games::GamesRun,
    /// Apps kept open behind the launcher (`background.rs`).
    background: background::BackgroundRun,
}

/// The browser profile an app shares with other apps, if it does: a named
/// shared profile, or the person's own browser profile (an installed web app).
fn shared_profile(app: &AppEntry) -> Option<String> {
    match &app.launch {
        Launch::Website { profile: ProfileMode::Shared(name), .. } => Some(format!("shared:{name}")),
        Launch::Website { profile: ProfileMode::UserProfile(name), browser, .. } => {
            Some(format!("user:{browser:?}:{name}"))
        }
        _ => None,
    }
}

fn phase_of(state: &State) -> Phase {
    match state {
        State::Booting { .. } => Phase::Starting,
        State::Home => Phase::Home,
        State::Launching { .. } | State::Returning { .. } => Phase::Busy,
        State::App { .. } => Phase::App,
    }
}

fn apps_of(state: &State) -> Vec<String> {
    match state {
        State::Launching { app, .. } => vec![app.clone()],
        State::App { apps } | State::Returning { apps, .. } => apps.clone(),
        State::Booting { .. } | State::Home => Vec::new(),
    }
}

impl<D: Desktop> Daemon<D> {
    /// Starts the session: loads the config folder and starts the UI.
    pub fn new(desk: D, opts: Options, outbox: UiOutbox, handler: Box<dyn SessionHandler>, now: Millis) -> Daemon<D> {
        let (session, effects) = Session::start(now);
        let mut d = Daemon {
            desk,
            opts,
            session,
            watchdog: Watchdog::default(),
            takeover: Takeover::new(),
            handler,
            outbox,
            config: Config::default(),
            apps: BTreeMap::new(),
            ui: None,
            ui_pending: None,
            ui_window: None,
            safe_theme: false,
            backup_busy: false,
            phone: None,
            phones: phone_pairs::Phones::default(),
            phone_next: None,
            sleep_timer: Default::default(),
            last_heartbeat: None,
            foreign_ui: BTreeMap::new(),
            exit_reported: BTreeSet::new(),
            launch_order: BTreeMap::new(),
            quiet_failure: None,
            exit_requested: false,
            log: VecDeque::new(),
            services: Services::default(),
            self_test: None,
            last_failure: None,
            network: None,
            catalog: Arc::new(launcher_core::catalog::Catalog::builtin()),
            voice: crate::voice::VoiceRun::default(),
            update: update::UpdateRun::default(),
            now_playing: None,
            running_said: None,
            aside: None,
            aside_seen: None,
            package_install: None,
            radio: crate::radio::RadioRun::default(),
            visualiser: None,
            files: files::FilesRun::default(),
            games: games::GamesRun::default(),
            background: background::BackgroundRun::default(),
        };
        let (catalog, refused) = launcher_core::catalog::Catalog::load();
        if let Some(why) = refused {
            d.log(why);
        }
        d.catalog = Arc::new(catalog);
        // One text size (owner, 12 December 2026): an older saved theme's
        // own size moves into Settings, General's once, before it is read.
        match launcher_core::theme::fold_skin_text_scale(&d.opts.paths) {
            Ok(Some(scale)) => d.log(format!("the theme's own text size moved into the text size ({scale})")),
            Ok(None) => {}
            Err(e) => d.log(format!("the theme's own text size could not be moved: {e}")),
        }
        match launcher_core::theme::keep_earlier_looks(&d.opts.paths) {
            Ok(true) => d.log("One row keeps the picture and the weather box it had"),
            Ok(false) => {}
            Err(e) => d.log(format!("the earlier look could not be kept: {e}")),
        }
        d.reload();
        d.apply(effects, now);
        d
    }

    /// Plugs in the setup scripts, the input thread's shared state and the
    /// job channel (`run_with_desktop` does this; tests may use fakes).
    pub fn set_services(&mut self, services: Services) {
        self.services = services;
        self.services.media.send(MediaCommand::Show(self.config.show_now_playing));
        self.sync_input_context();
        self.update_start();
    }

    /// Tells the input thread and the media worker who is in front: the
    /// launcher at home, the desktop when Tenfoot stepped aside there, an app
    /// otherwise.
    fn sync_input_context(&self) {
        let home = *self.session.state() == State::Home;
        let ctx = match (home, self.aside.is_some()) {
            (true, true) => InputContext::Desktop,
            (true, false) => InputContext::Home,
            (false, _) => InputContext::App,
        };
        self.services.input.set_context(ctx);
        self.services.media.send(MediaCommand::AtHome(home));
    }

    pub fn desktop(&self) -> &D {
        &self.desk
    }

    pub fn desktop_mut(&mut self) -> &mut D {
        &mut self.desk
    }

    pub fn state(&self) -> &State {
        self.session.state()
    }

    pub fn takeover(&self) -> &Takeover {
        &self.takeover
    }

    /// The most recent log lines, oldest first.
    pub fn log_lines(&self) -> impl Iterator<Item = &str> {
        self.log.iter().map(String::as_str)
    }

    /// True after `exitToDesktop`: the loop ends and the desktop comes back.
    pub fn exit_requested(&self) -> bool {
        self.exit_requested
    }

    fn log(&mut self, line: impl Into<String>) {
        let line = line.into();
        if self.opts.echo_log {
            static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
            let secs = START.get_or_init(std::time::Instant::now).elapsed().as_secs_f64();
            eprintln!("[{secs:7.1}s] launcherd: {line}");
        }
        if self.log.len() == LOG_LINES {
            self.log.pop_front();
        }
        self.log.push_back(line);
    }

    fn send(&mut self, message: DaemonMessage) {
        // No UI connected is normal (starting, restarting); the state is sent
        // again when it connects.
        let _ = self.outbox.send(message);
    }

    /// Re-reads `config.json` and the app files. Broken files are logged, never fatal.
    pub fn reload(&mut self) {
        let showed = self.config.show_now_playing;
        match self.opts.paths.load_config() {
            Ok(c) => self.config = c,
            Err(e) => self.log(format!("config.json could not be read, using defaults: {e}")),
        }
        self.session.set_background_limit(self.config.max_background_apps as usize);
        // A hand-edited config.json may have turned now playing on or off.
        if self.config.show_now_playing != showed {
            self.services.media.send(MediaCommand::Show(self.config.show_now_playing));
        }
        match self.opts.paths.load_apps() {
            Ok((apps, broken)) => {
                self.apps = apps.into_iter().map(|a| (a.id.clone(), a)).collect();
                for b in broken {
                    self.log(format!("app file skipped: {b}"));
                }
            }
            Err(e) => self.log(format!("the apps folder could not be read: {e}")),
        }
        self.show_phone_apps();
    }

    fn feed(&mut self, event: Event, now: Millis) {
        let effects = self.session.handle(event, now);
        self.apply(effects, now);
    }

    fn apply(&mut self, effects: Vec<Effect>, now: Millis) {
        let mut spawn_failures = Vec::new();
        for effect in effects {
            match effect {
                Effect::RestartUi { after_ms, safe_theme } => self.schedule_ui(now, after_ms, safe_theme),
                Effect::ThemeReset => {
                    self.update_ui_failed_thrice();
                    self.log("the launcher screen failed three times in a row; starting it with the safe theme");
                    self.send(DaemonMessage::ThemeReset {
                        reason: "The launcher had trouble starting, so it is using the plain theme.".into(),
                    });
                }
                Effect::Spawn(app) => {
                    if let Err(message) = self.spawn_app(&app, now) {
                        spawn_failures.push((app, message));
                    }
                }
                Effect::HideUi => {
                    if let Some(id) = self.ui_window {
                        self.desk.set_visible(id, false);
                    }
                }
                Effect::ShowUi => {
                    if let Some(id) = self.ui_window {
                        self.desk.set_visible(id, true);
                    }
                }
                Effect::RaiseUi => self.raise_ui(),
                Effect::RequestClose(apps) => self.request_close(&apps),
                Effect::KillTree(apps) => {
                    for app in &apps {
                        self.log(format!("{app}: did not close in time; ending all its processes"));
                        self.desk.kill_tree(app);
                    }
                }
                Effect::HideApps(apps) => {
                    for app in &apps {
                        self.hide_app(app);
                    }
                }
                Effect::ShowApps(apps) => {
                    for app in &apps {
                        self.show_app_again(app, now);
                    }
                }
                Effect::Notify(state) => {
                    self.session_changed();
                    self.sync_input_context();
                    if state == SessionState::Home {
                        self.takeover.home(&mut self.desk);
                        self.exit_reported.clear();
                        // The UI was hidden and silent (plan §6.4 rule 7): its
                        // heartbeat clock starts again now that it is shown.
                        if self.last_heartbeat.is_some() {
                            self.last_heartbeat = Some(now);
                        }
                    }
                    self.send(DaemonMessage::State { state });
                }
                Effect::LaunchFailed { app, message } => {
                    if self.quiet_failure.as_deref() == Some(app.as_str()) {
                        self.quiet_failure = None;
                    } else {
                        self.log(format!("{app}: {message}"));
                        self.last_failure = Some((app.clone(), message.clone()));
                        self.send(DaemonMessage::LaunchFailed { app_id: app, message });
                    }
                }
            }
        }
        for (app, message) in spawn_failures {
            self.log(format!("{app}: could not start: {message}"));
            self.last_failure = Some((app.clone(), message.clone()));
            self.send(DaemonMessage::LaunchFailed { app_id: app.clone(), message });
            self.quiet_failure = Some(app);
            self.feed(Event::AppsGone, now);
            self.quiet_failure = None;
        }
    }

    // ----- the UI -------------------------------------------------------------

    fn schedule_ui(&mut self, now: Millis, after_ms: Millis, safe_theme: bool) {
        if self.ui.take().is_some() {
            self.desk.kill_tree(UI_KEY);
        }
        self.ui_window = None;
        self.last_heartbeat = None;
        self.watchdog.ui_restart_scheduled(now + after_ms + UI_START_ALLOWANCE);
        self.ui_pending = Some((now + after_ms, safe_theme));
        if after_ms == 0 {
            self.start_ui_if_due(now);
        }
    }

    fn start_ui_if_due(&mut self, now: Millis) {
        let Some((at, safe_theme)) = self.ui_pending else { return };
        if now < at {
            return;
        }
        self.ui_pending = None;
        let mut args = self.opts.ui.args.clone();
        if safe_theme {
            args.push(SAFE_THEME_FLAG.into());
        }
        let program = self.opts.ui.program.clone();
        match self.desk.spawn(UI_KEY, &program, &args, None) {
            Ok(pid) => {
                // `--setup` opens the wizard once; a restarted window opens home.
                self.opts.ui.args.retain(|a| a != SETUP_FLAG);
                self.safe_theme = safe_theme;
                self.ui = Some(UiRun { pid, started_at: now });
            }
            Err(e) => self.log(format!("could not start the launcher screen ({}): {e}", program.display())),
        }
    }

    fn ui_process_name(&self) -> String {
        self.opts.ui.program.file_name().map(|n| n.to_string_lossy().to_ascii_lowercase()).unwrap_or_default()
    }

    /// Plan §4.3 ladder for the UI: show and raise it; if something else holds
    /// the front, minimize that and raise again. Closing the intruder is the
    /// watchdog's last step (rule 2, after three attempts).
    fn raise_ui(&mut self) {
        let Some(ui) = self.ui_window else { return };
        self.desk.set_visible(ui, true);
        if self.desk.raise(ui) {
            return;
        }
        let windows = self.desk.windows();
        let front = self.desk.foreground().and_then(|f| windows.into_iter().find(|w| w.id == f));
        if let Some(w) = front
            && w.id != ui
            && !DEFAULT_EXCEPTIONS.contains(&w.process.as_str())
        {
            self.desk.minimize(w.id);
            if self.desk.raise(ui) {
                return;
            }
        }
        self.log("could not bring the home screen to the front yet; trying again");
    }

    // ----- apps ---------------------------------------------------------------

    /// The browser for a website tile. A missing choice is never a failure:
    /// another installed browser stands in. `profile` is the tile's profile
    /// folder name (`None` for the person's own profile).
    fn pick_browser(
        &mut self,
        choice: BrowserChoice,
        profile: Option<&str>,
        block_ads: bool,
    ) -> Result<(BrowserKind, PathBuf), String> {
        let wanted = match choice {
            BrowserChoice::Auto => self.config.default_browser,
            named => installed_browser(named),
        };
        if let Some(kind) = wanted {
            if let Some(path) = self.opts.browsers.get(&kind) {
                return Ok((kind, path.clone()));
            }
            self.log(format!("{kind:?} is not installed; using another browser"));
        }
        // Helium first once it is there (fastest, and its ad blocking keeps a
        // weak processor nearly idle on busy sites: owner's benchmark,
        // 12 December), then Brave (it blocks ads; brother, 9 December);
        // Edge, which every Windows has, stands in. But a site that already
        // has a profile folder in a browser (signed in there) stays in it, so
        // installing Helium or Brave signs nobody out.
        // A site that refuses ad blockers (Pluto TV) needs blocking off:
        // Helium's blocker cannot be turned off from outside, so it comes
        // last and an old Helium profile does not keep the site there.
        // LibreWolf and Waterfox come after Firefox: recognised, not preferred
        // (no app window per site, more memory; owner, 12 December).
        use BrowserKind as B;
        let order = if block_ads {
            [B::Helium, B::Brave, B::Edge, B::Chrome, B::Firefox, B::LibreWolf, B::Waterfox]
        } else {
            [B::Brave, B::Chrome, B::Edge, B::Firefox, B::LibreWolf, B::Waterfox, B::Helium]
        };
        let used = |kind: BrowserKind| {
            (block_ads || kind != BrowserKind::Helium)
                && profile
                    .is_some_and(|name| self.opts.profiles_root.join(format!("{name}-{}", kind_name(kind))).is_dir())
        };
        let kind = order
            .into_iter()
            .filter(|kind| self.opts.browsers.contains_key(kind))
            .find(|&kind| used(kind))
            .or_else(|| order.into_iter().find(|kind| self.opts.browsers.contains_key(kind)));
        if let Some(kind) = kind {
            return Ok((kind, self.opts.browsers[&kind].clone()));
        }
        if !self.opts.too_old.is_empty() {
            let line = missing_line(&too_old_what(&self.opts.too_old), TOO_OLD_HOW);
            if self.opts.echo_log {
                println!("{line}");
            }
            return Err(launcher_core::sentences::browsers_too_old());
        }
        let line = missing_line(
            "a web browser (Edge, Helium, Brave or Chrome)",
            "install Helium, Brave or Chrome, then try again",
        );
        if self.opts.echo_log {
            println!("{line}");
        }
        Err(if cfg!(target_os = "android") {
            "Websites can't open from Tenfoot on this TV."
        } else {
            "No web browser is installed. Ask your helper to install one."
        }
        .into())
    }

    /// The program and arguments for an app (plan §3.6 step 1).
    fn command_for(&mut self, app: &AppEntry) -> Result<(PathBuf, Vec<String>, Option<PathBuf>), String> {
        match &app.launch {
            Launch::Website { url, browser, window_mode, user_agent, profile, installed_app_id, block_ads } => {
                let block_ads = block_ads.unwrap_or_else(|| !launcher_core::catalog::refuses_ad_blockers(url));
                let (kind, exe) = match (profile, installed_browser(*browser)) {
                    // An installed web app lives in one browser: no other stands in.
                    (ProfileMode::UserProfile(_), Some(kind)) => match self.opts.browsers.get(&kind) {
                        Some(path) => (kind, path.clone()),
                        None => {
                            return Err(format!("This web app needs {}, which is not installed.", browser_name(kind)));
                        }
                    },
                    _ => {
                        let folder = match profile {
                            ProfileMode::Separate => Some(app.id.as_str()),
                            ProfileMode::Shared(name) => Some(name.as_str()),
                            ProfileMode::UserProfile(_) => None,
                        };
                        self.pick_browser(*browser, folder, block_ads)?
                    }
                };
                let monitor = self.desk.tv_monitor();
                let screen = (monitor.width.max(640) as u32, monitor.height.max(480) as u32);
                let launch = WebLaunch {
                    app_id: &app.id,
                    url,
                    window_mode: *window_mode,
                    fullscreen: app.fullscreen,
                    user_agent,
                    profile,
                    installed_app_id: installed_app_id.as_deref(),
                    profiles_root: &self.opts.profiles_root,
                    screen,
                };
                let note = ad_blocking(&app.id, kind, &launch, block_ads);
                let args = backend(kind).args(&launch);
                if let Some(line) = note {
                    self.log(line);
                }
                Ok((exe, args, None))
            }
            Launch::Program { command, args, working_dir } => {
                let program = PathBuf::from(command);
                if program.is_absolute() && !program.exists() {
                    return Err(format!("The program was not found: {command}"));
                }
                Ok((program, args.clone(), working_dir.as_ref().map(PathBuf::from)))
            }
            Launch::Shortcut { path } => {
                let program = PathBuf::from(path);
                if !program.exists() {
                    return Err(format!("The shortcut was not found: {path}"));
                }
                Ok((program, Vec::new(), None))
            }
            Launch::BuiltIn { .. } => Err("This tile opens inside Tenfoot.".into()),
            Launch::StoreApp { app_user_model_id } => {
                Ok((PathBuf::from(format!("{STORE_APP_PREFIX}{app_user_model_id}")), Vec::new(), None))
            }
        }
    }

    /// An app by its ID: a tile's, the video opened from Files, or a game.
    fn app(&self, id: &str) -> Option<&AppEntry> {
        if id == VIDEO_APP { self.files.video.as_ref() } else { self.apps.get(id).or_else(|| self.game(id)) }
    }

    fn spawn_app(&mut self, id: &str, now: Millis) -> Result<(), String> {
        if is_game(id) {
            return self.spawn_game(id, now);
        }
        let app = self.app(id).cloned().ok_or_else(|| format!("There is no app called {id}."))?;
        let (program, args, dir) = self.command_for(&app)?;
        self.radio_make_way();
        self.visualiser_end();
        let before = self.desk.windows();
        self.exit_reported.remove(id);
        self.desk.spawn(id, &program, &args, dir.as_deref()).map_err(|e| format!("The app could not start: {e}"))?;
        self.takeover.start(id, app.fullscreen, AppKind::of(&app.launch), &before, now);
        self.log(format!("{id}: started {}", program.display()));
        self.launched(id);
        Ok(())
    }

    /// An app was opened (started, or brought back from the background): it
    /// is the last one, and "most used" counts it.
    fn launched(&mut self, id: &str) {
        let next = self.launch_order.values().max().map_or(1, |n| n + 1);
        self.launch_order.insert(id.to_string(), next);
        // A video or a game is not a tile: "most used" does not count it.
        if id != VIDEO_APP && !is_game(id) {
            self.count_launch(id);
        }
    }

    /// Order by use: one more start of `id` in launches.json (kept in the
    /// config folder, never sent anywhere). A failure is logged, never fatal;
    /// a file that does not read is left as it is and nothing is counted
    /// until it reads again (one count must not replace all of them).
    fn count_launch(&mut self, id: &str) {
        let paths = &self.opts.paths;
        let mut counts = match paths.load_launches() {
            Ok(counts) => counts,
            Err(e) => {
                self.log(format!("the launch was not counted: launches.json does not read ({e}); it is left as it is"));
                return;
            }
        };
        counts.add(id);
        if let Err(e) = launcher_core::config::write_json(&paths.launches_file(), &counts) {
            self.log(format!("the launch count could not be saved: {e}"));
        }
    }

    /// The app's windows: those of its tree, and its main window when that
    /// belongs to a process outside the tree (shortcuts, Store apps).
    fn app_windows(&self, app: &str) -> Vec<WindowId> {
        let tree = self.desk.pids(app);
        let mut ids: Vec<WindowId> =
            self.desk.windows().into_iter().filter(|w| tree.contains(&w.pid)).map(|w| w.id).collect();
        if let Some((a, id)) = self.takeover.target()
            && a == app
            && !ids.contains(&id)
            && self.window_alive(id)
        {
            ids.push(id);
        }
        if let Some(id) = self.hidden_window(app)
            && !ids.contains(&id)
        {
            ids.push(id);
        }
        ids
    }

    fn window_alive(&self, id: WindowId) -> bool {
        self.desk.window_rect(id).is_some()
    }

    fn request_close(&mut self, apps: &[String]) {
        for app in apps {
            for id in self.app_windows(app) {
                self.desk.close(id);
            }
        }
    }

    /// True while anything of the app is left: a process in its tree, its
    /// main window, or (while launching a shortcut or Store app that hands over
    /// to another process) the chance of a window still to come.
    fn app_alive(&self, app: &str) -> bool {
        if !self.desk.pids(app).is_empty() {
            return true;
        }
        if let Some((a, id)) = self.takeover.target()
            && a == app
            && self.window_alive(id)
        {
            return true;
        }
        // A game ends when `games_tick` says so: it may restart itself.
        if is_game(app) && !matches!(self.session.state(), State::Returning { .. }) {
            return true;
        }
        let outside = self.apps.get(app).is_some_and(|e| AppKind::of(&e.launch) == AppKind::OutsideTree);
        outside && matches!(self.session.state(), State::Launching { .. })
    }

    // ----- requests -------------------------------------------------------------

    /// Starts an app as if its tile was chosen.
    pub fn launch(&mut self, app_id: &str, now: Millis) -> Result<(), String> {
        if self.app(app_id).is_none() {
            return Err(format!("There is no app called {app_id}."));
        }
        match self.session.state() {
            State::Home => {}
            State::Booting { .. } => return Err("Tenfoot is still starting. Try again in a moment.".into()),
            _ => return Err("Another app is still open or starting.".into()),
        }
        if self.waits_for_a_close(app_id, now) {
            return Ok(());
        }
        self.session.set_launch_limit(if is_game(app_id) { GAME_LAUNCH_LIMIT } else { LAUNCH_TIMEOUT });
        self.feed(Event::LaunchRequested(app_id.into()), now);
        Ok(())
    }

    /// One action from the remote, the keyboard or the gamepad (the input seam).
    /// At home the UI gets every action. In an app only Home is acted on (the
    /// rest went to the app itself).
    pub fn input(&mut self, action: Action, now: Millis) {
        self.update_input(now);
        // The desktop key: step aside at home, or come back from the desktop.
        // Not while the Buttons screen records a key (it may be that key).
        if action == Action::Desktop {
            if self.services.input.testing() {
                return;
            }
            if self.aside() {
                self.come_back(now);
            } else {
                self.go_to_desktop(now);
            }
            return;
        }
        let at_home = *self.session.state() == State::Home;
        if at_home {
            self.send(DaemonMessage::Input { action });
        }
        if action == Action::Home {
            if self.close_popup() {
                return;
            }
            if self.aside() {
                self.come_back(now);
            }
            self.home_pressed(now);
        }
        // The voice button is the daemon's: it owns the microphone (rule 1).
        match action {
            Action::Voice => self.voice_button(true),
            Action::VoiceEnd => self.voice_button(false),
            _ => {}
        }
    }

    /// Home while a website app's pop-up is in front (an advert window that
    /// took the screen; brother's Catflix, 12 December 2026): the pop-up is
    /// closed and the site's own window comes back. The next Home goes home.
    /// Only for websites: a program's second window may be its own dialog.
    fn close_popup(&mut self) -> bool {
        let State::App { apps } = self.session.state() else { return false };
        let Some((app, main)) = self.takeover.target().map(|(a, id)| (a.to_string(), id)) else { return false };
        let Some(front) = self.desk.foreground() else { return false };
        let website = self.apps.get(&app).is_some_and(|e| matches!(e.launch, Launch::Website { .. }));
        if !website || front == main || !apps.contains(&app) || !self.app_windows(&app).contains(&front) {
            return false;
        }
        self.log(format!("{app}: Home closed a pop-up window and brought the site back"));
        self.desk.close(front);
        self.desk.raise(main);
        true
    }

    /// The hidden admin combination: bring the launcher to the front and ask
    /// for the admin code.
    pub fn admin_menu(&mut self) {
        self.log("the admin combination was pressed");
        self.raise_ui();
        self.send(DaemonMessage::AdminMenu);
    }

    pub fn status(&self) -> DaemonStatus {
        let windows = self.desk.windows();
        let foreground = self
            .desk
            .foreground()
            .and_then(|f| windows.iter().find(|w| w.id == f))
            .map(|w| format!("{} \"{}\"", w.process, w.title));
        DaemonStatus {
            state: self.session.public_state(),
            foreground,
            running: self.desk.running().into_iter().filter(|a| a != UI_KEY).collect(),
            background: self.session.background().to_vec(),
            ui_failures: self.session.ui_failures(),
            safe_theme: self.safe_theme,
            autolaunch: self.handler.autolaunch_status(),
            shell_mode: self.handler.shell_mode_status(),
            network: self.network.clone().unwrap_or_default(),
        }
    }

    /// The last network status, as `launcherctl status` and the UI see it.
    pub fn network(&self) -> Option<&launcher_core::protocol::NetworkStatus> {
        self.network.as_ref()
    }

    /// The apps that run now, without the UI, sorted so two looks compare.
    /// Like `app_alive`: an app's own processes, plus the window a takeover
    /// follows (an app that handed over to a process outside its tree, such
    /// as Spotify from the Store) or a hidden app left behind, plus an
    /// outside-tree app while it starts. `running` is `self.desk.running()`:
    /// a look may be slow, so a tick takes one.
    fn running_apps(&self, running: Vec<String>) -> Vec<String> {
        let mut app_ids: BTreeSet<String> = running.into_iter().filter(|a| a != UI_KEY).collect();
        let hidden = self.session.background().iter().map(String::as_str).chain(self.session.closing());
        app_ids.extend(hidden.filter(|a| self.hidden_window(a).is_some()).map(str::to_string));
        if let Some((app, id)) = self.takeover.target()
            && self.window_alive(id)
        {
            app_ids.insert(app.to_string());
        }
        if matches!(self.session.state(), State::Launching { .. }) {
            for app in apps_of(self.session.state()) {
                if self.apps.get(&app).is_some_and(|e| AppKind::of(&e.launch) == AppKind::OutsideTree) {
                    app_ids.insert(app);
                }
            }
        }
        self.one_per_shared_profile(app_ids).into_iter().collect()
    }

    /// Apps that share one browser profile run in one browser, whose
    /// processes count for each of them. Only the one started last is kept,
    /// so only the tile that opened the browser says "Still open" (owner,
    /// 12 December). Starting a second app of the profile while the browser
    /// runs opens it in that browser, so that app then owns it.
    fn one_per_shared_profile(&self, app_ids: BTreeSet<String>) -> BTreeSet<String> {
        let mut owner: BTreeMap<String, (u64, String)> = BTreeMap::new();
        for app in &app_ids {
            if let Some(profile) = self.apps.get(app).and_then(shared_profile) {
                let order = self.launch_order.get(app).copied().unwrap_or(0);
                let entry = owner.entry(profile).or_insert((order, app.clone()));
                if order > entry.0 {
                    *entry = (order, app.clone());
                }
            }
        }
        app_ids
            .into_iter()
            .filter(|app| match self.apps.get(app).and_then(shared_profile) {
                Some(profile) => owner.get(&profile).is_some_and(|(_, last)| last == app),
                None => true,
            })
            .collect()
    }

    /// Says which apps run, and remembers it so the tick says only changes.
    fn send_running(&mut self) {
        let app_ids = self.running_apps(self.desk.running());
        self.say_running(app_ids);
    }

    fn say_running(&mut self, app_ids: Vec<String>) {
        let background = self.session.background().to_vec();
        self.running_said = Some((app_ids.clone(), background.clone()));
        self.send(DaemonMessage::Running { app_ids, background });
    }

    /// Says the running apps again when they changed since the UI last heard
    /// (an app started, ended, was hidden or was closed), so "Still open"
    /// stays true.
    fn say_running_changes(&mut self, running: Vec<String>) {
        let Some((app_ids, background)) = &self.running_said else { return };
        let now_running = self.running_apps(running);
        if *app_ids != now_running || background != self.session.background() {
            self.say_running(now_running);
        }
    }

    /// One message from the pipe servers, the input thread or a job.
    pub fn handle(&mut self, incoming: Incoming, now: Millis) {
        self.files.now = now;
        match incoming {
            Incoming::UiConnected => {
                let state = self.session.public_state();
                self.send(DaemonMessage::State { state });
            }
            Incoming::UiDisconnected => {
                self.phone = None;
                self.visualiser_end();
                self.log("the launcher screen disconnected");
            }
            Incoming::Ui(message) => self.handle_ui(message, now),
            Incoming::Ctl { request, reply, deadline } => {
                if std::time::Instant::now() >= deadline {
                    // launcherctl already said it failed: doing it now would surprise.
                    self.log(format!("launcherctl: {request:?} waited too long and was dropped"));
                    return;
                }
                let response = self.handle_ctl(request, now);
                let _ = reply.send(response);
            }
            Incoming::Input(action) => self.input(action, now),
            Incoming::AdminMenu => self.admin_menu(),
            Incoming::AltTab => self.alt_tab(now),
            Incoming::RawPress(press) => {
                if self.services.input.testing() {
                    self.send(DaemonMessage::SetupEvent {
                        event: launcher_core::protocol::SetupEvent::RawPress { press },
                    });
                }
            }
            Incoming::JobDone(done) => self.job_done(done),
            Incoming::Phone => self.phone_events(now),
            Incoming::Voice(event) => self.voice_event(event),
            Incoming::Update(event) => self.update_event(event, now),
        }
    }

    fn backup(&mut self, folder: String, restore: bool) {
        if self.backup_busy {
            self.notice("Wait for the current backup to finish.");
            return;
        }
        self.backup_busy = true;
        let paths = self.opts.paths.clone();
        if !self.job("backup", move |_| {
            let path = std::path::Path::new(&folder);
            let result = if restore {
                launcher_core::backup::prepare(&paths, path)
            } else {
                launcher_core::backup::save(&paths, path)
            };
            JobDone { backup: Some((restore, result)), ..JobDone::default() }
        }) {
            self.backup_busy = false;
        }
    }

    fn backup_done(&mut self, restore: bool, result: std::io::Result<usize>) {
        self.backup_busy = false;
        let result =
            if restore { result.and_then(|n| launcher_core::backup::install(&self.opts.paths, n)) } else { result };
        let ok = result.is_ok();
        let message = match result {
            Ok(_) if restore => "Setup restored.".into(),
            Ok(n) => format!("Saved {n} files in Tenfoot.zip."),
            Err(error) => {
                self.log(format!("Backup: {error}"));
                if restore && error.kind() == std::io::ErrorKind::NotFound {
                    "Tenfoot.zip is missing. Plug in the drive or choose another folder.".into()
                } else if restore && error.kind() == std::io::ErrorKind::Unsupported {
                    "This backup needs a newer Tenfoot. Update Tenfoot and try again.".into()
                } else if restore {
                    "Could not read Tenfoot.zip. Try another backup.".into()
                } else {
                    "Could not save Tenfoot.zip. Choose a folder with space to spare.".into()
                }
            }
        };
        self.send(DaemonMessage::BackupResult { ok, message });
        if ok && restore {
            self.reload();
            self.schedule_ui(self.files.now, 0, false);
        }
    }

    /// What the phone page pressed or typed since the last look.
    fn phone_events(&mut self, now: Millis) {
        self.phone_open_next(now);
        self.show_phone_front();
        for _ in 0..16 {
            let at_home = *self.session.state() == State::Home && !self.aside();
            match self.phone.as_ref().and_then(phone::Remote::poll) {
                Some(phone::Event::Button(action)) => self.phone_button(action, now),
                Some(phone::Event::Hand(input)) => self.services.hand.send(input),
                Some(phone::Event::Text(text)) if at_home => self.send(DaemonMessage::PhoneText { text }),
                Some(phone::Event::Key(key)) if at_home => self.send(DaemonMessage::PhoneKey { key }),
                Some(phone::Event::Text(_) | phone::Event::Key(_)) => {}
                Some(phone::Event::App(change)) => {
                    let said = self.phone_apps(change, now);
                    if let Some(phone) = &self.phone {
                        phone.say(said);
                    }
                }
                Some(phone::Event::Media(request)) => self.services.media.send(MediaCommand::Control(request)),
                Some(phone::Event::Locked) => {
                    self.phone_remote(false);
                    self.notice("Five wrong codes. Turn the phone remote on again for a new code.");
                }
                Some(phone::Event::End) => self.phone_remote(false),
                Some(phone::Event::Ask { id, name, number }) => {
                    self.phone_ask(launcher_core::protocol::PhoneAsk { id, name, number })
                }
                Some(phone::Event::Asked(id)) => self.phone_asked(id),
                Some(phone::Event::Forget(id)) => self.phone_forget(&id),
                None => break,
            }
        }
    }

    /// A button on the phone. On Tenfoot's own screens it is the remote's; in
    /// an app the window in front gets the key a TV remote would send.
    pub fn phone_button(&mut self, action: Action, now: Millis) {
        let volume = match action {
            Action::VolumeUp => Some(vk::VOLUME_UP),
            Action::VolumeDown => Some(vk::VOLUME_DOWN),
            Action::Mute => Some(vk::VOLUME_MUTE),
            _ => None,
        };
        let front = match self.session.state() {
            State::App { apps } => apps.last(),
            _ => None,
        };
        let key = volume.or_else(|| {
            if front.is_none() && !self.aside() {
                return None;
            }
            let website =
                front.and_then(|id| self.apps.get(id)).is_some_and(|a| matches!(a.launch, Launch::Website { .. }));
            match action {
                Action::Up => Some(vk::UP),
                Action::Down => Some(vk::DOWN),
                Action::Left => Some(vk::LEFT),
                Action::Right => Some(vk::RIGHT),
                Action::Ok => Some(vk::ENTER),
                Action::Back if website => Some(vk::BROWSER_BACK),
                Action::Back => Some(vk::ESCAPE),
                _ => None,
            }
        });
        match key {
            Some(key) => self.services.hand.send(HandInput::Key(key)),
            None => self.input(action, now),
        }
    }

    /// Shows the phone page what plays now, with the app's own name.
    fn phone_song(&self) {
        let Some(phone) = &self.phone else { return };
        let app = self.now_playing.as_ref().and_then(|s| {
            let tile = s.app.as_ref().and_then(|id| self.apps.get(id)).map(|a| a.name.clone());
            tile.or_else(|| s.source.as_deref().map(launcher_core::players::source_name))
        });
        phone.show_song(self.now_playing.clone(), app);
    }

    fn handle_ui(&mut self, message: UiMessage, now: Millis) {
        match message {
            UiMessage::Ready { protocol, shell } => {
                if protocol != PROTOCOL_VERSION {
                    self.log(format!(
                        "the launcher screen speaks protocol {protocol}, this daemon {PROTOCOL_VERSION}; reinstall the launcher"
                    ));
                    return;
                }
                self.log(format!("the launcher screen is ready ({shell})"));
                self.last_heartbeat = Some(now);
                self.feed(Event::UiReady, now);
                self.send_running();
                self.send_skin();
                let display = self.display_message();
                self.send(display);
                let settings = self.ui_settings_message();
                self.send(settings);
                // Always, `None` too: a UI that starts again after the music
                // stopped must not keep the old song (review 12 December, #7).
                self.send(DaemonMessage::NowPlaying { session: self.now_playing.clone() });
                self.radio_ui_ready();
                self.phones_ready();
                self.send(DaemonMessage::SleepScreenOnly { on: self.config.screen_only });
                self.timer_status(now);
                self.send(DaemonMessage::HomeAfterWake { on: self.config.home_after_wake });
                self.send(DaemonMessage::ScreenInset {
                    pixels: launcher_core::config::screen_inset(self.config.screen_inset),
                });
                self.files_ui_ready();
                let shells = self.shell_settings_message();
                self.send(shells);
                self.send_input_map();
                self.send_voice_status(false);
                self.update_ui_ready();
                self.send_update_status();
                if let Some(status) = self.network.clone() {
                    self.send(DaemonMessage::Network { status });
                }
            }
            UiMessage::Heartbeat { .. } => self.last_heartbeat = Some(now),
            UiMessage::Launch { app_id } => {
                if let Err(message) = self.launch(&app_id, now) {
                    self.send(DaemonMessage::LaunchFailed { app_id, message });
                }
            }
            UiMessage::Home => self.home_pressed(now),
            UiMessage::Running => self.send_running(),
            UiMessage::SaveApp { app } => match save_app_files(&self.opts.paths, &app) {
                Ok(()) => self.config_changed(ConfigFile::Apps),
                Err(e) => self.notice(format!("There was a problem saving the app {}: {e}", app.name)),
            },
            UiMessage::DeleteApp { app_id } => match remove_app_files(&self.opts.paths, &app_id) {
                Ok(()) => self.config_changed(ConfigFile::Apps),
                Err(e) => self.notice(format!("The app was not removed: {e}")),
            },
            UiMessage::SaveRows { rows } => match save_rows(&self.opts.paths, &rows) {
                Ok(()) => self.config_changed(ConfigFile::Rows),
                Err(e) => self.notice(format!("The rows were not saved: {e}")),
            },
            UiMessage::RenameApp { app_id, name } => match rename_app(&self.opts.paths, &app_id, &name) {
                Ok(()) => self.config_changed(ConfigFile::Apps),
                Err(e) => self.notice(format!("The tile was not renamed: {e}.")),
            },
            UiMessage::SetAppBrowser { app_id, browser } => {
                match crate::registry::set_app_browser(&self.opts.paths, &app_id, browser) {
                    Ok(()) => self.config_changed(ConfigFile::Apps),
                    Err(e) => self.notice(format!("The browser was not changed: {e}.")),
                }
            }
            UiMessage::SetAppBlockAds { app_id, block } => {
                match crate::registry::set_app_block_ads(&self.opts.paths, &app_id, block) {
                    Ok(()) => self.config_changed(ConfigFile::Apps),
                    Err(e) => self.notice(format!("Ad blocking was not changed: {e}.")),
                }
            }
            UiMessage::SetAppKeepOpen { app_id, on } => {
                match crate::registry::set_app_keep_open(&self.opts.paths, &app_id, on) {
                    Ok(()) => self.config_changed(ConfigFile::Apps),
                    Err(e) => self.notice(format!("The tile was not changed: {e}.")),
                }
            }
            UiMessage::RenameRow { row_id, title } => match rename_row(&self.opts.paths, &row_id, &title) {
                Ok(()) => self.config_changed(ConfigFile::Rows),
                Err(e) => self.notice(format!("The row was not renamed: {e}.")),
            },
            UiMessage::AddRow { title, app_id } => {
                self.edit_rows("The row was not added", |rows| {
                    let id = rows.add_row(&title)?;
                    match app_id {
                        Some(app) => rows.move_app(&app, &id, None),
                        None => Ok(()),
                    }
                });
            }
            UiMessage::RemoveRow { row_id } => {
                self.edit_rows("The row was not removed", |rows| rows.remove_row(&row_id));
            }
            UiMessage::MoveRow { row_id, by, past_hidden } => {
                self.edit_rows_shown("The row was not moved", |rows, shown| match past_hidden {
                    true => rows.move_row_past_hidden(&row_id, by, shown),
                    false => rows.move_row(&row_id, by),
                });
            }
            UiMessage::MoveApp { app_id, row_id, index, by } => {
                self.edit_rows_shown("The tile was not moved", |rows, shown| match by {
                    Some(by) => rows.move_app_by(&app_id, by, shown),
                    None => rows.move_app(&app_id, &row_id, index),
                });
            }
            UiMessage::SetRowOrder { row_id, order } => {
                self.edit_rows("The row's order was not changed", |rows| rows.set_order(&row_id, order));
            }
            UiMessage::RecentRow { on } => {
                self.edit_rows("The Recently used row was not changed", |rows| {
                    rows.recently_used = on;
                    Ok(())
                });
            }
            UiMessage::Autolaunch(request) => {
                let reply = self.handler.autolaunch(request, now);
                self.forward(reply);
            }
            UiMessage::ShellMode(request) => {
                let reply = self.handler.shell_mode(request, now);
                self.forward(reply);
            }
            UiMessage::Eject { drive } => self.log(format!("eject {drive}: USB drives are not built yet")),
            UiMessage::Update(request) => self.update_request_ui(request, now),
            UiMessage::Power(action) if std::env::var_os("TV_LAUNCHER_LAPTOP_TEST").is_some() => {
                self.log(format!("Laptop test: would request {action:?}"));
            }
            UiMessage::Power(launcher_core::protocol::PowerAction::Close) | UiMessage::ExitToDesktop => {
                // Settings > General > Close Tenfoot: the window closes, the taskbar
                // comes back and the daemon ends, with the apps kept open behind it.
                self.log("closing Tenfoot for this session (the Start menu opens it again)");
                self.desk.set_taskbar_hidden(false);
                self.desk.kill_tree(UI_KEY);
                self.ui = None;
                self.ui_pending = None;
                self.exit_requested = true;
            }
            UiMessage::Power(action) => {
                if let Err(error) = self.desk.power(action) {
                    self.log(error);
                    self.notice(if cfg!(windows) {
                        "Windows could not do that. Save your work and try again."
                    } else if cfg!(target_os = "android") {
                        "Tenfoot can't do that on this TV."
                    } else {
                        "This PC could not do that. Save your work and try again."
                    });
                }
            }
            UiMessage::SleepTimer { minutes } => {
                self.sleep_timer.set(now, minutes);
                self.timer_status(now);
            }
            UiMessage::HomeAfterWake { on } => {
                let old = self.config.home_after_wake;
                self.config.home_after_wake = on;
                if !self.save_config_and_tell() {
                    self.config.home_after_wake = old;
                }
                self.send(DaemonMessage::HomeAfterWake { on: self.config.home_after_wake });
            }
            UiMessage::FilmPosition { path } => {
                let seconds = films::position(&self.opts.paths, &path).unwrap_or_else(|e| {
                    self.log(format!("Film history unavailable: {e}"));
                    0
                });
                self.send(DaemonMessage::FilmPosition { path, seconds });
            }
            UiMessage::Backup { to } => self.backup(to, false),
            UiMessage::Restore { from } => self.backup(from, true),
            UiMessage::ScreenInset { pixels } => {
                let old = self.config.screen_inset;
                self.config.screen_inset = launcher_core::config::screen_inset(pixels);
                if !self.save_config_and_tell() {
                    self.config.screen_inset = old;
                }
                self.send(DaemonMessage::ScreenInset { pixels: self.config.screen_inset });
            }
            UiMessage::PhoneRemote { on } => self.phone_remote(on),
            UiMessage::PhoneAnswer { id, allow } => self.phone_answer(id, allow),
            UiMessage::PhoneForget { id } => self.phone_forget(&id),
            UiMessage::PhoneByItself { on } => self.phones_by_themselves(on),
            UiMessage::PhoneField { field } => {
                if let Some(phone) = &self.phone {
                    phone.show_field(field);
                }
            }
            UiMessage::SleepScreenOnly { on } => {
                let old = self.config.screen_only;
                self.config.screen_only = on;
                if !self.save_config_and_tell() {
                    self.config.screen_only = old;
                }
                self.send(DaemonMessage::SleepScreenOnly { on: self.config.screen_only });
            }
            UiMessage::ResumeFilm { path, seconds } => self.check_media(path, seconds),
            UiMessage::GoToDesktop => self.go_to_desktop(now),
            UiMessage::ScreenMode { mode } => self.set_screen_mode(mode),
            UiMessage::Theme(request) => self.theme(request),
            UiMessage::Icons { request } => self.icons(request),
            UiMessage::Setup { id, request } => self.setup(id, request, now),
            UiMessage::Display { text_scale, reduce_motion, lite } => self.display(text_scale, reduce_motion, lite),
            UiMessage::Weather(request) => self.weather(request),
            UiMessage::CloseApp { app_id } => self.close_app(&app_id, now),
            // The now-playing card's buttons; the worker ignores them while
            // "Show what's playing" is off.
            UiMessage::Media(request) => self.services.media.send(MediaCommand::Control(request)),
            UiMessage::AudioLevels { on } => {
                if on {
                    self.notice("The music picture is not built yet.");
                }
            }
            UiMessage::Radio(request) => self.radio_request(request),
            UiMessage::Visualiser(request) => self.visualiser_request(request),
            UiMessage::Files(request) => self.files_request(request),
            UiMessage::Games(request) => self.games_request(request, now),
            UiMessage::Catalog(request) => self.catalog(request),
            UiMessage::InstalledApps => {
                let scan = self.services.apps.clone();
                self.job("installed-apps", move |_| JobDone {
                    messages: vec![crate::library::installed(scan.as_ref())],
                    ..JobDone::default()
                });
            }
            UiMessage::AddApp { app, row_id } => {
                let (reply, changed) = crate::library::add_app(&self.opts.paths, &app, row_id.as_deref());
                if changed {
                    self.config_changed(ConfigFile::Apps);
                }
                let id = if let DaemonMessage::AppAdded { app_id, .. } = &reply { app_id.clone() } else { None };
                self.send(reply);
                self.icon_of_added(id);
            }
            UiMessage::CallForHelp { .. } => {
                self.send(DaemonMessage::HelpFailed { message: "Call for help is not built yet.".into() })
            }
            UiMessage::Wifi(request) => {
                let control = self.services.wifi.clone();
                self.job("wifi", move |_| JobDone {
                    messages: crate::network::handle(control.as_ref(), &request),
                    ..JobDone::default()
                });
            }
            UiMessage::UiSettings { on_screen_keyboard, home_widgets, code_asks, show_now_playing, ui_sounds } => {
                self.ui_settings(on_screen_keyboard, home_widgets, code_asks, show_now_playing, ui_sounds)
            }
            UiMessage::ShellSettings { shell, options } => self.shell_settings(&shell, &options),
            UiMessage::Buttons(request) => {
                let (reply, changed) = crate::input::map::buttons_request(&self.opts.paths, &request);
                if changed {
                    self.services.input.request_reload();
                }
                self.send(reply);
                if changed {
                    self.send_input_map();
                }
            }
            UiMessage::Voice(request) => self.voice_request(request),
            UiMessage::SystemKeyboard { show } => {
                let keyboard = self.services.keyboard.clone();
                self.job("keyboard", move |_| {
                    let result = if show { keyboard.show() } else { keyboard.hide() };
                    let messages = match result {
                        Ok(()) => Vec::new(),
                        Err(message) => vec![DaemonMessage::Notice { message }],
                    };
                    JobDone { messages, ..JobDone::default() }
                });
            }
        }
    }

    /// The app library (`library.rs`): a search runs as a job (it may list the
    /// Store apps once); adding writes the files here, on the loop.
    fn catalog(&mut self, request: launcher_core::protocol::CatalogRequest) {
        use launcher_core::protocol::{CatalogReply, CatalogRequest};
        match request {
            CatalogRequest::Categories => {
                let categories = self.catalog.categories.clone();
                self.send(DaemonMessage::Catalog { reply: CatalogReply::Categories { categories } });
            }
            CatalogRequest::Search { query, category } => {
                let (catalog, scan) = (self.catalog.clone(), self.services.apps.clone());
                self.job("catalog", move |_| JobDone {
                    messages: vec![crate::library::search(&catalog, scan.as_ref(), &query, category.as_deref())],
                    ..JobDone::default()
                });
            }
            CatalogRequest::Add { entry_id, row_id } => {
                let scan = self.services.apps.clone();
                let (reply, changed) =
                    crate::library::add_entry(&self.catalog, scan.as_ref(), &self.opts.paths, &entry_id, &row_id);
                if changed {
                    self.config_changed(ConfigFile::Apps);
                }
                self.send(reply);
            }
            CatalogRequest::Packages { query } => {
                let (scripts, dir) = (self.services.scripts.clone(), self.services.scripts_dir.clone());
                self.job("packages", move |_| JobDone {
                    messages: vec![crate::packages::search(scripts.as_ref(), dir.as_deref(), &query)],
                    ..JobDone::default()
                });
            }
            CatalogRequest::Install { entry_id, row_id, name } => self.install_package(entry_id, row_id, name),
        }
    }

    /// Installs a Windows app store package (`packages.rs`) or an entry in
    /// Tenfoot's list (`library::install_entry`) as a job, then adds its tile.
    /// One at a time: winget runs one install well, and the TV says one
    /// thing at a time.
    fn install_package(&mut self, entry_id: String, row_id: Option<String>, name: Option<String>) {
        use launcher_core::protocol::CatalogReply;
        if self.package_install.is_some() {
            let message = "Another app is still being added. Try again when it is done.".to_string();
            let reply = CatalogReply::Failed { entry_id: Some(entry_id), message };
            return self.send(DaemonMessage::Catalog { reply });
        }
        self.log(format!("library: installing {entry_id}"));
        self.package_install = Some(entry_id.clone());
        let (scripts, dir) = (self.services.scripts.clone(), self.services.scripts_dir.clone());
        let (scan, paths, catalog) = (self.services.apps.clone(), self.opts.paths.clone(), self.catalog.clone());
        let started = self.job("package", move |outbox| {
            let job = crate::packages::InstallJob {
                scripts: scripts.as_ref(),
                dir: dir.as_deref(),
                scan: scan.as_ref(),
                paths: &paths,
            };
            let mut progress = |m: DaemonMessage| {
                let _ = outbox.send(m);
            };
            let (reply, changed) = if crate::packages::is_package_entry(&entry_id) {
                crate::packages::install(&job, &entry_id, name.as_deref(), row_id.as_deref(), &mut progress)
            } else {
                crate::library::install_entry(&job, &catalog, &entry_id, row_id.as_deref(), &mut progress)
            };
            JobDone {
                messages: vec![reply],
                changed: changed.then_some(ConfigFile::Apps),
                package_done: true,
                ..JobDone::default()
            }
        });
        if !started {
            self.package_install = None;
        }
    }

    /// `closeApp`: the app in front, or one kept in the background, closes
    /// for good.
    fn close_app(&mut self, app_id: &str, now: Millis) {
        let in_front = match self.session.state() {
            State::Launching { app, .. } => app == app_id,
            State::App { apps } => apps.iter().any(|a| a == app_id),
            _ => false,
        };
        if in_front {
            self.feed(Event::ClosePressed, now);
        } else if self.session.background().iter().any(|a| a == app_id) {
            self.log(format!("{app_id}: closing it in the background"));
            self.feed(Event::CloseBackground(app_id.into()), now);
        } else if !self.session.closing().any(|a| a == app_id) {
            self.notice(launcher_core::sentences::close_not_open());
        }
    }

    /// A plain sentence on the TV (and in the log).
    fn notice(&mut self, message: impl Into<String>) {
        let message = message.into();
        self.log(&message);
        self.send(DaemonMessage::Notice { message });
    }

    /// Sends a session handler's messages, and its error as a notice; keeps
    /// config.json's autolaunch and shellMode in line with the real state.
    fn forward(&mut self, reply: SessionReply) {
        reply.messages.into_iter().for_each(|m| self.send(m));
        if let Some(e) = reply.error {
            self.notice(e);
        }
        self.sync_session_config();
    }

    fn sync_session_config(&mut self) {
        if self.handler.sync_config(&mut self.config)
            && let Err(e) = self.opts.paths.save_config(&self.config)
        {
            self.log(format!("config.json not saved: {e}"));
        }
    }

    /// `inputMap`: the keys `input.json` remaps, so the UI leaves them alone.
    fn send_input_map(&mut self) {
        let remapped_keys = crate::input::map::remapped_keys(&self.opts.paths);
        self.send(DaemonMessage::InputMap { remapped_keys });
    }

    /// Rows your way: one change to rows.json, written by the daemon; a refused
    /// change leaves the file as it was and says why.
    fn edit_rows(&mut self, failed: &str, change: impl FnOnce(&mut RowsFile) -> Result<(), String>) {
        self.edit_rows_shown(failed, |rows, _| change(rows));
    }

    fn edit_rows_shown(
        &mut self,
        failed: &str,
        change: impl FnOnce(&mut RowsFile, &dyn Fn(&str) -> bool) -> Result<(), String>,
    ) {
        match edit_rows_shown(&self.opts.paths, change) {
            Ok(()) => self.config_changed(ConfigFile::Rows),
            Err(e) => self.notice(format!("{failed}: {e}.")),
        }
    }

    fn config_changed(&mut self, what: ConfigFile) {
        self.reload();
        self.send(DaemonMessage::ConfigChanged { what });
    }

    fn handle_ctl(&mut self, request: CtlRequest, now: Millis) -> CtlResponse {
        let ok = |message: Option<String>| CtlResponse { ok: true, message, status: None, update: None };
        let fail = |message: String| CtlResponse { ok: false, message: Some(message), status: None, update: None };
        match request {
            CtlRequest::Status => CtlResponse { ok: true, message: None, status: Some(self.status()), update: None },
            CtlRequest::Inject { action } => {
                self.input(action, now);
                ok(None)
            }
            CtlRequest::Launch { app_id } => match self.launch(&app_id, now) {
                Ok(()) => ok(Some(format!("starting {app_id}"))),
                Err(e) => fail(e),
            },
            CtlRequest::Reload { what } => {
                self.config_changed(what);
                match what {
                    ConfigFile::Skin => {
                        self.send_skin();
                    }
                    ConfigFile::Config => {
                        let display = self.display_message();
                        self.send(display);
                    }
                    ConfigFile::Apps | ConfigFile::Rows => {}
                }
                ok(None)
            }
            CtlRequest::Autolaunch(request) => {
                let reply = self.handler.autolaunch(request, now);
                self.ctl_session(reply)
            }
            CtlRequest::ShellMode(request) => {
                let reply = self.handler.shell_mode(request, now);
                self.ctl_session(reply)
            }
            CtlRequest::Cec(CecRequest::Status | CecRequest::On | CecRequest::Standby) => {
                fail("HDMI-CEC is not built yet.".into())
            }
            CtlRequest::Update(request) => self.update_request_ctl(request, now),
        }
    }

    fn ctl_session(&mut self, reply: SessionReply) -> CtlResponse {
        let text = reply.messages.iter().map(|m| serde_json::to_string(m).unwrap_or_default()).collect::<Vec<_>>();
        reply.messages.into_iter().for_each(|m| self.send(m));
        self.sync_session_config();
        match reply.error {
            None => CtlResponse { ok: true, message: Some(text.join("\n")), status: None, update: None },
            Some(e) => CtlResponse { ok: false, message: Some(e), status: None, update: None },
        }
    }

    // ----- background jobs -------------------------------------------------------

    /// Runs slow work (downloads, installers) off the loop. `work` may send
    /// progress to the UI through the outbox it is given; what it returns
    /// comes back as `Incoming::JobDone`. Without a job channel it runs now.
    /// False when it could not start (the viewer was told).
    fn job(&mut self, name: &str, work: impl FnOnce(&UiOutbox) -> JobDone + Send + 'static) -> bool {
        match self.services.jobs.clone() {
            Some(tx) => {
                let outbox = self.outbox.clone();
                let spawned = std::thread::Builder::new().name(format!("job-{name}")).spawn(move || {
                    let done = work(&outbox);
                    let _ = tx.send(Incoming::JobDone(done));
                });
                if let Err(e) = spawned {
                    self.notice(format!("Tenfoot could not start this ({e})."));
                    return false;
                }
                true
            }
            None => {
                let done = work(&self.outbox);
                self.job_done(done);
                true
            }
        }
    }

    fn job_done(&mut self, done: JobDone) {
        if let Some((restore, result)) = done.backup {
            self.backup_done(restore, result);
        }
        if done.package_done {
            self.package_install = None;
        }
        if done.rescan_browsers {
            (self.opts.browsers, self.opts.too_old) = find_browsers();
        }
        for mut m in done.messages {
            // The network status is kept, and sent only when it changed.
            if let DaemonMessage::Network { status } = &m {
                if self.network.as_ref() == Some(status) {
                    continue;
                }
                self.log(format!("network: {}", describe_network(status)));
                self.network = Some(status.clone());
            }
            if let DaemonMessage::NowPlaying { session } = &mut m {
                self.radio_name_session(session);
                self.now_playing.clone_from(session);
                self.phone_song();
            }
            self.send(m);
        }
        if let Some(what) = done.changed {
            self.config_changed(what);
        }
        if let Some(prepared) = done.wallpaper {
            self.wallpaper_ready(prepared);
        }
        if let Some(event) = done.files {
            self.files_event(*event);
        }
        if let Some(event) = done.games {
            self.games_event(*event, self.files.now);
        }
        if let Some(event) = done.radio {
            self.radio_event(event);
        }
    }

    /// Moves a running setup self-test along (each tick).
    fn self_test_step(&mut self, now: Millis) {
        let Some(test) = self.self_test.clone() else { return };
        let finish = |d: &mut Daemon<D>, ok: bool, message: String| {
            d.self_test = None;
            let result = launcher_core::protocol::SelfTestResult { app_id: test.app.clone(), ok, message };
            d.send(DaemonMessage::setup_ok(test.id, &result));
        };
        if let Some((app, message)) = self.last_failure.take()
            && app == test.app
        {
            return finish(self, false, message);
        }
        match self.session.state().clone() {
            State::App { apps } if !test.returning && apps.contains(&test.app) => {
                if let Some(t) = &mut self.self_test {
                    t.returning = true;
                }
                self.feed(Event::HomePressed, now);
            }
            State::Home if test.returning => finish(self, true, "Opened and came back.".into()),
            State::Home => finish(self, false, "The app closed before it opened.".into()),
            _ if now.saturating_sub(test.since) >= SELF_TEST_LIMIT => {
                self.feed(Event::HomePressed, now);
                finish(self, false, "The app did not open and come back in time.".into());
            }
            _ => {}
        }
    }

    /// A timer or wake event goes all the way Home, even over a browser popup.
    /// Normal Home on the remote still dismisses the popup first.
    fn return_to_home(&mut self, now: Millis) {
        if self.aside() {
            self.come_back(now);
        }
        self.home_pressed(now);
        self.send(DaemonMessage::Input { action: Action::Home });
    }

    // ----- the 500 ms step ------------------------------------------------------

    /// One pass of the loop: snapshot, exits, timeouts, watchdog, fullscreen.
    pub fn tick(&mut self, now: Millis) {
        if self.desk.woke() && self.config.home_after_wake {
            self.return_to_home(now);
        }
        self.phones_tick(now);
        self.phone_events(now);
        self.timer_tick(now);
        self.start_ui_if_due(now);
        self.voice_check_front();
        let reply = self.handler.tick(now);
        if !reply.messages.is_empty() || reply.error.is_some() {
            self.forward(reply);
        }
        self.self_test_step(now);
        self.update_tick(now);
        self.radio_tick();
        let windows = self.desk.windows();
        let foreground = self.desk.foreground();

        // The UI: our process if it still runs, plus any other copy of it.
        let ui_tree = self.desk.pids(UI_KEY);
        if let Some(run) = self.ui
            && !ui_tree.contains(&run.pid)
        {
            self.log("the launcher screen has ended");
            self.ui = None;
            self.ui_window = None;
        }
        let ui_name = self.ui_process_name();
        let mut ui_processes: Vec<UiProcess> =
            self.ui.iter().map(|r| UiProcess { pid: r.pid, started_at: r.started_at }).collect();
        let mut seen_foreign = BTreeSet::new();
        for w in &windows {
            if w.process == ui_name && !ui_tree.contains(&w.pid) && seen_foreign.insert(w.pid) {
                let first = *self.foreign_ui.entry(w.pid).or_insert(now);
                // Always newer than ours, so the watchdog ends the copy.
                ui_processes.push(UiProcess { pid: w.pid, started_at: first.max(Millis::MAX / 2) });
            }
        }
        self.foreign_ui.retain(|pid, _| seen_foreign.contains(pid));
        if let Some(run) = self.ui
            && let Some(w) = windows.iter().find(|w| w.pid == run.pid)
        {
            self.ui_window = Some(w.id);
        }
        let ui_pids: BTreeSet<u32> = ui_processes.iter().map(|u| u.pid).collect();

        // Apps: exits and the end of the tree.
        let current = apps_of(self.session.state());
        if matches!(self.session.state(), State::Launching { .. } | State::App { .. }) {
            let launching = matches!(self.session.state(), State::Launching { .. });
            for app in &current {
                // A launcher stub that ends once it has started the real
                // program is not an exit: not while a window of the app is
                // left, and not while it starts and its tree still runs (the
                // window may come in the same tick, or later; the launch
                // timeout covers one that never comes). A shortcut or Store
                // app may hand over to a process outside the tree (Spotify
                // from the Store does), so while it launches an empty tree is
                // no exit either.
                let window_left = !self.app_windows(app).is_empty();
                let outside = self.apps.get(app).is_some_and(|e| AppKind::of(&e.launch) == AppKind::OutsideTree);
                let starting = launching && (outside || !self.desk.pids(app).is_empty());
                if let Some(code) = self.desk.exit_code(app)
                    && !window_left
                    && !starting
                    && self.exit_reported.insert(app.clone())
                {
                    self.log(format!("{app}: ended by itself (exit code {code})"));
                    self.send(DaemonMessage::AppExited { app_id: app.clone(), code: Some(code) });
                    self.feed(Event::AppExited(app.clone()), now);
                }
            }
        }
        let current = apps_of(self.session.state());
        if !current.is_empty() && !current.iter().any(|a| self.app_alive(a)) {
            self.feed(Event::AppsGone, now);
        } else if let State::Returning { since, .. } = self.session.state()
            && now.saturating_sub(*since) >= FORCE_HOME_AFTER
        {
            self.log("apps did not end in time; going home anyway (a window may be left behind)");
            self.feed(Event::AppsGone, now);
        }

        self.feed(Event::Tick, now);
        // One look at the process trees for the tick: it may cost a snapshot.
        let running = self.desk.running();
        self.background_tick(&running, now);
        self.games_tick(now);
        self.say_running_changes(running);

        // Stepped aside for the desktop, or back (`desktop.rs`).
        self.check_aside(&windows, foreground, now);

        // The watchdog. Other windows are pushed back in TV-only mode and in a TV
        // box; on a Shared PC, Alt+Tab to another program is the person's choice.
        // While Tenfoot is aside, nothing is pushed back and no heartbeat is due.
        let keep_in_front = self.config.shell_mode || self.config.screen_mode() == ScreenMode::TvBox;
        self.watchdog.set_keep_in_front(keep_in_front);
        self.takeover.set_keep_in_front(keep_in_front && self.aside.is_none());
        let state = self.session.state().clone();
        let mut app_pids = BTreeSet::new();
        for app in apps_of(&state) {
            app_pids.extend(self.desk.pids(&app));
        }
        if let Some((_, id)) = self.takeover.target()
            && let Some(w) = windows.iter().find(|w| w.id == id)
        {
            app_pids.insert(w.pid);
        }
        let snapshot = Snapshot {
            now,
            ui_processes,
            windows: windows.clone(),
            foreground,
            app_pids,
            last_heartbeat: self.last_heartbeat,
        };
        let phase = if self.aside.is_some() { Phase::Busy } else { phase_of(&state) };
        let actions = self.watchdog.check(&snapshot, phase);
        for action in actions {
            self.watchdog_action(action, &windows, now);
        }

        // Feature C.
        let state = self.session.state().clone();
        let tree = self.takeover.app().map(|a| self.desk.pids(a)).unwrap_or_default();
        let windows = self.desk.windows();
        let foreground = self.desk.foreground();
        let scene = Scene { now, windows: &windows, foreground, tree: &tree, ui_pids: &ui_pids };
        for event in self.takeover.tick(&mut self.desk, &scene, &state) {
            match event {
                fullscreen::Event::Found { app, .. } => self.feed(Event::AppWindowAppeared(app), now),
                fullscreen::Event::Log(line) => self.log(line),
            }
        }
    }

    fn watchdog_action(&mut self, action: WdAction, windows: &[watchdog::Window], now: Millis) {
        match action {
            WdAction::UiFailed(why) => {
                let heard = match self.last_heartbeat {
                    Some(t) => format!("last heartbeat {:.1} s ago", now.saturating_sub(t) as f64 / 1000.0),
                    None => "no heartbeat yet".to_owned(),
                };
                self.log(format!("restarting the launcher screen: {why} ({heard})"));
                self.feed(Event::UiFailed, now);
            }
            WdAction::EndUi(pid) => {
                self.log(format!("a second copy of the launcher screen (process {pid}) is being closed"));
                for w in windows.iter().filter(|w| w.pid == pid) {
                    self.desk.close(w.id);
                }
            }
            WdAction::RaiseUi => self.raise_ui(),
            WdAction::Minimize(id) => self.desk.minimize(id),
            // A hidden app that shows itself over the app in front (twice):
            // put away again, its music goes on.
            WdAction::Close(id) if matches!(self.session.state(), State::App { .. }) && self.is_hidden_window(id) => {
                self.desk.minimize(id)
            }
            WdAction::Close(id) => self.desk.close(id),
            WdAction::Log(line) => self.log(line),
        }
    }

    /// Leaves TV mode: ends the apps and the UI and shows the taskbar.
    pub fn shutdown(&mut self) {
        self.radio_end();
        self.visualiser_end();
        // A hidden app whose window is outside its tree closes too: nobody
        // would find it.
        let hidden = self.session.background().to_vec();
        self.request_close(&hidden);
        for app in self.desk.running() {
            self.desk.kill_tree(&app);
        }
        self.takeover.home(&mut self.desk);
    }
}

// ----- the loop -------------------------------------------------------------------

/// Milliseconds since the loop started.
pub trait Clock {
    fn now(&self) -> Millis;
}

pub struct RealClock(Instant);

impl RealClock {
    pub fn new() -> RealClock {
        RealClock(Instant::now())
    }
}

impl Default for RealClock {
    fn default() -> Self {
        RealClock::new()
    }
}

impl Clock for RealClock {
    fn now(&self) -> Millis {
        self.0.elapsed().as_millis() as Millis
    }
}

/// Runs until every sender of `incoming` is gone or the UI asks to leave TV
/// mode. Ticks every [`watchdog::PERIOD`] and handles messages in between.
pub fn run_loop<D: Desktop>(daemon: &mut Daemon<D>, incoming: &Receiver<Incoming>, clock: &dyn Clock) {
    let mut next_tick = clock.now();
    loop {
        // What queued up while the loop was busy comes first: a slow step in
        // the daemon must never count as a missed UI heartbeat.
        while let Ok(message) = incoming.try_recv() {
            daemon.handle(message, clock.now());
            if daemon.exit_requested() {
                daemon.shutdown();
                return;
            }
        }
        let now = clock.now();
        if now >= next_tick {
            daemon.tick(now);
            next_tick = now + watchdog::PERIOD;
        }
        if daemon.exit_requested() {
            break;
        }
        let wait = next_tick.saturating_sub(clock.now());
        match incoming.recv_timeout(Duration::from_millis(wait)) {
            Ok(message) => daemon.handle(message, clock.now()),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
        if daemon.exit_requested() {
            break;
        }
    }
    daemon.shutdown();
}

/// What the platform parts plug into [`run_daemon_with`].
#[derive(Default)]
pub struct Hooks {
    /// Start the UI and control pipe servers. They send [`Incoming`] on the
    /// sender and write the receiver's messages to the UI.
    #[allow(clippy::type_complexity)]
    pub start_pipes: Option<Box<dyn FnOnce(Sender<Incoming>, Receiver<DaemonMessage>)>>,
    /// Start the input readers; send with [`send_action`]. The run loop keeps
    /// the [`InputShared`] up to date.
    #[allow(clippy::type_complexity)]
    pub start_input: Option<Box<dyn FnOnce(Sender<Incoming>, InputShared)>>,
    /// Features B and D.
    pub session: Option<Box<dyn SessionHandler>>,
    /// Runs the setup scripts (Windows PowerShell, hidden).
    pub scripts: Option<Arc<dyn Scripts>>,
    /// Network status and Wi-Fi; watched every `network::POLL`.
    pub network: Option<Arc<dyn NetworkControl>>,
    /// The system's on-screen keyboard (added on slint-rebuild).
    pub keyboard: Option<Arc<dyn SystemKeyboard>>,
    /// The phone remote's pointer and keys (0.4.0).
    pub hand: Option<Arc<dyn PhoneHand>>,
    /// The apps already on this PC, read only (the app library; added on slint-rebuild).
    pub apps: Option<Arc<dyn AppScan>>,
    /// The microphones (voice to text; added on slint-rebuild).
    pub microphones: Option<Arc<dyn crate::voice::Microphones>>,
    /// Runs the updater's installer (added on slint-rebuild).
    pub installer: Option<Arc<dyn crate::update::RunInstaller>>,
    /// The system's media sessions (basic now playing, 9 December 2026).
    pub media: Option<Arc<dyn MediaSessions>>,
    /// Every program's sound, for the radio (16 December 2026).
    pub sounds: Option<Arc<dyn Sounds>>,
    /// Runs the hidden mpv (16 December 2026).
    pub hidden_process: Option<Arc<dyn HiddenProcess>>,
    /// What the PC plays, for the visualizer (16 December 2026).
    pub played: Option<Arc<dyn crate::visualiser::PlayedSound>>,
}

/// The network status in a log line (no network names: the log may be shared).
fn describe_network(status: &launcher_core::protocol::NetworkStatus) -> String {
    use launcher_core::protocol::ConnectionKind;
    let kind = match status.kind {
        ConnectionKind::Wired => "cable".to_string(),
        ConnectionKind::Wifi => format!("Wi-Fi, signal {}", status.signal.unwrap_or(0)),
        ConnectionKind::None => "not connected".to_string(),
    };
    let internet = if status.internet { "internet" } else { "no internet" };
    let adapter = if status.wifi_adapter { "" } else { ", no Wi-Fi adapter" };
    format!("{kind}, {internet}{adapter}")
}

/// The browser a tile names (`None` for `auto`).
fn installed_browser(choice: BrowserChoice) -> Option<BrowserKind> {
    match choice {
        BrowserChoice::Auto => None,
        BrowserChoice::Edge => Some(BrowserKind::Edge),
        BrowserChoice::Chrome => Some(BrowserKind::Chrome),
        BrowserChoice::Brave => Some(BrowserKind::Brave),
        BrowserChoice::Firefox => Some(BrowserKind::Firefox),
        BrowserChoice::Helium => Some(BrowserKind::Helium),
        BrowserChoice::LibreWolf => Some(BrowserKind::LibreWolf),
        BrowserChoice::Waterfox => Some(BrowserKind::Waterfox),
    }
}

/// A browser's name as people know it.
fn browser_name(kind: BrowserKind) -> &'static str {
    match kind {
        BrowserKind::Edge => "Microsoft Edge",
        BrowserKind::Chrome => "Google Chrome",
        BrowserKind::Brave => "Brave",
        BrowserKind::Firefox => "Firefox",
        BrowserKind::Helium => "Helium",
        BrowserKind::LibreWolf => "LibreWolf",
        BrowserKind::Waterfox => "Waterfox",
    }
}

/// `MISSING: <what>  How to fix: <how>` (CONTRIBUTING.md).
pub fn missing_line(what: &str, how: &str) -> String {
    format!("MISSING: {what}  How to fix: {how}")
}

/// How to fix browsers that are all too old (`MISSING:` lines).
pub const TOO_OLD_HOW: &str = "add Helium or Brave in Settings, This computer";

/// "a web browser new enough for streaming sites (Microsoft Edge 95 is too old)".
pub fn too_old_what(too_old: &[(BrowserKind, u32)]) -> String {
    let named: Vec<String> = too_old.iter().map(|(k, v)| format!("{} {v}", browser_name(*k))).collect();
    let verb = if named.len() == 1 { "is" } else { "are" };
    format!("a web browser new enough for streaming sites ({} {verb} too old)", named.join(", "))
}

/// Browsers in their usual install folders: those new enough to use, and
/// those too old for streaming sites (`browsers::is_too_old`) with their
/// major version. A version that cannot be read counts as new enough.
#[cfg(windows)]
pub fn find_browsers() -> (HashMap<BrowserKind, PathBuf>, Vec<(BrowserKind, u32)>) {
    let roots: Vec<PathBuf> = ["ProgramFiles", "ProgramFiles(x86)", "LOCALAPPDATA"]
        .iter()
        .filter_map(|v| std::env::var_os(v).map(PathBuf::from))
        .collect();
    let candidates: [(BrowserKind, &str); 7] = [
        (BrowserKind::Edge, r"Microsoft\Edge\Application\msedge.exe"),
        (BrowserKind::Brave, r"BraveSoftware\Brave-Browser\Application\brave.exe"),
        (BrowserKind::Chrome, r"Google\Chrome\Application\chrome.exe"),
        (BrowserKind::Firefox, r"Mozilla Firefox\firefox.exe"),
        // Helium's program is chrome.exe too; its folder tells it apart.
        (BrowserKind::Helium, r"imput\Helium\Application\chrome.exe"),
        (BrowserKind::LibreWolf, r"LibreWolf\librewolf.exe"),
        // Waterfox Classic (Firefox 56) has its own folder and is left out.
        (BrowserKind::Waterfox, r"Waterfox\waterfox.exe"),
    ];
    let (mut found, mut too_old) = (HashMap::new(), Vec::new());
    for (kind, rel) in candidates {
        let Some(path) = roots.iter().map(|r| r.join(rel)).find(|p| p.exists()) else { continue };
        match launcher_core::browsers::installed_major_version(kind, &path) {
            Some(major) if launcher_core::browsers::is_too_old(kind, major) => too_old.push((kind, major)),
            _ => {
                found.insert(kind, path);
            }
        }
    }
    (found, too_old)
}

/// The browsers in PATH, by the names their packages use. Edge is not part
/// of the Linux plan. A package manager keeps them new, but an old one that
/// says its version next to itself is still refused.
#[cfg(not(windows))]
pub fn find_browsers() -> (HashMap<BrowserKind, PathBuf>, Vec<(BrowserKind, u32)>) {
    let path: Vec<PathBuf> = std::env::var_os("PATH").map(|p| std::env::split_paths(&p).collect()).unwrap_or_default();
    browsers_in(&path)
}

#[cfg(not(windows))]
fn browsers_in(path: &[PathBuf]) -> (HashMap<BrowserKind, PathBuf>, Vec<(BrowserKind, u32)>) {
    let candidates: [(BrowserKind, &[&str]); 6] = [
        (BrowserKind::Helium, &["helium", "helium-browser"]),
        (BrowserKind::Brave, &["brave-browser", "brave", "brave-browser-stable"]),
        (BrowserKind::Chrome, &["google-chrome", "google-chrome-stable"]),
        (BrowserKind::Firefox, &["firefox", "firefox-esr"]),
        (BrowserKind::LibreWolf, &["librewolf"]),
        (BrowserKind::Waterfox, &["waterfox"]),
    ];
    let (mut found, mut too_old) = (HashMap::new(), Vec::new());
    for (kind, names) in candidates {
        let places = names.iter().flat_map(|n| path.iter().filter(|d| d.is_absolute()).map(move |d| d.join(n)));
        let Some(program) = places.into_iter().find(|p| p.is_file()) else { continue };
        // `/usr/bin/firefox-esr` is a link into the folder that has the version.
        let real = std::fs::canonicalize(&program).unwrap_or_else(|_| program.clone());
        match launcher_core::browsers::installed_major_version(kind, &real) {
            Some(major) if launcher_core::browsers::is_too_old(kind, major) => too_old.push((kind, major)),
            _ => {
                found.insert(kind, program);
            }
        }
    }
    (found, too_old)
}

/// The laptop-test gate (CONTRIBUTING.md, safety on the build laptop): outside laptop test mode every
/// window may be changed; in it, only a window whose process the daemon started (`ours`), and never
/// one it cannot find.
pub fn touch_allowed(laptop_test: bool, window_pid: Option<u32>, ours: &BTreeSet<u32>) -> bool {
    if !laptop_test {
        return true;
    }
    window_pid.is_some_and(|pid| ours.contains(&pid))
}

/// The refusal for a synthetic key press in laptop test mode.
pub const NO_SYNTHETIC_INPUT: &str = "laptop test: no synthetic input";

/// "Block adverts" for a website tile in a profile Tenfoot owns: Brave
/// gets Shields down (or back up) for the site before it starts; Helium's
/// blocker cannot be turned off, which is logged. Never stops a launch;
/// returns a line for the log.
fn ad_blocking(id: &str, kind: BrowserKind, launch: &WebLaunch<'_>, block_ads: bool) -> Option<String> {
    let host = launcher_core::catalog::host_of(launch.url)?;
    match kind {
        BrowserKind::Brave => {
            let dir = backend(kind).profile_dir(launch)?;
            let file = dir.join("Default").join("Preferences");
            let old = std::fs::read_to_string(&file).unwrap_or_default();
            let result = launcher_core::browsers::brave_shields(&old, &host, !block_ads).and_then(|new| match new {
                Some(text) => std::fs::create_dir_all(file.parent().unwrap_or(&dir))
                    .and_then(|()| std::fs::write(&file, text))
                    .map_err(|e| e.to_string())
                    .map(|()| true),
                None => Ok(false),
            });
            match result {
                Ok(true) => Some(format!("{id}: Brave Shields {} for {host}", if block_ads { "up" } else { "down" })),
                Ok(false) => None,
                Err(e) => Some(format!("{id}: Brave Shields for {host} were not changed: {e}")),
            }
        }
        BrowserKind::Helium if !block_ads => {
            Some(format!("{id}: Helium always blocks adverts; {host} may refuse to play"))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(not(windows))]
    #[test]
    fn browsers_by_their_package_names_and_not_too_old_ones() {
        let dir = std::env::temp_dir().join(format!("tenfoot-browsers-{}", std::process::id()));
        let (bin, lib) = (dir.join("bin"), dir.join("lib/firefox-esr"));
        std::fs::create_dir_all(&bin).unwrap();
        std::fs::create_dir_all(&lib).unwrap();
        for name in ["google-chrome-stable", "helium"] {
            std::fs::write(bin.join(name), "").unwrap();
        }
        std::fs::write(lib.join("firefox-esr"), "").unwrap();
        std::fs::write(lib.join("application.ini"), "[App]\nVersion=91.13.0\n").unwrap();
        std::os::unix::fs::symlink(lib.join("firefox-esr"), bin.join("firefox-esr")).unwrap();
        let (found, too_old) = browsers_in(std::slice::from_ref(&bin));
        assert_eq!(found.get(&BrowserKind::Helium), Some(&bin.join("helium")));
        assert_eq!(found.get(&BrowserKind::Chrome), Some(&bin.join("google-chrome-stable")));
        assert_eq!(found.len(), 2);
        assert_eq!(too_old, [(BrowserKind::Firefox, 91)]);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn missing_line_format() {
        assert_eq!(missing_line("a", "b"), "MISSING: a  How to fix: b");
    }

    #[test]
    fn send_action_is_an_input() {
        let (tx, rx) = channel();
        assert!(send_action(&tx, Action::Down));
        assert!(matches!(rx.recv().unwrap(), Incoming::Input(Action::Down)));
    }

    #[test]
    fn laptop_test_touches_only_windows_tenfoot_started() {
        let ours: BTreeSet<u32> = [10, 11].into_iter().collect();
        assert!(touch_allowed(false, Some(99), &ours), "outside laptop test every window may change");
        assert!(touch_allowed(false, None, &ours));
        assert!(touch_allowed(true, Some(11), &ours), "a window of a program Tenfoot started");
        assert!(!touch_allowed(true, Some(99), &ours), "someone else's window is left alone");
        assert!(!touch_allowed(true, None, &ours), "a window that cannot be found is left alone");
        assert!(!touch_allowed(true, Some(10), &BTreeSet::new()), "nothing started, nothing touched");
    }

    #[test]
    fn phases_follow_the_state() {
        assert_eq!(phase_of(&State::Home), Phase::Home);
        assert_eq!(phase_of(&State::Booting { since: 0 }), Phase::Starting);
        assert_eq!(phase_of(&State::Launching { app: "a".into(), since: 0 }), Phase::Busy);
        assert_eq!(phase_of(&State::Returning { apps: vec![], since: 0, killed: false }), Phase::Busy);
        assert_eq!(phase_of(&State::App { apps: vec![] }), Phase::App);
    }
}
