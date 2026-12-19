//! Offline mode: answers like a daemon (launcher/ui/src/core/link.ts
//! createMockLink) and records what was sent. Used by `--sample`, the
//! contract test, the behaviour tests and the screenshots.
//!
//! It plays the daemon's session (docs/contracts.md §7) in the small: `launch`
//! is answered with `state launching`, `home` while an app starts or runs with
//! `state returning` then `state home`, and a config write with
//! `configChanged`, a theme change with `skin` (an export with `themeCode`,
//! a bad import with `themeError`). `ready` is also answered with a wired
//! `network` status, and `wifi` with sample networks (`Upstairs` takes the
//! password "correct horse"; a scan never finds real networks). A test can script other answers with [`Replies`]: the next
//! message of a given type is answered with exactly those messages instead.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::rc::Rc;

use launcher_core::buttons::{InputFile, action_name, button_name};
use launcher_core::catalog::{self, Catalog};
use launcher_core::config::{HomeWidgets, OnScreenKeyboard, ShellOptions, clean_home_widgets, clean_shell_options};
use launcher_core::files::{MediaKind, media_kind};
use launcher_core::games::GameStore;
use launcher_core::protocol::{
    ButtonsRequest, CatalogKind, CatalogReply, CatalogRequest, ConfigFile, ConnectionKind, DaemonMessage, FilesReply,
    FilesRequest, GameTile, GamesReply, GamesRequest, InstalledApp, InstalledKind, MicrophoneInfo, ModelState,
    NetworkStatus, Package, PackageSource, RadioReply, RadioRequest, SessionState, Station, StoreGames, StoreState,
    ThemeRequest, UiMessage, UpdateRequest, UpdateState, UpdateStatus, VIDEO_APP, VoiceRequest, VoiceState,
    VoiceStatus, WifiNetwork, WifiRequest,
};
use launcher_core::sentences;
use launcher_core::skin::SkinV1;
use launcher_core::theme;
use launcher_core::theme::share::{self, SharedLook};

use super::{DaemonLink, Inbox};

/// One scripted answer: the wire type of the message, the answers to send instead.
type Script = (String, Vec<DaemonMessage>);

/// Scripted answers, shared between a test and the link.
#[derive(Clone, Default)]
pub struct Replies(Rc<RefCell<VecDeque<Script>>>);

impl Replies {
    /// The next message of this wire type (`"launch"`, `"home"`, `"saveApp"` ...)
    /// is answered with `answers` (none at all if empty).
    pub fn push(&self, kind: &str, answers: Vec<DaemonMessage>) {
        self.0.borrow_mut().push_back((kind.to_string(), answers));
    }

    fn take(&self, message: &UiMessage) -> Option<Vec<DaemonMessage>> {
        let kind = wire_type(message)?;
        let mut queue = self.0.borrow_mut();
        let at = queue.iter().position(|(k, _)| *k == kind)?;
        queue.remove(at).map(|(_, answers)| answers)
    }
}

/// `"launch"` for `{"type":"launch",...}`.
fn wire_type(message: &UiMessage) -> Option<String> {
    let value = serde_json::to_value(message).ok()?;
    value.get("type")?.as_str().map(str::to_owned)
}

pub struct OfflineLink {
    inbox: Inbox,
    sent: Vec<UiMessage>,
    heartbeat: bool,
    /// The display settings the answers carry.
    display: (f64, bool, bool),
    /// The app starting or in front, as the daemon would know it.
    away: Option<String>,
    /// That app is open, not still starting.
    in_front: bool,
    /// Apps with "Keep open when I go Home" on, and those kept open now.
    keep_open: BTreeSet<String>,
    background: Vec<String>,
    hidden_games: BTreeSet<String>,
    replies: Replies,
    /// The look, as the daemon would keep it: the shell and a saved skin.
    shell: String,
    skin: Option<SkinV1>,
    /// The sample Wi-Fi networks in reach.
    wifi: Vec<WifiNetwork>,
    /// config.json's `onScreenKeyboard` and `homeWidgets`, as the daemon keeps them.
    keyboard: OnScreenKeyboard,
    widgets: HomeWidgets,
    /// config.json's `codeAsks` (what the settings code protects).
    code_asks: launcher_core::admin::CodeAsks,
    /// config.json's `showNowPlaying` (offline, the sample card plays nothing).
    show_now_playing: bool,
    ui_sounds: bool,
    screen_mode: Option<launcher_core::config::ScreenMode>,
    /// `input.json` in memory (the Buttons screen).
    buttons: InputFile,
    /// Per-shell looks: the skin each shell comes back with, and its settings.
    shell_skins: BTreeMap<String, SkinV1>,
    shell_options: ShellOptions,
    /// `theme-codes` in memory: (file name, its text), newest first.
    code_files: Vec<(String, String)>,
    /// Voice to text as the sample daemon has it (no microphone is opened).
    voice: VoiceStatus,
    /// The updater as the sample daemon has it (nothing is downloaded or run).
    update: UpdateStatus,
    /// Made-up radio stations (nothing is asked of the internet, nothing plays).
    radio: Vec<Station>,
}

/// Radio in offline mode: made-up stations, two of them favorites.
pub fn sample_stations() -> Vec<Station> {
    let station = |(name, tags, country, favourite): &(&str, &str, &str, bool)| Station {
        station_uuid: name.to_lowercase().replace(' ', "-"),
        name: (*name).into(),
        url_resolved: String::new(),
        favicon: String::new(),
        country: (*country).into(),
        tags: (*tags).into(),
        favourite: *favourite,
    };
    [
        ("Harbour Jazz", "jazz,smooth jazz", "The Netherlands", true),
        ("Night Drive FM", "dance,electronic", "Germany", true),
        ("City Pop 101", "pop,hits", "The United States Of America", false),
        ("Golden Years Radio", "oldies,60s", "The United Kingdom Of Great Britain And Northern Ireland", false),
        ("Rock Garage", "rock,classic rock", "Canada", false),
        ("Quiet Room", "chillout,ambient", "Switzerland", false),
        ("Concert Hall Classical", "classical,opera", "Austria", false),
        ("Blue Ridge Country", "country,folk", "The United States Of America", false),
        ("Radio Retro 80s", "80s,pop", "France", false),
        ("Sunset Soul", "soul,funk", "Brazil", false),
        ("World News Live", "news,talk", "Ireland", false),
        ("Block Party Radio", "hip hop,rap", "The United States Of America", false),
    ]
    .iter()
    .map(station)
    .collect()
}

