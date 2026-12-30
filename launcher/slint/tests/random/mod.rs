//! Random viewers and a random daemon for the stress, race and soak tests.
//!
//! - [`Model`]: a small daemon (docs/contracts.md §7 in the small) behind the
//!   window's link. It answers like launcherd (`launch` -> `launching`, `home`
//!   -> `returning`, `home` ...), loses what the UI sends while the pipe is
//!   down, says the state again on every reconnection (and gets `ready`
//!   again, as the pipe link resends it), and writes down every message the
//!   protocol forbids in its state (a `launch` while an app starts or runs).
//! - [`Op`]: one step of a viewer or of the daemon: keys, the mouse, daemon
//!   `input`, apps appearing and ending, launches that time out, the daemon
//!   restarting, the pipe dropping, rows written to the config folder (the
//!   worst cases of the break-ui catalogue: no apps, forty apps, long names,
//!   emoji, other scripts), skins, display changes, notices.
//! - [`check`]: the rules after every step.
//!
//! Input is driven from inside the program; nothing reaches the desktop.

#![allow(dead_code, reason = "each test binary uses part of it")]

use std::cell::RefCell;
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

use i_slint_backend_testing::{ElementHandle, mock_elapsed_time};
use launcher_core::apps::{AppEntry, FullscreenMode, Launch, Row as RowEntry, RowsFile};
use launcher_core::config::{ConfigPaths, write_json};
use launcher_core::protocol::{Action, ConfigFile, DaemonMessage, SessionState, ThemeRequest, UiMessage};
use proptest::prelude::*;
use proptest::test_runner::{Config, RngAlgorithm, TestRng, TestRunner};
use slint::platform::{Key, PointerEventButton, WindowEvent};
use slint::{ComponentHandle, LogicalPosition};
use tenfoot_ui::app::{App, AppRc, Options};
use tenfoot_ui::core::input::KeyPress;
use tenfoot_ui::link::{DaemonLink, Inbox};
use tenfoot_ui::{AppWindow, Focus, Nav};

use crate::common;

/// A runner with a fixed seed (or `TENFOOT_SEED`), printed so a failure can be replayed.
pub fn runner(cases: u32) -> TestRunner {
    runner_shrinking(cases, 400)
}

/// As `runner`, with fewer shrinking steps for cases that are slow to run.
pub fn runner_shrinking(cases: u32, max_shrink_iters: u32) -> TestRunner {
    let seed = seed();
    println!("seed {seed} (replay with TENFOOT_SEED={seed})");
    let mut bytes = [0u8; 32];
    bytes[..8].copy_from_slice(&seed.to_le_bytes());
    let config = Config { cases, failure_persistence: None, max_shrink_iters, ..Config::default() };
    TestRunner::new_with_rng(config, TestRng::from_seed(RngAlgorithm::ChaCha, &bytes))
}

pub fn seed() -> u64 {
    std::env::var("TENFOOT_SEED").ok().and_then(|s| s.parse().ok()).unwrap_or(20_261_207)
}

// ----- Worst-case data (break-ui) -----

/// App names a real household produces, up to the longest an app file allows
/// (40 characters, `apps::MAX_NAME_CHARS`): Latin with diacritics and an
/// unbreakable word, emoji (a family made of joined emoji too), Arabic (right
/// to left), Japanese and Chinese (wide, no spaces), Hindi and Vietnamese
/// written with combining marks, and two-letter names.
pub const NAMES: [&str; 16] = [
    "Stremio",
    "X",
    "The Roku Channel",
    "Wiśniewska-Kowalczyk Films and Series 4K",
    "🎬 Films",
    "يوتيوب للتلفزيون",
    "ネットフリックス",
    "BBC iPlayer – Live TV & Catch-up (UK)",
    "Disney+",
    "Jo",
    "Supercalifragilisticexpialidocious-TV-HD",
    "قناة الجزيرة الوثائقية للأفلام والمسلسل",
    "爱奇艺国际版高清电视剧电影综艺动漫纪录片少儿频道全集合",
    "👨\u{200d}👩\u{200d}👧\u{200d}👦 Family Films 🍿",
    "हिन्दी फ़िल्में और धारावाहिक",
    "Truye\u{0302}\u{0300}n hi\u{0300}nh Vie\u{0323}\u{0302}t Nam",
];