/// The updater in offline mode: a sample version with one kept before it,
/// nothing checked yet, the automatic check off (its default).
pub fn sample_update() -> UpdateStatus {
    UpdateStatus {
        current: "0.1.0".into(),
        previous: Some("0.0.9".into()),
        automatic: false,
        last_check: None,
        can_update: true,
        state: UpdateState::Idle,
        notes: None,
        updated_from: None,
    }
}

/// The notes of the sample version a check finds (the manifest's `notes`).
pub const SAMPLE_UPDATE_NOTES: &str =
    "Rows your way: add, remove and move rows.\nApps per row, from five to eight.\nA faster start.";

/// Voice to text in offline mode: two sample microphones, no model yet.
pub fn sample_voice() -> VoiceStatus {
    let mic = |name: &str, usb| MicrophoneInfo { id: name.into(), name: name.into(), usb };
    VoiceStatus {
        enabled: true,
        engine: true,
        model: ModelState::Missing,
        model_mb: launcher_core::voice::MODEL.megabytes(),
        microphones: vec![mic("Microphone (USB receiver)", true), mic("Microphone Array (built in)", false)],
        microphone: None,
        listening_with: Some("Microphone (USB receiver)".into()),
    }
}

/// The theme code folder as offline mode shows it (no real path, no user name).
pub const SAMPLE_CODES_FOLDER: &str = r"%APPDATA%\tv-launcher\theme-codes";

/// Sample code files: a friend's Lavender, a code whose colours Tenfoot raises,
/// and one that is not a code.
pub fn sample_code_files() -> Vec<(String, String)> {
    let mut lavender = theme::safe_skin("lavender");
    lavender.name = "Grandma's lavender".into();
    lavender.colors.accent = launcher_core::skin::HexColor::parse("#f6c8e4").expect("a color");
    let options = BTreeMap::from([("name".to_string(), "on".to_string())]);
    let look = |skin, options| SharedLook { skin, options, pack_hint: None };
    let good = share::encode_look(&look(lavender, options)).unwrap_or_default();
    let mut grey = theme::safe_skin("one-row");
    grey.name = "Dim room".into();
    grey.colors.text = launcher_core::skin::HexColor::parse("#3a3a44").expect("a color");
    // Text too dim to read: a code may carry it, the reader raises it.
    let dim = share::encode_look(&look(grey, BTreeMap::new())).unwrap_or_default();
    vec![
        ("grandmas-lavender.txt".into(), good),
        ("dim-room.txt".into(), dim),
        ("shopping-list.txt".into(), "Milk, eggs, bread".into()),
    ]
}

/// The library's Windows apps that are "on this PC" offline.
pub const SAMPLE_PROGRAMS: [&str; 2] = ["steam-big-picture", "kodi"];

/// The Windows app store offline: VLC from winget and from the Microsoft
/// Store, as the real search for "vlc" lists them.
pub fn sample_packages() -> Vec<Package> {
    vec![
        Package {
            name: "VLC media player".into(),
            id: "VideoLAN.VLC".into(),
            version: Some("3.0.24".into()),
            source: PackageSource::Winget,
        },
        Package { name: "VLC".into(), id: "XPDM1ZW6815MQM".into(), version: None, source: PackageSource::Msstore },
    ]
}

/// Made-up apps "on this PC" offline (never the names of a real PC's apps).
pub fn sample_installed() -> Vec<InstalledApp> {
    let app = |name: &str, kind, target: &str| InstalledApp { name: name.into(), kind, target: target.into() };
    vec![
        app("Arcade Classics", InstalledKind::Shortcut, r"C:\ProgramData\Start Menu\Arcade Classics.lnk"),
        app("Family Photos", InstalledKind::StoreApp, "Example.FamilyPhotos_0abc!App"),
        app("Home Movies Player", InstalledKind::Shortcut, r"C:\Users\Public\Desktop\Home Movies Player.lnk"),
        app("Puzzle Time", InstalledKind::StoreApp, "Example.PuzzleTime_0abc!App"),
    ]
}

/// The password of the sample network "Upstairs".
pub const SAMPLE_PASSWORD: &str = "correct horse";

/// Made-up games, the last played first. The last one has no cover.
fn sample_games(hidden: &BTreeSet<String>) -> Vec<GameTile> {
    const NAMES: [&str; 18] = [
        "Neon Courier",
        "Moss & Stone",
        "Paper Fleet",
        "Night Ferry",
        "Orbit Garden",
        "The Long Way Up the Mountain",
        "Copper Valley",
        "Tiny Kingdoms",
        "Last Signal",
        "Harbor Lights",
        "Glass Desert",
        "Rooftop Racers",
        "Winterkeep",
        "Deep Blue Mile",
        "Clockwork Circus",
        "Fox and Lantern",
        "Star Freight",
        "Puddle Jumpers",
    ];
    let tile = |(i, name): (usize, &&str)| {
        let id = format!("@game:steam:{}", i + 1);
        GameTile {
            name: name.to_string(),
            store: GameStore::Steam,
            cover: (i + 1 < NAMES.len()).then(|| format!("sample-{i}.jpg")),
            shown: !hidden.contains(&id),
            id,
        }
    };
    NAMES.iter().enumerate().map(tile).collect()
}

fn sample_wifi() -> Vec<WifiNetwork> {
    let network =
        |ssid: &str, signal, secure, known| WifiNetwork { ssid: ssid.into(), signal, secure, known, connected: false };
    vec![
        network("Home-5G", 82, true, true),
        network("Upstairs", 55, true, false),
        network("Cafe-Guest", 30, false, false),
        network("Neighbour-2.4", 8, true, false),
    ]
}

impl OfflineLink {
    pub fn new(inbox: Inbox, text_scale: f64, reduce_motion: bool, lite: bool) -> OfflineLink {
        OfflineLink::scripted(inbox, text_scale, reduce_motion, lite, Replies::default())
    }

    /// As `new`, with answers a test scripts.
    pub fn scripted(inbox: Inbox, text_scale: f64, reduce_motion: bool, lite: bool, replies: Replies) -> OfflineLink {
        OfflineLink {
            inbox,
            sent: Vec::new(),
            heartbeat: true,
            display: (text_scale, reduce_motion, lite),
            away: None,
            in_front: false,
            keep_open: BTreeSet::new(),
            hidden_games: BTreeSet::new(),
            background: Vec::new(),
            replies,
            shell: theme::DEFAULT_SHELL.to_string(),
            skin: None,
            wifi: sample_wifi(),
            keyboard: OnScreenKeyboard::default(),
            widgets: HomeWidgets::new(),
            code_asks: launcher_core::admin::CodeAsks::default(),
            show_now_playing: false,
            ui_sounds: false,
            // Chosen already, like an install after Saturday item 1.
            screen_mode: Some(launcher_core::config::ScreenMode::SharedPc),
            buttons: InputFile::default(),
            shell_skins: BTreeMap::new(),
            shell_options: ShellOptions::new(),
            code_files: sample_code_files(),
            voice: sample_voice(),
            update: sample_update(),
            radio: sample_stations(),
        }
    }