pub const ROW_TITLES: [&str; 8] = [
    "Watch",
    "Games for the grandchildren when they visit on Sundays",
    "🎵",
    "Музыка",
    "Ab",
    "الأفلام والمسلسلات العربية للعائلة كلها",
    "ドラマとアニメとバラエティ番組の全部",
    "ดูหนังออนไลน์ฟรีความคมชัดสูงทุกเรื่อง",
];

pub const NOTICES: [&str; 4] = [
    "Saved.",
    "There was a problem saving the app Aleksandra Wiśniewska-Kowalczyk's Films & Series Library: the disk is full.",
    "Playback controls are not built yet.",
    "La aplicación no se abrió. Inténtalo de nuevo o pide ayuda.",
];

/// Row layouts: the sample's size, no apps at all, forty apps in a row, many
/// rows of awkward names, every awkward name and title at once, and 200 apps
/// in eight rows.
pub const ROW_SETS: usize = 7;
/// The row set with no apps at all.
pub const NO_APPS: usize = 1;
/// The row set with every awkward name and row title.
pub const WORST_NAMES: usize = 5;
/// The row set with 200 apps.
pub const MANY_APPS: usize = 6;

fn app_entry(id: &str, name: &str) -> AppEntry {
    AppEntry {
        schema: 1,
        id: id.into(),
        name: name.into(),
        launch: Launch::Program { command: format!("{id}.exe"), args: vec![], working_dir: None },
        icon: Default::default(),
        tile: Default::default(),
        fullscreen: FullscreenMode::Auto,
        keep_open: false,
        start_hidden: false,
    }
}

/// Writes one of the row layouts into the config folder (apps/ and rows.json).
pub fn write_rows(root: &Path, set: usize) {
    let paths = ConfigPaths::new(root);
    let _ = std::fs::remove_dir_all(paths.apps_dir());
    let (count, rows): (usize, Vec<usize>) = match set % ROW_SETS {
        0 => (3, vec![3]),
        1 => (0, vec![]),
        2 => (40, vec![40]),
        3 => (10, vec![1, 4, 2, 3]),
        4 => (6, vec![2, 2, 2]),
        WORST_NAMES => (NAMES.len() * 2, vec![NAMES.len() / 2, 1, NAMES.len() / 2, 3, NAMES.len() - 4]),
        _ => (200, vec![25; 8]),
    };
    let ids: Vec<String> = (0..count).map(|i| format!("app-{i}")).collect();
    for (i, id) in ids.iter().enumerate() {
        paths.save_app(&app_entry(id, NAMES[i % NAMES.len()])).expect("an app file");
    }
    let mut next = 0;
    let rows = rows
        .iter()
        .enumerate()
        .map(|(r, n)| {
            let apps = ids[next..next + n].to_vec();
            next += n;
            RowEntry {
                id: format!("row-{r}"),
                title: ROW_TITLES[(r + set) % ROW_TITLES.len()].into(),
                apps,
                order: Default::default(),
            }
        })
        .collect();
    write_json(&paths.rows_file(), &RowsFile { schema: 1, rows, recently_used: false }).expect("rows.json");
}

/// Writes rows of named apps into the config folder: (row title, app names).
pub fn write_named_rows(root: &Path, rows: &[(&str, &[&str])]) {
    let paths = ConfigPaths::new(root);
    let _ = std::fs::remove_dir_all(paths.apps_dir());
    let rows = rows
        .iter()
        .enumerate()
        .map(|(r, (title, names))| {
            let apps: Vec<String> = (0..names.len()).map(|c| format!("app-{r}-{c}")).collect();
            for (id, name) in apps.iter().zip(names.iter()) {
                paths.save_app(&app_entry(id, name)).expect("an app file");
            }
            RowEntry { id: format!("row-{r}"), title: (*title).into(), apps, order: Default::default() }
        })
        .collect();
    write_json(&paths.rows_file(), &RowsFile { schema: 1, rows, recently_used: false }).expect("rows.json");
}

// ----- The model daemon -----

pub struct Model {
    pub state: SessionState,
    pub connected: bool,
    /// Setup requests go unanswered (a slow or stuck helper).
    pub slow_setup: bool,
    pub sent: Vec<UiMessage>,
    /// Sent while the pipe was down (the pipe link drops them).
    pub lost: Vec<UiMessage>,
    pub violations: Vec<String>,
    pub heartbeat: bool,
    inbox: Inbox,
    display: (f64, bool, bool),
    ready: Option<UiMessage>,
}

pub type ModelRc = Rc<RefCell<Model>>;

impl Model {
    fn new(inbox: Inbox) -> Model {
        Model {
            state: SessionState::Booting,
            connected: true,
            slow_setup: false,
            sent: Vec::new(),
            lost: Vec::new(),
            violations: Vec::new(),
            heartbeat: true,
            inbox,
            display: (1.0, false, false),
            ready: None,
        }
    }

    pub fn say(&self, message: DaemonMessage) {
        self.inbox.borrow_mut().push_back(message);
    }

    pub fn go(&mut self, state: SessionState) {
        self.state = state.clone();
        self.say(DaemonMessage::State { state });
    }

    fn app_in_front(&self) -> Option<String> {
        match &self.state {
            SessionState::Launching { app_id } => Some(app_id.clone()),
            SessionState::App { app_ids } => app_ids.first().cloned(),
            _ => None,
        }
    }

    /// Home on the remote or the UI's `home`: whatever runs closes, then home.
    pub fn home_pressed(&mut self) {
        if self.app_in_front().is_some() {
            self.go(SessionState::Returning);
            self.go(SessionState::Home);
        }
    }

    /// The app's window appeared.
    pub fn app_appears(&mut self) {
        if let SessionState::Launching { app_id } = &self.state {
            let app_ids = vec![app_id.clone()];
            self.go(SessionState::App { app_ids });
        }
    }

    /// The app ended by itself (or never opened).
    pub fn app_ends(&mut self) {
        match self.state.clone() {
            SessionState::Launching { app_id } => {
                self.say(DaemonMessage::LaunchFailed { app_id, message: "The app closed before it opened.".into() });
            }
            SessionState::App { app_ids } => {
                let app_id = app_ids.first().cloned().unwrap_or_default();
                self.say(DaemonMessage::AppExited { app_id, code: Some(0) });
            }
            _ => return,
        }
        self.go(SessionState::Returning);
        self.go(SessionState::Home);
    }

    pub fn launch_times_out(&mut self) {
        if let SessionState::Launching { app_id } = self.state.clone() {
            let message = "The app did not open. Try again, or ask for help.".into();
            self.say(DaemonMessage::LaunchFailed { app_id, message });
            self.go(SessionState::Returning);
            self.go(SessionState::Home);
        }
    }

    /// `launcherctl launch` (or autolaunch): an app starts without the UI asking.
    pub fn ctl_launch(&mut self, app_id: &str) {
        if self.state == SessionState::Home {
            self.go(SessionState::Launching { app_id: app_id.into() });
        }
    }

    /// The pipe goes. Nothing reaches the UI until it is back.
    pub fn disconnect(&mut self) {
        self.connected = false;
    }

    /// The pipe is back: the daemon says its state (`UiConnected`), then hears
    /// the `ready` the pipe link sends again by itself.
    pub fn reconnect(&mut self) {
        self.connected = true;
        let state = self.state.clone();
        self.say(DaemonMessage::State { state });
        if let Some(ready) = self.ready.clone() {
            self.hear(&ready);
        }
    }