    /// The updater as the sample daemon answers it: a check finds a sample
    /// newer version ready at once; install and go back only say so.
    fn update(&mut self, request: &UpdateRequest) {
        let version = "0.2.0".to_string();
        match request {
            UpdateRequest::Status => {}
            UpdateRequest::Check => {
                self.update.state = UpdateState::Ready { version };
                self.update.notes = Some(SAMPLE_UPDATE_NOTES.into());
            }
            UpdateRequest::Install => self.update.state = UpdateState::Installing { version },
            UpdateRequest::Rollback => {
                if let Some(previous) = self.update.previous.clone() {
                    self.update.state = UpdateState::RollingBack { version: previous };
                }
            }
            UpdateRequest::Settings { automatic } => self.update.automatic = *automatic,
        }
        self.answer(DaemonMessage::UpdateStatus { status: self.update.clone() });
    }

    /// Voice as the sample daemon answers it: the download finishes at once,
    /// and listening "hears" a sample sentence when stopped.
    fn voice(&mut self, request: &VoiceRequest) {
        let state = |state| DaemonMessage::Voice { state };
        match request {
            VoiceRequest::Status => {}
            VoiceRequest::Download => self.voice.model = ModelState::Ready,
            VoiceRequest::Settings { enabled, microphone } => {
                if let Some(on) = enabled {
                    self.voice.enabled = *on;
                }
                if let Some(id) = microphone {
                    self.voice.microphone = (!id.is_empty()).then(|| id.clone());
                    self.voice.listening_with =
                        Some(self.voice.microphone.clone().unwrap_or_else(|| {
                            self.voice.microphones.first().map(|m| m.id.clone()).unwrap_or_default()
                        }));
                }
            }
            VoiceRequest::Start => {
                let answer = if self.voice.model != ModelState::Ready {
                    VoiceState::Failed { message: "Voice needs the speech model. Download it in Settings.".into() }
                } else {
                    VoiceState::Listening { hold: false }
                };
                return self.answer(state(answer));
            }
            VoiceRequest::Stop => {
                self.answer(state(VoiceState::Recognizing));
                return self.answer(state(VoiceState::Heard { text: "Open YouTube.".into() }));
            }
            VoiceRequest::Cancel => return self.answer(state(VoiceState::Idle)),
        }
        self.answer(DaemonMessage::VoiceStatus { status: self.voice.clone() });
    }

    fn shell_settings(&self) -> DaemonMessage {
        DaemonMessage::ShellSettings { options: self.shell_options.clone(), skins: self.shell_skins.clone() }
    }

    fn code_files(&self, saved: Option<String>) -> DaemonMessage {
        DaemonMessage::ThemeCodeFiles {
            folder: SAMPLE_CODES_FOLDER.into(),
            files: self.code_files.iter().map(|(name, _)| name.clone()).collect(),
            saved,
        }
    }

    /// A shell's settings as the daemon keeps them: only what its `shell.json`
    /// offers, defaults left out.
    fn set_shell_options(&mut self, shell: &str, options: &BTreeMap<String, String>) {
        if let Some(info) = theme::find_shell(shell) {
            let kept = info.check_options(&info.resolve_options(Some(options))).unwrap_or_default();
            self.shell_options.insert(info.id, kept);
            self.shell_options = clean_shell_options(std::mem::take(&mut self.shell_options));
        }
    }

    /// A code read as the daemon's `import_code` reads it.
    fn import(&mut self, text: &str) -> Result<String, String> {
        let read = share::read_code(text).map_err(|e| e.message())?;
        let look = read.look;
        self.shell = look.skin.shell.clone();
        self.shell_skins.insert(self.shell.clone(), look.skin.clone());
        let shell = self.shell.clone();
        self.set_shell_options(&shell, &look.options);
        let mut message = format!("The theme \"{}\" is now in use.", look.skin.name);
        for note in &read.notes {
            message.push(' ');
            message.push_str(note);
        }
        self.skin = Some(look.skin);
        Ok(message)
    }

    /// `buttons`, with the daemon's rules and words, kept in memory.
    fn buttons(&mut self, request: &ButtonsRequest) {
        let before = self.buttons.clone();
        let said = match request {
            ButtonsRequest::Get => Ok(None),
            ButtonsRequest::Set { device, button, to } => self.buttons.assign(device, button, *to).map(|()| {
                let name = button.parse().map(|b| button_name(&b)).unwrap_or_default();
                Some(match to {
                    Some(a) => format!("The {name} now does {}.", action_name(*a)),
                    None => format!("The {name} now does nothing."),
                })
            }),
            ButtonsRequest::Reset { device } => {
                self.buttons.reset(device.as_deref());
                Ok(Some("The buttons work as they came again.".into()))
            }
            ButtonsRequest::VoiceMode { mode } => {
                self.buttons.voice_mode = *mode;
                Ok(None)
            }
            ButtonsRequest::HoldForHome { on } => {
                self.buttons.hold_for_home = *on;
                Ok(None)
            }
        };
        let reply = match said {
            Ok(message) => DaemonMessage::Buttons { file: self.buttons.clone(), ok: true, message },
            Err(why) => DaemonMessage::Buttons { file: before.clone(), ok: false, message: Some(why) },
        };
        self.answer(reply);
        if self.buttons.remapped_keys() != before.remapped_keys() {
            self.answer(DaemonMessage::InputMap { remapped_keys: self.buttons.remapped_keys() });
        }
    }

    fn ui_settings(&self) -> DaemonMessage {
        DaemonMessage::UiSettings {
            on_screen_keyboard: self.keyboard,
            home_widgets: self.widgets.clone(),
            code_asks: self.code_asks,
            show_now_playing: self.show_now_playing,
            ui_sounds: self.ui_sounds,
            screen_mode: self.screen_mode,
        }
    }

    fn answer(&self, message: DaemonMessage) {
        self.inbox.borrow_mut().push_back(message);
    }