    fn hear(&mut self, message: &UiMessage) {
        match message {
            UiMessage::Ready { .. } => {
                self.ready = Some(message.clone());
                if self.state == SessionState::Booting {
                    self.go(SessionState::Home);
                }
                let (text_scale, reduce_motion, lite) = self.display;
                self.say(DaemonMessage::Display { text_scale, reduce_motion, lite });
            }
            UiMessage::Launch { app_id } => {
                if self.state == SessionState::Home {
                    self.go(SessionState::Launching { app_id: app_id.clone() });
                } else {
                    self.violations.push(format!("launch {app_id} while {:?}", self.state));
                    self.say(DaemonMessage::LaunchFailed {
                        app_id: app_id.clone(),
                        message: "Another app is still open or starting.".into(),
                    });
                }
            }
            UiMessage::Home => self.home_pressed(),
            UiMessage::CloseApp { app_id } if self.app_in_front().as_ref() == Some(app_id) => self.home_pressed(),
            UiMessage::Setup { id, .. } if !self.slow_setup => {
                self.say(DaemonMessage::setup_ok(*id, &serde_json::Value::Null));
            }
            UiMessage::SaveApp { .. } | UiMessage::DeleteApp { .. } => {
                self.say(DaemonMessage::ConfigChanged { what: ConfigFile::Apps });
            }
            UiMessage::SaveRows { .. } => self.say(DaemonMessage::ConfigChanged { what: ConfigFile::Rows }),
            UiMessage::Display { text_scale, reduce_motion, lite } => {
                let d = &mut self.display;
                d.0 = text_scale.unwrap_or(d.0);
                d.1 = reduce_motion.unwrap_or(d.1);
                d.2 = lite.unwrap_or(d.2);
                let (text_scale, reduce_motion, lite) = self.display;
                self.say(DaemonMessage::Display { text_scale, reduce_motion, lite });
            }
            UiMessage::Theme(ThemeRequest::Shell { shell }) => {
                self.say(DaemonMessage::Skin { shell: shell.clone(), skin: None, safe: false });
            }
            UiMessage::Theme(ThemeRequest::Lite { on }) => {
                self.display.2 = *on;
                let (text_scale, reduce_motion, lite) = self.display;
                self.say(DaemonMessage::Display { text_scale, reduce_motion, lite });
            }
            UiMessage::Running => self.say(DaemonMessage::Running { app_ids: vec![], background: vec![] }),
            _ => {}
        }
    }
}

/// The window's link to the model.
struct ModelLink(ModelRc);

impl DaemonLink for ModelLink {
    fn send(&mut self, message: &UiMessage) {
        let mut m = self.0.borrow_mut();
        if !m.connected {
            // The pipe link keeps only `ready` for the next connection.
            if matches!(message, UiMessage::Ready { .. }) {
                m.ready = Some(message.clone());
            }
            m.lost.push(message.clone());
            return;
        }
        m.sent.push(message.clone());
        m.hear(message);
    }

    fn set_heartbeat(&mut self, on: bool) {
        self.0.borrow_mut().heartbeat = on;
    }

    fn heartbeat(&self) -> bool {
        self.0.borrow().heartbeat
    }

    fn sent(&self) -> Vec<UiMessage> {
        self.0.borrow().sent.clone()
    }
}

/// A window on the model daemon, reading its rows from a temporary config folder.
pub struct Rig {
    pub app: AppRc,
    pub model: ModelRc,
    pub root: PathBuf,
}

impl Drop for Rig {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

static RIGS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

impl Rig {
    pub fn new(rows: usize, options: Options) -> Rig {
        Rig::with(|root| write_rows(root, rows), options)
    }

    /// A rig whose config folder holds these rows: (row title, app names).
    pub fn named(rows: &[(&str, &[&str])], options: Options) -> Rig {
        Rig::with(|root| write_named_rows(root, rows), options)
    }

    /// On a copy of a config folder that is there already.
    pub fn copied(from: &Path, options: Options) -> Rig {
        fn copy(from: &Path, to: &Path) {
            std::fs::create_dir_all(to).expect("a folder");
            for entry in std::fs::read_dir(from).expect("the folder to copy").flatten() {
                let target = to.join(entry.file_name());
                if entry.path().is_dir() {
                    copy(&entry.path(), &target);
                } else {
                    std::fs::copy(entry.path(), target).expect("a copied file");
                }
            }
        }
        Rig::with(|root| copy(from, root), options)
    }