    fn state(&mut self, state: SessionState) {
        self.in_front = matches!(state, SessionState::App { .. });
        self.away = match &state {
            SessionState::Launching { app_id } => Some(app_id.clone()),
            SessionState::App { app_ids } => app_ids.first().cloned(),
            _ => None,
        };
        self.answer(DaemonMessage::State { state });
    }

    fn launch(&mut self, app_id: &str) {
        if self.away.is_some() {
            self.answer(DaemonMessage::LaunchFailed {
                app_id: app_id.to_string(),
                message: "Another app is still open or starting.".into(),
            });
        } else if let Some(at) = self.background.iter().position(|a| a == app_id) {
            self.background.remove(at);
            self.state(SessionState::App { app_ids: vec![app_id.to_string()] });
        } else {
            self.state(SessionState::Launching { app_id: app_id.to_string() });
        }
    }

    /// Back home the way the daemon goes: an app kept open is hidden, any
    /// other closes.
    fn go_home(&mut self) {
        match self.away.take_if(|app| self.in_front && self.keep_open.contains(app)) {
            Some(app) => {
                self.background.push(app);
                self.state(SessionState::Home);
                self.running();
            }
            None => self.close_and_go_home(),
        }
    }

    fn running(&self) {
        let background = self.background.clone();
        self.answer(DaemonMessage::Running { app_ids: background.clone(), background });
    }

    fn close_and_go_home(&mut self) {
        if self.away.is_some() {
            self.state(SessionState::Returning);
        }
        self.state(SessionState::Home);
    }

    fn config_changed(&self, what: ConfigFile) {
        self.answer(DaemonMessage::ConfigChanged { what });
    }

    fn skin_now(&self) {
        let skin = self.skin.clone().map(Box::new);
        self.answer(DaemonMessage::Skin { shell: self.shell.clone(), skin, safe: false });
    }

    /// The sample PC's connection: the joined sample network, else its cable.
    fn network_status(&self) -> NetworkStatus {
        match self.wifi.iter().find(|n| n.connected) {
            Some(n) => NetworkStatus {
                kind: ConnectionKind::Wifi,
                internet: true,
                ssid: Some(n.ssid.clone()),
                signal: Some(n.signal),
                wifi_adapter: true,
            },
            None => NetworkStatus {
                kind: ConnectionKind::Wired,
                internet: true,
                ssid: None,
                signal: None,
                wifi_adapter: true,
            },
        }
    }

    /// `wifi {...}` as the daemon answers it (launcherd network.rs `handle`),
    /// on sample networks: a change sends the result, the new `network`
    /// status and the list; a refused join sends the result and the status.
    fn radio(&mut self, request: &RadioRequest) {
        let has = |text: &str, part: &str| text.to_lowercase().contains(&part.to_lowercase());
        let reply = match request {
            RadioRequest::Search { query, tag, .. } => {
                let mut stations: Vec<Station> = self
                    .radio
                    .iter()
                    .filter(|s| query.as_ref().is_none_or(|q| has(&s.name, q)))
                    .filter(|s| tag.as_ref().is_none_or(|t| has(&s.tags, t)))
                    .cloned()
                    .collect();
                if query.is_none() && tag.is_none() {
                    stations.sort_by_key(|s| !s.favourite);
                }
                RadioReply::Results { stations }
            }
            RadioRequest::Play { station_uuid } => match self.radio.iter().find(|s| s.station_uuid == *station_uuid) {
                Some(station) => RadioReply::State { station: Some(station.clone()), playing: true },
                None => RadioReply::Failed {
                    message: "This station is not in the list any more. Choose another one.".into(),
                },
            },
            RadioRequest::Stop => RadioReply::State { station: None, playing: false },
            RadioRequest::Favourite { station_uuid, on } => {
                for s in self.radio.iter_mut().filter(|s| s.station_uuid == *station_uuid) {
                    s.favourite = *on;
                }
                return;
            }
        };
        self.answer(DaemonMessage::Radio { reply });
    }

    fn wifi(&mut self, request: &WifiRequest) {
        let result = |ok, message: String| DaemonMessage::WifiResult { ok, message };
        match request {
            WifiRequest::Scan => {}
            WifiRequest::Connect { ssid, password } => {
                let refused = match self.wifi.iter().find(|n| n.ssid == *ssid) {
                    None => Some(sentences::wifi_out_of_reach(ssid)),
                    Some(n) if n.secure && !n.known && password.as_deref().is_none_or(str::is_empty) => {
                        Some(sentences::wifi_needs_password(ssid))
                    }
                    Some(n) if n.secure && !n.known && password.as_deref() != Some(SAMPLE_PASSWORD) => {
                        Some(sentences::wifi_wrong_password())
                    }
                    Some(_) => None,
                };
                if let Some(message) = refused {
                    self.answer(result(false, message));
                    return self.answer(DaemonMessage::Network { status: self.network_status() });
                }
                let Some(n) = self.wifi.iter_mut().find(|n| n.ssid == *ssid) else { return };
                n.known = true;
                let ssid = n.ssid.clone();
                for n in &mut self.wifi {
                    n.connected = n.ssid == ssid;
                }
                self.answer(result(true, sentences::wifi_connected(&ssid)));
            }
            WifiRequest::Forget { ssid } => {
                for n in self.wifi.iter_mut().filter(|n| n.ssid == *ssid) {
                    n.known = false;
                    n.connected = false;
                }
                self.answer(result(true, format!("This PC has forgotten {ssid}.")));
            }
            WifiRequest::Disconnect => {
                let left = self.wifi.iter().find(|n| n.connected).map(|n| n.ssid.clone());
                for n in &mut self.wifi {
                    n.connected = false;
                }
                let message = match left {
                    Some(ssid) => format!("This PC has left {ssid}."),
                    None => "This PC is not on Wi-Fi.".into(),
                };
                self.answer(result(true, message));
            }
        }
        if *request != WifiRequest::Scan {
            self.answer(DaemonMessage::Network { status: self.network_status() });
        }
        self.answer(DaemonMessage::WifiNetworks { networks: self.wifi.clone() });
    }

    /// The Games wall, with made-up games: nothing starts.
    fn games(&mut self, request: &GamesRequest) {
        match request {
            GamesRequest::List => {}
            GamesRequest::Open { id } => {
                // Home keeps every game open, as the daemon does.
                self.keep_open.insert(id.clone());
                return self.launch(id);
            }
            GamesRequest::Show { id, on: true } => _ = self.hidden_games.remove(id),
            GamesRequest::Show { id, on: false } => _ = self.hidden_games.insert(id.clone()),
        }
        let games = sample_games(&self.hidden_games);
        let store = StoreGames { store: GameStore::Steam, state: StoreState::Ready, games: games.len() as u32 };
        self.answer(DaemonMessage::Games { reply: GamesReply::List { stores: vec![store], games } });
    }

    /// `catalog {...}` as the daemon answers it (launcherd library.rs), on the
    /// built-in list with [`SAMPLE_PROGRAMS`] on this PC.
    /// Files, from the made-up folders: nothing opens and no file is read. A
    /// video is said to be in front (a test says when it ends), a song plays.
    fn files(&mut self, request: &FilesRequest) {
        let say = |reply| DaemonMessage::Files { reply };
        match request {
            FilesRequest::Open { path } if media_kind(path.as_ref()) == Some(MediaKind::Video) => {
                self.answer(say(FilesReply::Playing { path: None }));
                let app_id = VIDEO_APP.to_string();
                self.answer(DaemonMessage::State { state: SessionState::Launching { app_id } });
            }
            FilesRequest::Open { path } => self.answer(say(FilesReply::Playing { path: Some(path.clone()) })),
            FilesRequest::Stop => self.answer(say(FilesReply::Playing { path: None })),
            FilesRequest::Picture { path, .. } => {
                self.answer(say(FilesReply::Picture { path: path.clone(), file: String::new() }));
            }
            FilesRequest::MusicFolder { path } => {
                self.answer(say(FilesReply::Settings { music_folder: path.clone() }));
            }
        }
    }

    fn catalog(&mut self, request: &CatalogRequest) {
        let list = Catalog::builtin();
        let reply = match request {
            CatalogRequest::Categories => CatalogReply::Categories { categories: list.categories.clone() },
            CatalogRequest::Search { query, category } => {
                let entries: Vec<_> = list.search(query, category.as_deref()).into_iter().cloned().collect();
                let installed =
                    entries.iter().filter(|e| SAMPLE_PROGRAMS.contains(&e.id.as_str())).map(|e| e.id.clone()).collect();
                CatalogReply::Results { entries, installed }
            }
            CatalogRequest::Add { entry_id, .. } => match list.find(entry_id) {
                Some(e) if e.kind != CatalogKind::WindowsApp || SAMPLE_PROGRAMS.contains(&e.id.as_str()) => {
                    self.config_changed(ConfigFile::Apps);
                    let message = sentences::catalog_added(&e.name);
                    CatalogReply::Done { entry_id: entry_id.clone(), app_id: Some(e.id.clone()), message }
                }
                Some(e) => CatalogReply::Failed {
                    entry_id: Some(entry_id.clone()),
                    message: sentences::catalog_not_on_this_pc(&e.name),
                },
                None => CatalogReply::Failed {
                    entry_id: Some(entry_id.clone()),
                    message: "That app is not in Tenfoot's list.".into(),
                },
            },
            // The Windows app store (owner, 12 December 2026): two sample
            // packages; installing one "installs" it and adds its tile.
            CatalogRequest::Packages { query } => {
                let words = catalog::words(query);
                let packages = sample_packages()
                    .into_iter()
                    .filter(|p| words.iter().any(|w| p.name.to_lowercase().contains(w.as_str())))
                    .collect();
                CatalogReply::Packages { query: query.clone(), packages, message: None }
            }
            CatalogRequest::Install { entry_id, name, .. }
                if entry_id.starts_with("winget:") || entry_id.starts_with("msstore:") =>
            {
                let name = name.clone().unwrap_or_else(|| entry_id.clone());
                self.answer(DaemonMessage::Catalog {
                    reply: CatalogReply::Progress {
                        entry_id: entry_id.clone(),
                        stage: launcher_core::protocol::InstallStage::Installing,
                        message: format!("Installing {name}…"),
                    },
                });
                self.config_changed(ConfigFile::Apps);
                CatalogReply::Done {
                    entry_id: entry_id.clone(),
                    app_id: Some(catalog::slug(&name)),
                    message: format!("{name} is installed and on your home screen."),
                }
            }
            CatalogRequest::Install { entry_id, .. } if list.find(entry_id).is_some_and(catalog::can_install) => {
                let name = list.find(entry_id).map_or_else(String::new, |e| e.name.clone());
                self.config_changed(ConfigFile::Apps);
                CatalogReply::Done {
                    entry_id: entry_id.clone(),
                    app_id: Some(entry_id.clone()),
                    message: format!("{name} is installed and on your home screen."),
                }
            }
            CatalogRequest::Install { entry_id, .. } => CatalogReply::Failed {
                entry_id: Some(entry_id.clone()),
                message: sentences::catalog_no_installs(list.find(entry_id).map_or("This app", |e| e.name.as_str())),
            },
        };
        self.answer(DaemonMessage::Catalog { reply });
    }