    fn with(write: impl FnOnce(&Path), options: Options) -> Rig {
        let n = RIGS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let root = std::env::temp_dir().join(format!("tenfoot-random-{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        write(&root);
        let inbox: Inbox = Rc::new(RefCell::new(VecDeque::new()));
        let model = Rc::new(RefCell::new(Model::new(inbox.clone())));
        let ui = AppWindow::new().expect("the window");
        ui.window().set_size(slint::PhysicalSize::new(common::SIZE.0, common::SIZE.1));
        ui.show().expect("shown");
        let options = Options { config_dir: Some(root.clone()), ..options };
        let app = App::new(ui, options, Box::new(ModelLink(model.clone())), inbox);
        app.borrow_mut().start();
        common::settle();
        Rig { app, model, root }
    }

    pub fn settled(&self) {
        common::settle();
        self.app.borrow_mut().pump();
    }
}

// ----- Steps -----

pub const KEYS: [Key; 9] = [
    Key::UpArrow,
    Key::DownArrow,
    Key::LeftArrow,
    Key::RightArrow,
    Key::Return,
    Key::Escape,
    Key::Home,
    Key::PageUp,
    Key::PageDown,
];

/// Every built-in home shell (a skin message switches between them).
pub const HOME_SHELLS: [&str; 5] = ["dock", "no-dock", "app-grid", "one-row", "lavender"];

#[derive(Clone, Debug)]
pub enum Op {
    Key(usize),
    /// A digit, a letter or Backspace: text in a text field, an action elsewhere.
    Text(char),
    /// The daemon forwards a remote button (only at home, as launcherd does).
    Input(usize),
    HoverItem(usize),
    ClickItem(usize),
    RightClick,
    Wheel(bool),
    /// The on-screen Home button (shown while a mouse is in use).
    PointerHome,
    /// A screen of the registry, as its tile or menu would open it.
    Open(usize),
    AppAppears,
    AppEnds,
    LaunchTimesOut,
    CtlLaunch,
    DaemonRestarts,
    /// The pipe drops and comes back; the app in front may end meanwhile.
    PipeDrops {
        app_ended: bool,
    },
    /// The pipe drops and stays down (what the UI sends meanwhile is lost) ...
    PipeDown,
    /// ... until it comes back.
    PipeUp,
    Running(bool),
    Rows(usize),
    Skin {
        /// An index of [`HOME_SHELLS`].
        shell: usize,
        safe: bool,
    },
    Display {
        scale: usize,
        lite: bool,
        reduce: bool,
    },
    Notice(usize),
    AdminMenu,
    SlowSetup(bool),
    ThemeReset,
    /// Mock time passes with nothing settled (mid-animation).
    Time(u16),
}

pub const SCALES: [f64; 8] = [0.75, 0.85, 1.0, 1.15, 1.25, 1.5, 1.75, 2.0];
const ACTIONS: [Action; 7] =
    [Action::Up, Action::Down, Action::Left, Action::Right, Action::Ok, Action::Back, Action::Home];

pub fn op() -> impl Strategy<Value = Op> {
    prop_oneof![
        30 => (0..KEYS.len()).prop_map(Op::Key),
        3 => prop::sample::select(vec!['1', '7', 'a', 'z', ' ', '\u{8}']).prop_map(Op::Text),
        6 => (0..ACTIONS.len()).prop_map(Op::Input),
        4 => (0..64usize).prop_map(Op::HoverItem),
        4 => (0..64usize).prop_map(Op::ClickItem),
        1 => Just(Op::RightClick),
        2 => any::<bool>().prop_map(Op::Wheel),
        1 => Just(Op::PointerHome),
        3 => (0..64usize).prop_map(Op::Open),
        4 => Just(Op::AppAppears),
        3 => Just(Op::AppEnds),
        1 => Just(Op::LaunchTimesOut),
        1 => Just(Op::CtlLaunch),
        1 => Just(Op::DaemonRestarts),
        2 => any::<bool>().prop_map(|app_ended| Op::PipeDrops { app_ended }),
        1 => Just(Op::PipeDown),
        2 => Just(Op::PipeUp),
        1 => any::<bool>().prop_map(Op::Running),
        2 => (0..ROW_SETS).prop_map(Op::Rows),
        1 => (0..HOME_SHELLS.len(), prop::bool::weighted(0.2)).prop_map(|(shell, safe)| Op::Skin { shell, safe }),
        2 => (0..SCALES.len(), any::<bool>(), any::<bool>())
            .prop_map(|(scale, lite, reduce)| Op::Display { scale, lite, reduce }),
        1 => (0..NOTICES.len()).prop_map(Op::Notice),
        1 => Just(Op::AdminMenu),
        1 => any::<bool>().prop_map(Op::SlowSetup),
        1 => Just(Op::ThemeReset),
        6 => (1..160u16).prop_map(Op::Time),
    ]
}

/// What a step did that the checks need to know.
#[derive(Default)]
pub struct Did {
    /// Home was pressed where the window takes it.
    pub home: bool,
    /// Mock time passed without settling (animations may be mid-way).
    pub unsettled: bool,
}

fn dispatch(app: &AppRc, event: WindowEvent) {
    let ui = app.borrow().ui().clone_strong();
    ui.window().dispatch_event(event);
}

fn click_at(app: &AppRc, at: LogicalPosition, button: PointerEventButton) {
    dispatch(app, WindowEvent::PointerMoved { position: at });
    dispatch(app, WindowEvent::PointerPressed { position: at, button });
    dispatch(app, WindowEvent::PointerReleased { position: at, button });
}

fn item_center(app: &AppRc, index: usize) -> Option<LogicalPosition> {
    let items = app.borrow().items();
    let (w, h) = (common::SIZE.0 as f32, common::SIZE.1 as f32);
    // Only items the mouse can reach: on screen.
    let on_screen: Vec<_> = items
        .iter()
        .filter(|i| {
            let (x, y) = i.rect.center();
            (0.0..w).contains(&x) && (0.0..h).contains(&y)
        })
        .collect();
    let item = on_screen.get(index % on_screen.len().max(1))?;
    let (x, y) = item.rect.center();
    Some(LogicalPosition::new(x, y))
}

fn opening(app: &AppRc) -> bool {
    !app.borrow().ui().global::<Nav>().get_opening().is_empty()
}

/// Runs one step. The window is hidden while an app is in front, so the viewer's
/// keys and mouse reach it only otherwise (launchd forwards remote buttons at home).
pub fn run(rig: &Rig, op: &Op) -> Did {
    let app = &rig.app;
    let model = &rig.model;
    let in_app = matches!(model.borrow().state, SessionState::App { .. });
    let mut did = Did::default();
    let daemon_op = !matches!(
        op,
        Op::Key(_)
            | Op::Text(_)
            | Op::HoverItem(_)
            | Op::ClickItem(_)
            | Op::RightClick
            | Op::Wheel(_)
            | Op::PointerHome
            | Op::Open(_)
            | Op::Time(_)
            | Op::PipeDown
            | Op::PipeUp
    );
    if daemon_op && !model.borrow().connected {
        return did;
    }
    match op {
        Op::Key(k) if !in_app => {
            did.home = KEYS[*k] == Key::Home;
            app.borrow_mut().key(&KeyPress::key(KEYS[*k]));
        }
        Op::Text(c) if !in_app => {
            app.borrow_mut().key(&KeyPress::text(&c.to_string()));
        }
        Op::Input(a) => {
            let action = ACTIONS[*a];
            let home = model.borrow().state == SessionState::Home;
            if home {
                did.home = action == Action::Home;
                app.borrow_mut().receive(DaemonMessage::Input { action });
            } else if action == Action::Home {
                model.borrow_mut().home_pressed();
                app.borrow_mut().pump();
            }
        }
        Op::HoverItem(i) if !in_app => {
            if let Some(at) = item_center(app, *i) {
                dispatch(app, WindowEvent::PointerMoved { position: at });
            }
        }
        Op::ClickItem(i) if !in_app => {
            if let Some(at) = item_center(app, *i) {
                click_at(app, at, PointerEventButton::Left);
            }
        }
        Op::RightClick if !in_app => click_at(app, LogicalPosition::new(4.0, 4.0), PointerEventButton::Right),
        Op::Wheel(down) if !in_app => {
            let position = LogicalPosition::new(960.0, 540.0);
            let delta_y = if *down { -120.0 } else { 120.0 };
            // Bursts are one step apart (the core takes one step per 250 ms).
            mock_elapsed_time(Duration::from_millis(300));
            dispatch(app, WindowEvent::PointerScrolled { position, delta_x: 0.0, delta_y });
        }
        Op::PointerHome if !in_app => {
            dispatch(app, WindowEvent::PointerMoved { position: LogicalPosition::new(6.0, 6.0) });
            common::settle();
            let ui = app.borrow().ui().clone_strong();
            // The mouse's own Home button, not any text that reads "Home" (the
            // Buttons screen lists a "Home" action: the soak clicked that row).
            let home = ElementHandle::find_by_element_id(&ui, "PointerHome::label").next();
            if let Some(button) = home {
                let (p, s) = (button.absolute_position(), button.size());
                did.home = true;
                click_at(
                    app,
                    LogicalPosition::new(p.x + s.width / 2.0, p.y + s.height / 2.0),
                    PointerEventButton::Left,
                );
            }
        }
        Op::Open(i) if !in_app && !opening(app) => {
            let views: Vec<_> = common::views()
                .into_iter()
                // Not the startup code screen: only the code leaves it.
                .filter(|(s, _)| *s != "lock" && tenfoot_ui::screens::find(s).is_some_and(|d| !d.home))
                .collect();
            let (screen, view) = views[*i % views.len()];
            app.borrow_mut().open(screen, view);
        }
        Op::AppAppears => model.borrow_mut().app_appears(),
        Op::AppEnds => model.borrow_mut().app_ends(),
        Op::LaunchTimesOut => model.borrow_mut().launch_times_out(),
        Op::CtlLaunch => model.borrow_mut().ctl_launch("app-0"),
        Op::DaemonRestarts => {
            model.borrow_mut().disconnect();
            tenfoot_ui::app::link_changed(false);
            let mut m = model.borrow_mut();
            // A new daemon knows of no app (it ended them with the old session).
            m.state = SessionState::Booting;
            m.connected = true;
            drop(m);
            tenfoot_ui::app::link_changed(true);
            model.borrow_mut().reconnect();
        }
        Op::PipeDrops { app_ended } => {
            model.borrow_mut().disconnect();
            tenfoot_ui::app::link_changed(false);
            if *app_ended && model.borrow().app_in_front().is_some() {
                model.borrow_mut().state = SessionState::Home;
            }
            tenfoot_ui::app::link_changed(true);
            model.borrow_mut().reconnect();
        }
        Op::PipeDown if model.borrow().connected => {
            model.borrow_mut().disconnect();
            tenfoot_ui::app::link_changed(false);
        }
        Op::PipeUp if !model.borrow().connected => {
            tenfoot_ui::app::link_changed(true);
            model.borrow_mut().reconnect();
        }
        Op::Running(on) => {
            let app_ids = if *on { vec!["app-0".to_string()] } else { vec![] };
            model.borrow().say(DaemonMessage::Running { app_ids, background: vec![] });
        }
        Op::Rows(set) => {
            write_rows(&rig.root, *set);
            model.borrow().say(DaemonMessage::ConfigChanged { what: ConfigFile::Apps });
        }
        Op::Skin { shell, safe } => {
            let shell = HOME_SHELLS[*shell];
            model.borrow().say(DaemonMessage::Skin { shell: shell.into(), skin: None, safe: *safe });
        }
        Op::Display { scale, lite, reduce } => {
            let text_scale = SCALES[*scale];
            model.borrow_mut().display = (text_scale, *reduce, *lite);
            model.borrow().say(DaemonMessage::Display { text_scale, reduce_motion: *reduce, lite: *lite });
        }
        Op::Notice(i) => model.borrow().say(DaemonMessage::Notice { message: NOTICES[*i].into() }),
        Op::AdminMenu if !in_app => model.borrow().say(DaemonMessage::AdminMenu),
        Op::SlowSetup(on) => model.borrow_mut().slow_setup = *on,
        Op::ThemeReset => model.borrow().say(DaemonMessage::ThemeReset { reason: "Plain theme.".into() }),
        Op::Time(ms) => {
            mock_elapsed_time(Duration::from_millis(u64::from(*ms)));
            slint::platform::update_timers_and_animations();
            did.unsettled = true;
        }
        _ => {}
    }
    app.borrow_mut().pump();
    if !did.unsettled {
        common::settle();
        app.borrow_mut().pump();
    }
    did
}

// ----- The rules -----

/// The rules after every step. Positions are checked only once animations
/// have finished (`did.unsettled` false).
pub fn check(rig: &Rig, did: &Did) -> Result<(), String> {
    let app = &rig.app;
    let model = rig.model.borrow();
    if let Some(v) = model.violations.first() {
        return Err(format!("the UI sent what the protocol forbids: {v}"));
    }
    app.borrow_mut().refresh_focus(false);
    let a = app.borrow();
    let ui = a.ui();

    // One item focused, the same in Slint, with one ring, on screen.
    let items = a.items();
    let Some(focused) = a.focused() else { return Err("nothing focused".into()) };
    let Some(item) = items.iter().find(|i| i.id == focused) else {
        return Err(format!("the focused item {focused} is not on screen"));
    };
    if ui.global::<Focus>().get_focused() != focused.as_str() {
        return Err(format!("Slint shows {} focused, the core {focused}", ui.global::<Focus>().get_focused()));
    }
    let marks = common::checks::focus_marks(ui);
    if marks != 1 {
        return Err(format!("{marks} focus marks"));
    }
    if !did.unsettled {
        let (w, h) = (common::SIZE.0 as f32, common::SIZE.1 as f32);
        let (cx, cy) = item.rect.center();
        // Known finding (docs/testing.md): at 2x text a setup choice card can
        // be taller than the window; then it must at least be partly on screen.
        let r = item.rect;
        let taller = r.height > h && r.y < h && r.y + r.height > 0.0 && (0.0..=w).contains(&cx);
        if !taller && (!(0.0..=w).contains(&cx) || !(0.0..=h).contains(&cy)) {
            return Err(format!(
                "the focused item {focused} is off screen at ({cx:.0}, {cy:.0}) on {}",
                a.current_screen()
            ));
        }
    }

    // Home: the home screen's first item (the setup wizard may show its step list).
    if did.home && a.current_screen() != "setup" {
        if a.current_screen() != a.home_screen() {
            return Err(format!("Home left {} open", a.current_screen()));
        }
        let first = items.first().map(|i| i.id.clone());
        if a.focused() != first {
            return Err(format!("Home focused {:?}, not the first item {first:?}", a.focused()));
        }
    }

    // The overlay and the window follow the daemon's session (as far as the
    // window can know it: not while the pipe is down).
    let opening = ui.global::<Nav>().get_opening().to_string();
    if did.home && !opening.is_empty() {
        return Err(format!("\"Opening {opening}\" stayed after Home"));
    }
    if !model.connected {
        return Ok(());
    }
    match &model.state {
        SessionState::Home => {
            if !opening.is_empty() {
                return Err(format!("\"Opening {opening}\" stuck while the daemon is home"));
            }
            if !a.visible() {
                return Err("the window is hidden while the daemon is home".into());
            }
        }
        SessionState::App { .. } if a.visible() => return Err("the window shows while an app is in front".into()),
        _ => {}
    }
    let app_in_front = matches!(model.state, SessionState::App { .. });
    if model.heartbeat == app_in_front {
        return Err(format!("heartbeat {} during {:?}", model.heartbeat, model.state));
    }
    Ok(())
}

/// Brings the pipe back if a sequence left it down, so the last check sees the daemon.
pub fn reconnect(rig: &Rig) -> Did {
    if !rig.model.borrow().connected {
        return run(rig, &Op::PipeUp);
    }
    Did::default()
}

/// Where the window is, for failure messages.
pub fn context(rig: &Rig) -> String {
    let a = rig.app.borrow();
    let focused = a.focused().unwrap_or_default();
    let rect = a.items().into_iter().find(|i| i.id == focused).map(|i| i.rect);
    let t = a.ui().global::<tenfoot_ui::Tokens>();
    let labels: Vec<String> = i_slint_backend_testing::ElementQuery::from_root(a.ui())
        .match_descendants()
        .find_all()
        .iter()
        .filter_map(ElementHandle::accessible_label)
        .map(|s| s.to_string())
        .filter(|s| !s.is_empty())
        .take(10)
        .collect();
    format!(
        "[screen {}, focused {focused} at {rect:?}, text {}, lite {}, daemon {:?}, labels {labels:?}]",
        a.current_screen(),
        t.get_user_text_scale(),
        t.get_lite(),
        rig.model.borrow().state
    )
}

/// A test step's text for failure messages.
pub fn describe(ops: &[Op], at: usize) -> String {
    let from = at.saturating_sub(6);
    let recent: Vec<String> = ops[from..=at].iter().map(|o| format!("{o:?}")).collect();
    format!("step {at} ({:?}); the steps before: {}", ops[at], recent.join(", "))
}