    /// `theme {...}` as the daemon answers it (supervisor/requests.rs).
    fn theme(&mut self, request: &ThemeRequest) {
        // The daemon's sentence after an import (what it corrected), as a `notice`.
        let mut notice = None;
        match request {
            ThemeRequest::Save { skin } => {
                if let Err(problems) = theme::validate_skin(skin) {
                    let message = format!("This theme cannot be used: {}.", problems.join("; "));
                    return self.answer(DaemonMessage::ThemeError { message });
                }
                self.skin = Some((**skin).clone());
                self.shell_skins.insert(skin.shell.clone(), (**skin).clone());
            }
            // Offline there are no saved skins to choose from: the shell's own.
            ThemeRequest::Set { .. } | ThemeRequest::Reset => {
                self.skin = None;
                self.shell_skins.remove(&self.shell);
            }
            ThemeRequest::Shell { shell } => {
                self.shell = shell.clone();
                self.skin = self.shell_skins.get(shell).cloned();
                self.config_changed(ConfigFile::Config);
            }
            ThemeRequest::ResetShell { shell } => {
                self.shell_skins.remove(shell);
                self.shell_options.remove(shell);
                self.widgets.remove(shell);
                if *shell == self.shell {
                    self.skin = None;
                }
                self.config_changed(ConfigFile::Config);
                self.answer(self.ui_settings());
            }
            ThemeRequest::Export | ThemeRequest::ExportFile => {
                let skin = self.skin.clone().unwrap_or_else(|| theme::safe_skin(&self.shell));
                let options = self.shell_options.get(&self.shell).cloned().unwrap_or_default();
                let name = theme::slug(&skin.name);
                match share::encode_look(&SharedLook { skin, options, pack_hint: None }) {
                    Ok(code) => {
                        self.answer(DaemonMessage::ThemeCode { code: code.clone() });
                        if matches!(request, ThemeRequest::ExportFile) {
                            let file = format!("{name}.txt");
                            self.code_files.retain(|(f, _)| *f != file);
                            self.code_files.insert(0, (file.clone(), code));
                            self.answer(self.code_files(Some(file)));
                        }
                    }
                    Err(e) => self.answer(DaemonMessage::ThemeError { message: e.message() }),
                }
                return;
            }
            ThemeRequest::CodeFiles => return self.answer(self.code_files(None)),
            ThemeRequest::Import { code } => match self.import(code) {
                Ok(message) => notice = Some(message),
                Err(message) => return self.answer(DaemonMessage::ThemeError { message }),
            },
            ThemeRequest::ImportFile { file } => {
                let text = self.code_files.iter().find(|(f, _)| f == file).map(|(_, t)| t.clone());
                let Some(text) = text else {
                    let message = format!("The file \"{file}\" is not there any more.");
                    return self.answer(DaemonMessage::ThemeError { message });
                };
                match self.import(&text) {
                    Ok(message) => notice = Some(message),
                    Err(message) => return self.answer(DaemonMessage::ThemeError { message }),
                }
            }
            // Nothing on disk is read offline: the picture's name stands in.
            ThemeRequest::Wallpaper { file } => {
                let mut skin = self.skin.clone().unwrap_or_else(|| theme::safe_skin(&self.shell));
                skin.wallpaper = match file {
                    Some(file) => {
                        let path = std::path::Path::new(file);
                        let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("picture");
                        let ext = path.extension().and_then(|s| s.to_str()).unwrap_or("jpg").to_ascii_lowercase();
                        launcher_core::skin::Wallpaper {
                            reference: format!("user:{}.{ext}", theme::slug(stem)),
                            accent: launcher_core::skin::AccentMode::Auto,
                        }
                    }
                    None => theme::safe_skin(&self.shell).wallpaper,
                };
                self.shell_skins.insert(skin.shell.clone(), skin.clone());
                self.skin = Some(skin);
            }
            ThemeRequest::Lite { on } => {
                self.display.2 = *on;
                let (text_scale, reduce_motion, lite) = self.display;
                return self.answer(DaemonMessage::Display { text_scale, reduce_motion, lite });
            }
        }
        self.config_changed(ConfigFile::Skin);
        self.skin_now();
        self.answer(self.shell_settings());
        if let Some(message) = notice {
            self.answer(DaemonMessage::Notice { message });
        }
    }
}

impl DaemonLink for OfflineLink {
    fn send(&mut self, message: &UiMessage) {
        self.sent.push(message.clone());
        if let Some(answers) = self.replies.take(message) {
            for answer in answers {
                if let DaemonMessage::State { state } = answer {
                    self.state(state);
                } else {
                    self.answer(answer);
                }
            }
            return;
        }
        match message {
            UiMessage::Ready { shell, .. } => {
                self.shell = shell.clone();
                self.state(SessionState::Home);
                let (text_scale, reduce_motion, lite) = self.display;
                self.answer(DaemonMessage::Display { text_scale, reduce_motion, lite });
                self.answer(DaemonMessage::Network { status: self.network_status() });
                self.answer(self.ui_settings());
                self.answer(self.shell_settings());
                self.answer(DaemonMessage::VoiceStatus { status: self.voice.clone() });
                self.answer(DaemonMessage::UpdateStatus { status: self.update.clone() });
            }
            UiMessage::Voice(request) => self.voice(request),
            UiMessage::Update(request) => self.update(request),
            UiMessage::ShellSettings { shell, options } => {
                self.set_shell_options(shell, options);
                self.config_changed(ConfigFile::Config);
                self.answer(self.shell_settings());
            }
            UiMessage::UiSettings { on_screen_keyboard, home_widgets, code_asks, show_now_playing, ui_sounds } => {
                if let Some(keyboard) = on_screen_keyboard {
                    self.keyboard = *keyboard;
                }
                if let Some(show) = show_now_playing {
                    self.show_now_playing = *show;
                }
                if let Some(on) = ui_sounds {
                    self.ui_sounds = *on;
                }
                if let Some(asks) = code_asks {
                    self.code_asks = *asks;
                }
                if let Some(widgets) = home_widgets {
                    self.widgets.extend(widgets.clone());
                    self.widgets = clean_home_widgets(std::mem::take(&mut self.widgets));
                }
                self.config_changed(ConfigFile::Config);
                self.answer(self.ui_settings());
            }
            UiMessage::ScreenMode { mode } => {
                self.screen_mode = Some(*mode);
                self.config_changed(ConfigFile::Config);
                self.answer(self.ui_settings());
            }
            UiMessage::Launch { app_id } => self.launch(app_id),
            UiMessage::Games(request) => self.games(request),
            UiMessage::Home => self.go_home(),
            // Like the daemon: the app in front or one in the background closes.
            UiMessage::CloseApp { app_id } => {
                if self.away.as_deref() == Some(app_id.as_str()) {
                    self.close_and_go_home();
                } else if let Some(at) = self.background.iter().position(|a| a == app_id) {
                    self.background.remove(at);
                    self.running();
                } else {
                    self.answer(DaemonMessage::Notice { message: sentences::close_not_open() });
                }
            }
            UiMessage::SetAppKeepOpen { app_id, on } => {
                if *on {
                    self.keep_open.insert(app_id.clone());
                } else {
                    self.keep_open.remove(app_id);
                }
                self.config_changed(ConfigFile::Apps);
            }
            UiMessage::Running => self.running(),
            UiMessage::Display { text_scale, reduce_motion, lite } => {
                let now = &mut self.display;
                now.0 = text_scale.unwrap_or(now.0);
                now.1 = reduce_motion.unwrap_or(now.1);
                now.2 = lite.unwrap_or(now.2);
                let (text_scale, reduce_motion, lite) = self.display;
                self.answer(DaemonMessage::Display { text_scale, reduce_motion, lite });
            }
            UiMessage::Setup { id, .. } => self.answer(DaemonMessage::setup_ok(*id, &serde_json::Value::Null)),
            // Renames answer as the daemon does: refused for what the sample does not have.
            UiMessage::RenameRow { row_id, .. } if !crate::data::sample_rows().iter().any(|r| &r.id == row_id) => {
                self.answer(DaemonMessage::Notice {
                    message: format!("The row was not renamed: there is no row called {row_id}."),
                });
            }
            UiMessage::RenameApp { app_id, .. }
                if !crate::data::sample_rows().iter().flat_map(|r| &r.tiles).any(|t| &t.id == app_id) =>
            {
                self.answer(DaemonMessage::Notice {
                    message: format!("The tile was not renamed: there is no app called {app_id}."),
                });
            }
            UiMessage::SaveApp { .. }
            | UiMessage::DeleteApp { .. }
            | UiMessage::RenameApp { .. }
            | UiMessage::SetAppBrowser { .. }
            | UiMessage::SetAppBlockAds { .. } => self.config_changed(ConfigFile::Apps),
            UiMessage::RenameRow { .. } => self.config_changed(ConfigFile::Rows),
            // Like the daemon, a change to a row or tile the sample does not
            // have is refused with a notice and nothing changes.
            UiMessage::MoveRow { row_id, .. } | UiMessage::SetRowOrder { row_id, .. }
                if !crate::data::sample_rows().iter().any(|r| &r.id == row_id) =>
            {
                self.answer(DaemonMessage::Notice {
                    message: format!("The row was not changed: there is no row called {row_id}."),
                });
            }
            UiMessage::MoveApp { app_id, .. }
                if !crate::data::sample_rows().iter().flat_map(|r| &r.tiles).any(|t| &t.id == app_id) =>
            {
                self.answer(DaemonMessage::Notice {
                    message: format!("The tile was not moved: there is no tile called {app_id} on the home screen."),
                });
            }
            UiMessage::SaveRows { .. }
            | UiMessage::AddRow { .. }
            | UiMessage::RemoveRow { .. }
            | UiMessage::MoveRow { .. }
            | UiMessage::MoveApp { .. }
            | UiMessage::SetRowOrder { .. }
            | UiMessage::RecentRow { .. } => self.config_changed(ConfigFile::Rows),
            UiMessage::Theme(request) => self.theme(request),
            UiMessage::Wifi(request) => self.wifi(request),
            UiMessage::Radio(request) => self.radio(request),
            UiMessage::Buttons(request) => self.buttons(request),
            UiMessage::Catalog(request) => self.catalog(request),
            UiMessage::InstalledApps => {
                self.answer(DaemonMessage::InstalledApps { apps: sample_installed(), message: None })
            }
            UiMessage::AddApp { app, .. } => {
                let reply = match app.validate() {
                    Ok(()) => DaemonMessage::AppAdded {
                        ok: true,
                        app_id: Some(catalog::slug(&app.id)),
                        message: sentences::catalog_added(&app.name),
                    },
                    Err(p) => DaemonMessage::AppAdded {
                        ok: false,
                        app_id: None,
                        message: format!("{} was not added: {}", app.name, p.join("; ")),
                    },
                };
                if matches!(reply, DaemonMessage::AppAdded { ok: true, .. }) {
                    self.config_changed(ConfigFile::Apps);
                }
                self.answer(reply);
            }
            // A folder for a file browser, from the sample places (Themes'
            // background picture asks here, as it asks the daemon).
            UiMessage::Icons { request: launcher_core::protocol::IconsRequest::Browse { path, want } } => {
                let f = crate::core::browser::sample_folder(*want, path.as_deref());
                let reply = launcher_core::icons::requests::IconsReply::Folder {
                    path: f.path,
                    parent: f.parent,
                    entries: f.entries,
                    more: f.more,
                };
                self.answer(DaemonMessage::Icons { reply });
            }
            UiMessage::FilmPosition { path } => {
                self.answer(DaemonMessage::FilmPosition { path: path.clone(), seconds: 0 })
            }
            UiMessage::ResumeFilm { path, .. } => self.files(&FilesRequest::Open { path: path.clone() }),
            UiMessage::Files(request) => self.files(request),
            _ => {}
        }
    }

    fn set_heartbeat(&mut self, on: bool) {
        self.heartbeat = on;
    }

    fn heartbeat(&self) -> bool {
        self.heartbeat
    }

    fn sent(&self) -> Vec<UiMessage> {
        self.sent.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn link() -> (OfflineLink, Inbox, Replies) {
        let inbox: Inbox = Rc::default();
        let replies = Replies::default();
        (OfflineLink::scripted(inbox.clone(), 1.0, false, false, replies.clone()), inbox, replies)
    }

    fn states(inbox: &Inbox) -> Vec<SessionState> {
        inbox
            .borrow_mut()
            .drain(..)
            .filter_map(|m| match m {
                DaemonMessage::State { state } => Some(state),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn home_after_a_launch_goes_through_returning() {
        let (mut l, inbox, _) = link();
        l.send(&UiMessage::Home);
        assert_eq!(states(&inbox), [SessionState::Home]);
        l.send(&UiMessage::Launch { app_id: "stremio".into() });
        l.send(&UiMessage::Home);
        assert_eq!(
            states(&inbox),
            [SessionState::Launching { app_id: "stremio".into() }, SessionState::Returning, SessionState::Home]
        );
    }

    /// An app kept open is hidden by Home, comes back from its tile, and
    /// closes for good only when asked.
    #[test]
    fn an_app_kept_open_goes_to_the_background_and_back() {
        let (mut l, inbox, replies) = link();
        let app = || "stremio".to_string();
        let in_app = || DaemonMessage::State { state: SessionState::App { app_ids: vec![app()] } };
        l.send(&UiMessage::SetAppKeepOpen { app_id: app(), on: true });
        replies.push("launch", vec![in_app()]);
        l.send(&UiMessage::Launch { app_id: app() });
        inbox.borrow_mut().clear();
        l.send(&UiMessage::Home);
        assert_eq!(
            inbox.borrow_mut().drain(..).collect::<Vec<_>>(),
            [
                DaemonMessage::State { state: SessionState::Home },
                DaemonMessage::Running { app_ids: vec![app()], background: vec![app()] }
            ]
        );
        l.send(&UiMessage::Launch { app_id: app() });
        assert_eq!(inbox.borrow_mut().pop_front(), Some(in_app()), "back at once, not started");
        l.send(&UiMessage::Home);
        inbox.borrow_mut().clear();
        l.send(&UiMessage::CloseApp { app_id: app() });
        assert_eq!(inbox.borrow().back(), Some(&DaemonMessage::Running { app_ids: vec![], background: vec![] }));
    }

    #[test]
    fn theme_requests_are_answered_like_the_daemon() {
        let (mut l, inbox, _) = link();
        l.send(&UiMessage::Theme(ThemeRequest::Export));
        let code = match inbox.borrow_mut().drain(..).next_back() {
            Some(DaemonMessage::ThemeCode { code }) => code,
            other => panic!("{other:?}"),
        };
        l.send(&UiMessage::Theme(ThemeRequest::Import { code }));
        assert!(
            inbox.borrow().iter().any(|m| matches!(m, DaemonMessage::Skin { skin: Some(_), safe: false, .. })),
            "an imported code becomes the skin"
        );
        inbox.borrow_mut().clear();
        l.send(&UiMessage::Theme(ThemeRequest::Import { code: "nonsense".into() }));
        assert!(matches!(inbox.borrow().back(), Some(DaemonMessage::ThemeError { .. })));
        inbox.borrow_mut().clear();
        l.send(&UiMessage::Theme(ThemeRequest::Shell { shell: "lavender".into() }));
        assert!(
            inbox
                .borrow()
                .iter()
                .any(|m| matches!(m, DaemonMessage::Skin { shell, skin: None, .. } if shell == "lavender"))
        );
        assert!(matches!(inbox.borrow().back(), Some(DaemonMessage::ShellSettings { .. })));
    }

    #[test]
    fn wifi_is_answered_with_sample_networks() {
        let (mut l, inbox, _) = link();
        l.send(&UiMessage::Wifi(WifiRequest::Scan));
        assert!(matches!(inbox.borrow().back(), Some(DaemonMessage::WifiNetworks { networks }) if networks.len() == 4));
        inbox.borrow_mut().clear();
        let connect = |password: &str| {
            UiMessage::Wifi(WifiRequest::Connect { ssid: "Upstairs".into(), password: Some(password.into()) })
        };
        l.send(&connect("wrong"));
        assert!(matches!(inbox.borrow().front(), Some(DaemonMessage::WifiResult { ok: false, .. })));
        inbox.borrow_mut().clear();
        l.send(&connect(SAMPLE_PASSWORD));
        assert!(matches!(inbox.borrow().front(), Some(DaemonMessage::WifiResult { ok: true, .. })));
    }

    /// Review (code quality #4): the offline link answers the way the daemon does, in its words.
    #[test]
    fn renames_closes_and_wifi_are_answered_as_the_daemon_answers() {
        let (mut l, inbox, _) = link();
        let take = |inbox: &Inbox| inbox.borrow_mut().drain(..).collect::<Vec<_>>();
        l.send(&UiMessage::RenameRow { row_id: "watch".into(), title: "Films".into() });
        assert_eq!(take(&inbox), [DaemonMessage::ConfigChanged { what: ConfigFile::Rows }]);
        l.send(&UiMessage::RenameApp { app_id: "stremio".into(), name: "Films".into() });
        assert_eq!(take(&inbox), [DaemonMessage::ConfigChanged { what: ConfigFile::Apps }]);
        l.send(&UiMessage::RenameRow { row_id: "nope".into(), title: "x".into() });
        assert!(matches!(&take(&inbox)[..], [DaemonMessage::Notice { .. }]), "an unknown row is refused");

        l.send(&UiMessage::CloseApp { app_id: "stremio".into() });
        assert_eq!(take(&inbox), [DaemonMessage::Notice { message: sentences::close_not_open() }]);
        l.send(&UiMessage::Launch { app_id: "stremio".into() });
        take(&inbox);
        l.send(&UiMessage::CloseApp { app_id: "stremio".into() });
        assert_eq!(states(&inbox), [SessionState::Returning, SessionState::Home], "the app in front closes");

        l.send(&UiMessage::Wifi(WifiRequest::Connect { ssid: "Upstairs".into(), password: None }));
        assert_eq!(
            take(&inbox).first(),
            Some(&DaemonMessage::WifiResult { ok: false, message: sentences::wifi_needs_password("Upstairs") })
        );
        l.send(&UiMessage::Wifi(WifiRequest::Connect { ssid: "Far away".into(), password: None }));
        assert_eq!(
            take(&inbox).first(),
            Some(&DaemonMessage::WifiResult { ok: false, message: sentences::wifi_out_of_reach("Far away") })
        );
    }

    /// Review (code quality #4): after a Wi-Fi change the daemon sends the
    /// result, then the new `network` status, then the list (launcherd
    /// network.rs `handle`); a refused join sends the result and the status.
    #[test]
    fn wifi_changes_send_the_status_in_the_daemons_order() {
        let (mut l, inbox, _) = link();
        let kinds = |inbox: &Inbox| {
            inbox
                .borrow_mut()
                .drain(..)
                .map(|m| match m {
                    DaemonMessage::WifiResult { ok, .. } => format!("result {ok}"),
                    DaemonMessage::Network { status } => format!("network {:?} {:?}", status.kind, status.ssid),
                    DaemonMessage::WifiNetworks { .. } => "list".into(),
                    other => format!("{other:?}"),
                })
                .collect::<Vec<_>>()
        };
        let connect = |ssid: &str, password: Option<&str>| {
            UiMessage::Wifi(WifiRequest::Connect { ssid: ssid.into(), password: password.map(Into::into) })
        };
        l.send(&UiMessage::Wifi(WifiRequest::Scan));
        assert_eq!(kinds(&inbox), ["list"]);
        l.send(&connect("Upstairs", Some("wrong")));
        assert_eq!(kinds(&inbox), ["result false", "network Wired None"]);
        l.send(&connect("Upstairs", Some(SAMPLE_PASSWORD)));
        assert_eq!(kinds(&inbox), ["result true", "network Wifi Some(\"Upstairs\")", "list"]);
        l.send(&UiMessage::Wifi(WifiRequest::Disconnect));
        assert_eq!(kinds(&inbox), ["result true", "network Wired None", "list"]);
        l.send(&connect("Home-5G", None));
        assert_eq!(kinds(&inbox), ["result true", "network Wifi Some(\"Home-5G\")", "list"]);
        l.send(&UiMessage::Wifi(WifiRequest::Forget { ssid: "Home-5G".into() }));
        assert_eq!(kinds(&inbox), ["result true", "network Wired None", "list"]);
    }

    #[test]
    fn scripted_answers_replace_the_default_once() {
        let (mut l, inbox, replies) = link();
        let failed = DaemonMessage::LaunchFailed { app_id: "x".into(), message: "No.".into() };
        replies.push("launch", vec![failed.clone()]);
        l.send(&UiMessage::Launch { app_id: "x".into() });
        assert_eq!(inbox.borrow_mut().drain(..).collect::<Vec<_>>(), [failed]);
        l.send(&UiMessage::Launch { app_id: "x".into() });
        assert_eq!(states(&inbox), [SessionState::Launching { app_id: "x".into() }]);
    }
}
