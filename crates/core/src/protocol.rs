//! Messages between the UI and the daemon (plan §3.7, extended for features
//! A–D of the Phase 1 handoff, the setup wizard, and the Wave 2b features).
//! One JSON object per line; `type` names it.
//!
//! Frozen contract: `docs/contracts.md` §4. The TypeScript mirror is
//! `launcher/ui/src/core/protocol.ts`; the tests below pin the wire format.
//!
//! The icon messages' bodies live with their handler in
//! `crate::icons::requests` and are re-exported here.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::admin::CodeAsks;
use crate::apps::{AppEntry, RowsFile};
use crate::config::{HomeWidgets, OnScreenKeyboard, ScreenMode, ShellOptions, TemperatureUnit};
use crate::games::GameStore;
pub use crate::icons::requests::{IconsReply, IconsRequest};
use crate::skin::SkinV1;

/// Sent in `ready`; the daemon refuses a UI with a different number.
pub const PROTOCOL_VERSION: u32 = 1;

/// A phone that connects by itself.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PairedPhone {
    pub id: String,
    pub name: String,
}

/// "Let this phone connect by itself?": its name, and the digits it shows too.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PhoneAsk {
    pub id: u32,
    pub name: String,
    pub number: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "camelCase")]
pub enum PowerAction {
    Sleep,
    Restart,
    ShutDown,
    Close,
}

/// UI to daemon.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum UiMessage {
    Power(PowerAction),
    SleepTimer {
        minutes: Option<u32>,
    },
    HomeAfterWake {
        on: bool,
    },
    FilmPosition {
        path: String,
    },
    Backup {
        to: String,
    },
    Restore {
        from: String,
    },
    ScreenInset {
        pixels: u32,
    },
    PhoneRemote {
        on: bool,
    },
    /// The answer to `phoneAsk`.
    PhoneAnswer {
        id: u32,
        allow: bool,
    },
    /// A paired phone may no longer connect.
    PhoneForget {
        id: String,
    },
    /// Whether paired phones may connect by themselves (`phones.json`).
    PhoneByItself {
        on: bool,
    },
    /// The text field open on the TV, for the phone page (only while the phone
    /// remote is on): sent when it opens, changes or closes (`None`).
    PhoneField {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        field: Option<PhoneField>,
    },
    SleepScreenOnly {
        on: bool,
    },
    ResumeFilm {
        path: String,
        seconds: u64,
    },
    /// The UI has drawn its first frame.
    #[serde(rename_all = "camelCase")]
    Ready {
        protocol: u32,
        shell: String,
    },
    /// Every 2 s while visible (watchdog rule 6), with the worst recent frame time.
    #[serde(rename_all = "camelCase")]
    Heartbeat {
        frame_ms: f64,
    },
    #[serde(rename_all = "camelCase")]
    Launch {
        app_id: String,
    },
    /// Act as if Home was pressed.
    Home,
    /// Ask which apps are running.
    Running,
    Eject {
        drive: String,
    },
    Theme(ThemeRequest),
    /// One shell's own settings (its `shell.json` `options`; added on
    /// slint-rebuild, owner's request, 7 December 2026): replaces what is
    /// stored for `shell` (empty: the defaults). Answered by `shellSettings`.
    ShellSettings {
        shell: String,
        options: BTreeMap<String, String>,
    },
    /// Settings: write one app file (also how the per-app fullscreen mode changes).
    SaveApp {
        app: Box<AppEntry>,
    },
    #[serde(rename_all = "camelCase")]
    DeleteApp {
        app_id: String,
    },
    SaveRows {
        rows: RowsFile,
    },
    /// The tile menu: a new name for an app's tile (the daemon writes the app file).
    #[serde(rename_all = "camelCase")]
    RenameApp {
        app_id: String,
        name: String,
    },
    /// The tile menu's "Browser": which browser a website tile opens in
    /// (the daemon writes the app file; `auto` lets Tenfoot choose).
    #[serde(rename_all = "camelCase")]
    SetAppBrowser {
        app_id: String,
        browser: crate::apps::BrowserChoice,
    },
    /// The tile menu's "Block adverts": on or off for a website tile (the
    /// daemon writes the app file).
    #[serde(rename_all = "camelCase")]
    SetAppBlockAds {
        app_id: String,
        block: bool,
    },
    /// The tile menu's "Keep open when I go Home" (the daemon writes
    /// `keepOpen` in the app file).
    #[serde(rename_all = "camelCase")]
    SetAppKeepOpen {
        app_id: String,
        on: bool,
    },
    /// The tile menu: a new title for a row (the daemon writes rows.json).
    #[serde(rename_all = "camelCase")]
    RenameRow {
        row_id: String,
        title: String,
    },
    /// Rows your way: a new row at the end (its ID made from the title),
    /// holding `appId` when given (the tile menu's "A new row"), else empty.
    #[serde(rename_all = "camelCase")]
    AddRow {
        title: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        app_id: Option<String>,
    },
    /// Rows your way: remove a row; its apps go to the first row that is left.
    #[serde(rename_all = "camelCase")]
    RemoveRow {
        row_id: String,
    },
    /// Rows your way: move a row one place up (`by` -1) or down (`by` 1).
    /// `pastHidden` (from home's tile menu): step over the rows home hides
    /// (no app that loads) and move past the next row it shows.
    #[serde(rename_all = "camelCase")]
    MoveRow {
        row_id: String,
        by: i32,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        past_hidden: bool,
    },
    /// Rows your way: move a tile to `rowId` at `index` (the end when absent);
    /// within its own row this reorders it. With `by` (-1 left, 1 right) the
    /// tile moves one place along its own row instead, past the next tile
    /// that loads, resolved against the saved list (`index` is not used).
    #[serde(rename_all = "camelCase")]
    MoveApp {
        app_id: String,
        row_id: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        index: Option<usize>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        by: Option<i32>,
    },
    /// Order by use: a row in its own order or most used first (rows.json
    /// `order`; the counts are launches.json, written by the daemon).
    #[serde(rename_all = "camelCase")]
    SetRowOrder {
        row_id: String,
        order: crate::apps::RowOrder,
    },
    /// The automatic Recently used row on or off (rows.json `recentlyUsed`;
    /// its apps are launches.json's `recent`, written by the daemon).
    RecentRow {
        on: bool,
    },
    /// Feature B.
    Autolaunch(AutolaunchRequest),
    /// Feature D.
    ShellMode(ShellModeRequest),
    /// The updater (owner, 7 December 2026; "Windows updater, signed"):
    /// check, install, go back, the automatic check. Answered by `updateStatus`.
    Update(UpdateRequest),
    /// Close Tenfoot for this session (Settings > General): the window ends,
    /// the taskbar comes back, the daemon stops.
    ExitToDesktop,
    /// Step aside without quitting (Saturday list item 3): the desktop comes
    /// to the front; Home or the desktop key brings Tenfoot back.
    GoToDesktop,
    /// Shared PC or TV box (config.json `screenMode`). Answered by `uiSettings`.
    ScreenMode {
        mode: ScreenMode,
    },
    /// Feature A: the "Change icon" screen. Answered with `icons {reply}`.
    Icons {
        request: IconsRequest,
    },
    /// The setup wizard. Answered with `setupReply` carrying the same `id`.
    Setup {
        id: u64,
        request: SetupRequest,
    },
    /// Device display settings (config.json). Only the fields given change.
    #[serde(rename_all = "camelCase")]
    Display {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        text_scale: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        reduce_motion: Option<bool>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        lite: Option<bool>,
    },
    /// The weather place and unit (settings).
    Weather(WeatherRequest),
    // ----- Wave 2b (frozen interfaces; the daemon answers "not built yet") -----
    /// Close an app for real, also one kept in the background.
    #[serde(rename_all = "camelCase")]
    CloseApp {
        app_id: String,
    },
    /// Playback controls for the playing media session.
    Media(MediaRequest),
    /// Start or stop `audioLevels` (only while a visualiser is on screen).
    AudioLevels {
        on: bool,
    },
    Radio(RadioRequest),
    /// Added 16 December 2026 (the visualizer).
    Visualiser(VisualiserRequest),
    /// Files on this PC: open one, a picture for the screen, the music folder
    /// (16 December 2026). Folders are listed with `icons {action: browse}`.
    Files(FilesRequest),
    /// The games installed on this PC (16 December 2026).
    Games(GamesRequest),
    /// The app finder.
    Catalog(CatalogRequest),
    /// "Call for help": opens an issue in the maintainer's repository.
    CallForHelp {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        note: Option<String>,
    },
    // ----- Added on slint-rebuild (owner's request, 7 December 2026) -----
    /// The network screen: scan, join, forget or leave a Wi-Fi network.
    /// Answered with `wifiNetworks` (scan) and `wifiResult` (the others).
    Wifi(WifiRequest),
    /// The UI's own settings in config.json (`onScreenKeyboard`,
    /// `homeWidgets`, `codeAsks`). Only the fields given change; a shell given
    /// in `homeWidgets` replaces that shell's widgets. Answered by `uiSettings`.
    /// `codeAsks` is sent only after the code was typed (the UI's gate,
    /// `admin::Gate`).
    #[serde(rename_all = "camelCase")]
    UiSettings {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        on_screen_keyboard: Option<OnScreenKeyboard>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        home_widgets: Option<HomeWidgets>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        code_asks: Option<CodeAsks>,
        /// "Show what's playing" (config.json `showNowPlaying`; added 9 December 2026).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        show_now_playing: Option<bool>,
        /// Interface sounds (config.json `uiSounds`; added 15 December 2026).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        ui_sounds: Option<bool>,
    },
    /// The Buttons screen (`input.json`, `launcher_core::buttons`). Answered
    /// by `buttons` (and `inputMap` after a change).
    Buttons(ButtonsRequest),
    /// Show or hide the system's on-screen keyboard (`onScreenKeyboard:
    /// system`; Windows: the touch keyboard, else On-Screen Keyboard). The
    /// daemon opens it (rule 1); nothing is answered unless it fails (`notice`).
    SystemKeyboard {
        show: bool,
    },
    /// "Add an app": list the programs, shortcuts and Store apps already on
    /// this PC (read only; added on slint-rebuild). Answered by `installedApps`.
    InstalledApps,
    /// "Add an app": add a new tile. The daemon picks a free ID from
    /// `app.id` (an existing app is never overwritten) and puts the tile at
    /// the end of `rowId` (the first row when absent or unknown). Answered by
    /// `appAdded` (and `configChanged {what: apps}`).
    #[serde(rename_all = "camelCase")]
    AddApp {
        app: Box<AppEntry>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        row_id: Option<String>,
    },
    // ----- Added on slint-rebuild (voice to text, owner, 7 December 2026) -----
    /// Voice to text: listen, stop, the model download and the Voice settings.
    /// Answered by `voice` (the listening state) and `voiceStatus`.
    Voice(VoiceRequest),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "camelCase")]
pub enum ThemeRequest {
    /// Make this skin (already saved in the config folder) the active one.
    Set {
        skin: String,
    },
    Lite {
        on: bool,
    },
    /// Back to the shell's default skin.
    Reset,
    /// Save an edited skin (colour editor) and make it the active one.
    Save {
        skin: Box<SkinV1>,
    },
    /// Switch the shell; the skin goes back to that shell's own.
    Shell {
        shell: String,
    },
    /// The active skin as a theme code: answered with `themeCode`.
    Export,
    /// Import a pasted theme code and make it active.
    Import {
        code: String,
    },
    // ----- Added on slint-rebuild (owner's request, 7 December 2026) -----
    /// One shell back to how it comes: its colours, settings and widgets.
    /// Answered by `skin`, `shellSettings` and `uiSettings`.
    ResetShell {
        shell: String,
    },
    /// Export to a file in the config folder's `theme-codes`: answered by
    /// `themeCode` and `themeCodeFiles` (with `saved`).
    ExportFile,
    /// The code files in `theme-codes`: answered by `themeCodeFiles`.
    CodeFiles,
    /// Import `theme-codes/<file>` (a file name, never a path), like `import`.
    ImportFile {
        file: String,
    },
    /// The person's own picture as the background (Saturday item 10): the
    /// daemon checks it, copies it into `wallpapers/` and saves the active
    /// skin with `user:<file>` and the automatic accent. `None`: back to the
    /// look's own picture. Answered like `save`.
    Wallpaper {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        file: Option<String>,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "camelCase")]
pub enum AutolaunchRequest {
    Status,
    Enable,
    Disable,
    /// Open the Windows screen for automatic sign-in (the helper explains it first).
    OpenSignInSettings,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "camelCase")]
pub enum ShellModeRequest {
    Status,
    /// Run the self-check; shell mode can be enabled only when every item passes.
    SelfCheck,
    /// Turn shell mode on; starts the 30-second "keep these changes?" timer.
    Enable,
    /// "Keep these changes": stops the revert timer.
    Confirm,
    Disable,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "camelCase")]
pub enum WeatherRequest {
    /// Look a place up by name: answered with `weatherPlaces`.
    Search {
        name: String,
        /// ISO 3166-1 alpha-2 code to narrow the list.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        country: Option<String>,
    },
    /// Use this place (from `weatherPlaces`).
    Set {
        place: Place,
    },
    Unit {
        unit: TemperatureUnit,
    },
}

/// Daemon to UI.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum DaemonMessage {
    /// The whole text of the open text field, as typed on the phone.
    PhoneText {
        text: String,
    },
    /// The phone page opens the focused text field, or is done with it.
    PhoneKey {
        key: PhoneKey,
    },
    /// An app chosen on the phone page: open its tile, as OK on it would.
    #[serde(rename_all = "camelCase")]
    PhoneOpen {
        app_id: String,
    },
    ScreenInset {
        pixels: u32,
    },
    HomeAfterWake {
        on: bool,
    },
    SleepScreenOnly {
        on: bool,
    },
    PhoneRemote {
        url: String,
        code: String,
    },
    /// The phones that connect by themselves; `listening`: a phone can reach
    /// the page now. After `ready` and after every change.
    PhonePaired {
        on: bool,
        listening: bool,
        phones: Vec<PairedPhone>,
    },
    /// A phone asks to connect by itself; without `ask` the question is over.
    PhoneAsk {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        ask: Option<PhoneAsk>,
    },
    BackupResult {
        ok: bool,
        message: String,
    },
    FilmPosition {
        path: String,
        seconds: u64,
    },
    #[serde(rename_all = "camelCase")]
    SleepTimer {
        ends_at: Option<u64>,
    },
    State {
        state: SessionState,
    },
    /// A normalised action while the UI is in front.
    Input {
        action: Action,
    },
    Usb {
        drives: Vec<UsbDrive>,
    },
    /// `background`: apps kept open behind the launcher, the least recently
    /// used first (they are in `appIds` too).
    #[serde(rename_all = "camelCase")]
    Running {
        app_ids: Vec<String>,
        #[serde(default)]
        background: Vec<String>,
    },
    #[serde(rename_all = "camelCase")]
    AppExited {
        app_id: String,
        code: Option<i32>,
    },
    /// The app could not start or no window appeared in time. `message` is for the TV.
    #[serde(rename_all = "camelCase")]
    LaunchFailed {
        app_id: String,
        message: String,
    },
    /// A config file changed (by `launcherctl` or by hand); reload it.
    ConfigChanged {
        what: ConfigFile,
    },
    /// The skin was reset because the UI failed to start three times (T8).
    ThemeReset {
        reason: String,
    },
    Autolaunch {
        status: AutolaunchStatus,
    },
    ShellMode {
        status: ShellModeStatus,
    },
    SelfCheck {
        items: Vec<CheckItem>,
    },
    /// The hidden admin combination was pressed: ask for the 4-digit code.
    AdminMenu,
    /// Something the person asked for did not work, in plain words for the TV.
    Notice {
        message: String,
    },
    /// The keyboard keys `input.json` remaps (Windows virtual-key codes), on
    /// `ready` and after every change: the UI leaves these to the daemon.
    #[serde(rename_all = "camelCase")]
    InputMap {
        remapped_keys: Vec<u16>,
    },
    /// Feature A answers.
    Icons {
        reply: IconsReply,
    },
    /// The skin to show, on `ready` and after every theme change. `skin: null`
    /// means the shell's own default skin; `safe` is safe theme mode (T8).
    Skin {
        shell: String,
        skin: Option<Box<SkinV1>>,
        safe: bool,
    },
    /// Answer to `theme {action: export}`.
    ThemeCode {
        code: String,
    },
    /// A theme change was refused (bad code, invalid skin), in plain words.
    ThemeError {
        message: String,
    },
    /// The theme code files (added on slint-rebuild): `folder` as shown to
    /// people, `files` newest first, `saved` the file just written by `exportFile`.
    ThemeCodeFiles {
        folder: String,
        files: Vec<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        saved: Option<String>,
    },
    /// Every shell's own settings and look (added on slint-rebuild): after
    /// `ready` and after every change. `options`: config.json `shellOptions`;
    /// `skins`: the saved skin each shell comes back with (`shellSkins`).
    ShellSettings {
        options: ShellOptions,
        #[serde(default)]
        skins: BTreeMap<String, SkinV1>,
    },
    /// The device display settings, on `ready` and after every change.
    #[serde(rename_all = "camelCase")]
    Display {
        text_scale: f64,
        reduce_motion: bool,
        lite: bool,
    },
    /// Answer to `weather {action: search}`.
    WeatherPlaces {
        places: Vec<Place>,
    },
    /// Answer to `setup {id}`: `result` when `ok`, `message` otherwise.
    SetupReply {
        id: u64,
        ok: bool,
        /// Present (possibly `null`) when `ok`.
        #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "present_value")]
        result: Option<serde_json::Value>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        message: Option<String>,
    },
    SetupEvent {
        event: SetupEvent,
    },
    // ----- Wave 2b (frozen interfaces) -----
    /// The media session that is playing (or paused), `null` when none.
    NowPlaying {
        session: Option<NowPlaying>,
    },
    /// After a volume key, for the on-screen bar.
    Volume {
        /// 0–100.
        level: u8,
        muted: bool,
    },
    /// Sixteen bands, 0–255, at most 30 a second, only while the UI asked
    /// (`audioLevels {on: true}`).
    AudioLevels {
        bands: [u8; 16],
    },
    Radio {
        reply: RadioReply,
    },
    /// Added 16 December 2026 (the visualizer).
    Visualiser {
        reply: VisualiserReply,
    },
    /// The answer to `files`, and what plays from a file.
    Files {
        reply: FilesReply,
    },
    /// The answer to `games`.
    Games {
        reply: GamesReply,
    },
    Catalog {
        reply: CatalogReply,
    },
    HelpSent {
        url: String,
    },
    HelpFailed {
        message: String,
    },
    // ----- Added on slint-rebuild (owner's request, 7 December 2026) -----
    /// How the TV is connected: after `ready` and whenever it changes (at most
    /// about once a second).
    Network {
        status: NetworkStatus,
    },
    /// Answer to `wifi {action: scan}` (sent again after a join or forget),
    /// strongest first.
    WifiNetworks {
        networks: Vec<WifiNetwork>,
    },
    /// Answer to `wifi {action: connect / forget / disconnect}`, or a scan
    /// that failed: a plain sentence for the TV ("Connected to Home-5G").
    WifiResult {
        ok: bool,
        message: String,
    },
    /// The button map (`input.json`) for the Buttons screen: the answer to
    /// every `buttons` request. `ok` false and `message`: a change was refused
    /// or not saved, in plain words; `message` may also say what changed.
    Buttons {
        file: crate::buttons::InputFile,
        ok: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        message: Option<String>,
    },
    /// The UI's own settings from config.json: after `ready` and after every
    /// `uiSettings` change.
    #[serde(rename_all = "camelCase")]
    UiSettings {
        on_screen_keyboard: OnScreenKeyboard,
        home_widgets: HomeWidgets,
        /// What the settings code protects (a daemon without it: the defaults).
        #[serde(default)]
        code_asks: CodeAsks,
        /// "Show what's playing" (added 9 December 2026; absent = off).
        #[serde(default)]
        show_now_playing: bool,
        /// Interface sounds (added 15 December 2026; absent = off).
        #[serde(default)]
        ui_sounds: bool,
        /// Shared PC or TV box; `None` until someone chooses (added for 0.1.5).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        screen_mode: Option<ScreenMode>,
    },
    /// Answer to `installedApps`, sorted by name. `message`: a plain sentence
    /// when part of the list could not be read (Store apps on a Windows
    /// without them).
    InstalledApps {
        apps: Vec<InstalledApp>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        message: Option<String>,
    },
    /// Answer to `addApp`: `appId` is the tile that was added.
    #[serde(rename_all = "camelCase")]
    AppAdded {
        ok: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        app_id: Option<String>,
        message: String,
    },
    // ----- Added on slint-rebuild (voice to text, owner, 7 December 2026) -----
    /// The microphone and the recognizer: listening, working, the words heard
    /// or why not. Every change is sent; the UI shows it on every screen.
    Voice {
        state: VoiceState,
    },
    /// Voice settings and the speech model: after `ready`, after every
    /// `voice {action: status / settings}` and while the model downloads.
    VoiceStatus {
        status: VoiceStatus,
    },
    // ----- Added on slint-rebuild (the updater, owner, 7 December 2026) -----
    /// The updater: after `ready`, after every `update` request and at every
    /// change (a check, the download every 5 %, installing, going back).
    UpdateStatus {
        status: UpdateStatus,
    },
}

// ----- the updater (added on slint-rebuild, owner, 7 December 2026) ----------------

/// `update {action}` from the UI or `launcherctl update`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "camelCase")]
pub enum UpdateRequest {
    /// Just answer with `updateStatus`.
    Status,
    /// Look at the latest release; a newer one is downloaded and checked
    /// (signature, size, SHA-256) in the background, then `ready`.
    Check,
    /// Install the version that is `ready`: now if Tenfoot is at home with no
    /// app open, else as soon as it is (`waiting`). Tenfoot restarts.
    Install,
    /// "Go back to the previous version" (the one kept on this TV).
    Rollback,
    /// The automatic check, at most once a day (off by default).
    Settings { automatic: bool },
}

/// What the updater is doing (`updateStatus.state`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum UpdateState {
    /// Nothing has been checked since Tenfoot started.
    Idle,
    Checking,
    /// The latest release is not newer than this one.
    UpToDate,
    Downloading {
        version: String,
        percent: u8,
    },
    /// Downloaded and checked: `install` puts it in.
    Ready {
        version: String,
    },
    /// `install` was asked while an app was open: it runs back at home.
    Waiting {
        version: String,
    },
    /// The installer runs; Tenfoot closes and starts again.
    Installing {
        version: String,
    },
    /// Going back to `version` (asked, or after 3 failed starts).
    RollingBack {
        version: String,
    },
    /// A plain sentence ("No internet connection. Tenfoot tries again later.").
    Failed {
        message: String,
    },
}

/// `updateStatus.status`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateStatus {
    /// This Tenfoot's version (`x.y.z`).
    pub current: String,
    /// The version "Go back" would install, when one is kept on this TV.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub previous: Option<String>,
    /// The automatic daily check (config.json `updates.automatic`).
    pub automatic: bool,
    /// Unix seconds of the last check, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_check: Option<u64>,
    /// False in a build without the release key (a developer build): it
    /// cannot check signatures, so it never updates.
    pub can_update: bool,
    pub state: UpdateState,
    /// What's new in the version on offer (`ready`, `waiting`, `installing`):
    /// the signed manifest's notes as plain lines, `\n` between them
    /// (`launcher_core::changelog`). Added 11 December 2026.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
    /// This start follows an update from this version (until Tenfoot starts
    /// again): Settings, Updates offers "see what's new". Added 11 December 2026.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub updated_from: Option<String>,
}

/// A field that is there, even as `null`, is `Some` (a missing one is `None`).
fn present_value<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<serde_json::Value>, D::Error> {
    serde_json::Value::deserialize(d).map(Some)
}

impl DaemonMessage {
    /// The answer to a setup request that failed.
    pub fn setup_failed(id: u64, message: impl Into<String>) -> DaemonMessage {
        DaemonMessage::SetupReply { id, ok: false, result: None, message: Some(message.into()) }
    }

    /// The answer to a setup request that worked.
    pub fn setup_ok<T: Serialize>(id: u64, result: &T) -> DaemonMessage {
        match serde_json::to_value(result) {
            Ok(v) => DaemonMessage::SetupReply { id, ok: true, result: Some(v), message: None },
            Err(e) => DaemonMessage::setup_failed(id, format!("the answer could not be written ({e})")),
        }
    }
}

/// Plan §3.4. `Settings` and the file browser are screens inside `Home`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "name", rename_all = "camelCase")]
pub enum SessionState {
    Booting,
    Home,
    #[serde(rename_all = "camelCase")]
    Launching {
        app_id: String,
    },
    #[serde(rename_all = "camelCase")]
    App {
        app_ids: Vec<String>,
    },
    Returning,
}

/// Plan §4.6: every input device is mapped to these.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Action {
    Up,
    Down,
    Left,
    Right,
    Ok,
    Back,
    Home,
    Menu,
    /// Jump to the previous / next row (gamepad bumpers, Page Up / Page Down).
    RowPrev,
    RowNext,
    PlayPause,
    Stop,
    FastForward,
    Rewind,
    VolumeUp,
    VolumeDown,
    Mute,
    Digit0,
    Digit1,
    Digit2,
    Digit3,
    Digit4,
    Digit5,
    Digit6,
    Digit7,
    Digit8,
    Digit9,
    // ----- Added on slint-rebuild (Buttons your way, owner, 7 December 2026) -----
    /// The voice button: start (or, tapped again, stop) voice input. Nothing
    /// consumes it yet; voice input is later work.
    Voice,
    /// The voice button was let go (only with `voiceMode: hold`).
    VoiceEnd,
    // ----- Added for 0.1.5 (Saturday list item 2) -----
    /// Go to the desktop (Ctrl+Alt+D by default); pressed again, or Home,
    /// brings Tenfoot back. Works at home and from the desktop.
    Desktop,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UsbDrive {
    pub id: String,
    pub label: String,
    pub path: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ConfigFile {
    Config,
    Apps,
    Rows,
    Skin,
}

/// Feature B.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AutolaunchStatus {
    pub enabled: bool,
    pub method: AutolaunchMethod,
    /// Windows signs this account in by itself.
    pub auto_sign_in: Option<bool>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum AutolaunchMethod {
    None,
    /// Task Scheduler "at log on" task (preferred).
    ScheduledTask,
    /// HKCU Run key (fallback).
    RunKey,
}

/// Feature D.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "camelCase")]
pub enum ShellModeStatus {
    Off,
    /// Enabled; reverts unless confirmed in time.
    #[serde(rename_all = "camelCase")]
    PendingConfirm {
        seconds_left: u32,
        method: ShellMethod,
    },
    On {
        method: ShellMethod,
    },
}

/// Handoff §1: the Windows edition decides; both sit behind one interface.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ShellMethod {
    /// Per-user Winlogon `Shell` value (any edition, including Tiny10).
    WinlogonUser,
    /// Shell Launcher (Enterprise, Education, IoT editions only).
    ShellLauncher,
}

/// One line of a self-check (shell mode, `launcherctl doctor`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CheckItem {
    pub id: String,
    pub ok: bool,
    /// Plain words for the TV.
    pub message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub how_to_fix: Option<String>,
}

// ----- weather places (settings and the setup wizard) ---------------------------

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Country {
    /// ISO 3166-1 alpha-2.
    pub code: String,
    pub name: String,
}

/// One town to pick, no typing.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Place {
    pub name: String,
    /// Region or state, to tell places with the same name apart ("" if none).
    pub region: String,
    pub country: String,
    pub latitude: f64,
    pub longitude: f64,
}

// ----- the setup wizard ---------------------------------------------------------

/// What the system check looks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ComponentId {
    Webview2,
    Browser,
    StremioService,
    Mpv,
    VacuumTube,
    BackWhenTv,
    GraphicsDriver,
}

/// Which installer the daemon runs (`scripts/setup/Install-*.ps1`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum InstallChoice {
    Webview2,
    Helium,
    Brave,
    Chrome,
    StremioService,
    Mpv,
    VacuumTube,
    BackWhenTv,
}

/// A Jellyfin server: found on the network or typed in.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JellyfinServer {
    pub name: String,
    /// Base address, e.g. `http://192.168.1.20:8096` (no trailing slash).
    pub address: String,
}

/// Answer to `jellyfinCheck`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum JellyfinCheck {
    Found { ok: bool, server: JellyfinServer },
    Failed { ok: bool, message: String },
}

impl JellyfinCheck {
    pub fn found(server: JellyfinServer) -> JellyfinCheck {
        JellyfinCheck::Found { ok: true, server }
    }
    pub fn failed(message: impl Into<String>) -> JellyfinCheck {
        JellyfinCheck::Failed { ok: false, message: message.into() }
    }
}

/// One line of `Test-Components.ps1`'s answer.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ComponentStatus {
    pub id: ComponentId,
    pub present: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub download_mb: Option<u32>,
    #[serde(default)]
    pub installers: Vec<InstallChoice>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallResult {
    pub ok: bool,
    pub message: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum InputDeviceKind {
    Remote,
    Gamepad,
    Mouse,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InputDevice {
    /// `keyboard` (every keyboard-like remote), `xinput-0`..`xinput-3`, `mouse`.
    pub id: String,
    pub kind: InputDeviceKind,
    pub name: String,
}

/// A button press seen while the input test is on.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RawPress {
    pub device_id: String,
    /// Opaque to the UI, sent back in `saveInputMap`: `key:<virtual-key code>`,
    /// `hid:<page>:<usage>`, or a gamepad button (`a`, `b`, `x`, `y`, `lb`,
    /// `rb`, `ls`, `rs`, `guide`, `back`, `start`, `dpadUp` … `dpadRight`).
    pub button: String,
    /// What the button does today, or `null`.
    pub action: Option<Action>,
    /// The button was let go (added on slint-rebuild, for the voice button's
    /// hold or tap). Absent: a press.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub released: bool,
}

/// The Buttons screen's requests (`buttons {action}`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "camelCase")]
pub enum ButtonsRequest {
    /// The map as it is.
    Get,
    /// Gives `button` (a `rawPress` button text) on `device` (`keyboard`,
    /// `xinput-<n>`, or `xinput` for every controller) a new job; `to: null`
    /// switches it off. Refused when it would leave no way out
    /// (`InputFile::assign`).
    Set { device: String, button: String, to: Option<Action> },
    /// Back to how the buttons came: one device, or everything.
    Reset {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        device: Option<String>,
    },
    /// How the voice button works (hold, or tap to start and stop).
    VoiceMode { mode: crate::buttons::VoiceMode },
    /// Holding Esc (or a controller's Back) goes home: on or off.
    HoldForHome { on: bool },
}

/// `voice {action}` (added on slint-rebuild: voice to text).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "camelCase")]
pub enum VoiceRequest {
    /// Send `voiceStatus` (and look for microphones again).
    Status,
    /// Open the microphone and listen (the keyboard's microphone key, the
    /// Settings test; the voice button is the daemon's own). Listening stops
    /// by itself after a pause, or with `stop`.
    Start,
    /// Stop listening and turn what was said into words.
    Stop,
    /// Stop listening and throw the sound away.
    Cancel,
    /// Download the speech model (pinned address and hash).
    Download,
    /// Change the Voice settings: only the fields given change; `microphone`
    /// `""` goes back to picking one automatically.
    Settings {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        enabled: Option<bool>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        microphone: Option<String>,
    },
}

/// What the microphone and the recognizer are doing.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum VoiceState {
    /// The microphone is closed.
    Idle,
    /// The microphone is open (always shown on screen). `hold`: it stops when
    /// the voice button is let go; otherwise after a pause or a second press.
    Listening { hold: bool },
    /// The microphone is closed; the words are being worked out.
    Recognizing,
    /// The words heard (never empty).
    Heard { text: String },
    /// Nothing heard, no microphone, no model ...: a plain sentence.
    Failed { message: String },
}

/// The speech model on this PC.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum ModelState {
    Missing,
    Downloading { percent: u8 },
    Ready,
    Failed { message: String },
}

/// A microphone the system offers.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MicrophoneInfo {
    /// What config.json `voice.microphone` stores (the device's name).
    pub id: String,
    pub name: String,
    /// It looks like a USB microphone (a voice remote's receiver).
    #[serde(default)]
    pub usb: bool,
}

/// `voiceStatus`: the Voice settings and what this PC has.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VoiceStatus {
    pub enabled: bool,
    /// This build has a speech recognizer (`launcherd` feature `voice`).
    pub engine: bool,
    pub model: ModelState,
    /// The model's download size, for "about N MB".
    pub model_mb: u64,
    pub microphones: Vec<MicrophoneInfo>,
    /// The microphone chosen in Settings (`None`: automatic).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub microphone: Option<String>,
    /// The one that would listen now (`None`: no microphone).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub listening_with: Option<String>,
}

/// The buttons the input test checks.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TestAction {
    Up,
    Down,
    Left,
    Right,
    Ok,
    Back,
    Home,
}

impl TestAction {
    pub fn action(self) -> Action {
        match self {
            TestAction::Up => Action::Up,
            TestAction::Down => Action::Down,
            TestAction::Left => Action::Left,
            TestAction::Right => Action::Right,
            TestAction::Ok => Action::Ok,
            TestAction::Back => Action::Back,
            TestAction::Home => Action::Home,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TvAccountAction {
    Status,
    OpenSettings,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TvAccountStatus {
    pub exists: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SelfTestResult {
    pub app_id: String,
    pub ok: bool,
    /// Plain words: "Opened and came back" or what went wrong.
    pub message: String,
}

/// The wizard's requests. The result of each is in the comment.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum SetupRequest {
    /// Result: the saved progress (any JSON) or `null`.
    LoadProgress,
    /// Writes `setup.json`. Result: `null`.
    SaveProgress { progress: serde_json::Value },
    /// Stores the salted hash in config.json `adminCodeHash`. Result: `null`.
    SetAdminCode { code: String },
    /// Removes the code (`adminCodeHash` becomes null; nothing asks any more).
    /// The UI asks for the code first. Result: `null`. Added on slint-rebuild.
    ClearAdminCode,
    /// Result: `ComponentStatus[]`.
    SystemCheck,
    /// Runs the installer; `setupEvent installProgress` while it runs. Result: `InstallResult`.
    Install { installer: InstallChoice },
    /// Opens the graphics-driver help. Result: `null`.
    OpenDriverHelp,
    /// Result: `InputDevice[]`.
    InputDevices,
    /// While on, presses arrive as `setupEvent rawPress` (gamepads send nothing else). Result: `null`.
    InputTest { on: bool },
    /// Writes the changed buttons into `input.json`. Result: `null`.
    #[serde(rename_all = "camelCase")]
    SaveInputMap { device_id: String, map: BTreeMap<TestAction, String> },
    /// Result: `Country[]`.
    WeatherCountries,
    /// The larger towns of a country, or those matching `name`. Result: `Place[]`.
    WeatherPlaces {
        country: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        name: Option<String>,
    },
    /// Result: `null`.
    SetWeatherPlace { place: Place },
    /// Active shell and the owner's text size (snapped to `config::TEXT_SCALES`). Result: `null`.
    #[serde(rename_all = "camelCase")]
    SetLook { shell: String, text_scale: f64 },
    /// Result: `TvAccountStatus` (`openSettings` also opens the Windows accounts page).
    TvAccount { action: TvAccountAction },
    /// Launch, wait for the window, go Home, check the launcher is back. Result: `SelfTestResult`.
    #[serde(rename_all = "camelCase")]
    SelfTest { app_id: String },
    /// Jellyfin servers on the home network (UDP 7359 broadcast, about 2 s).
    /// Result: `JellyfinServer[]`.
    JellyfinDiscover,
    /// Checks a typed address (`<address>/System/Info/Public`). Result: `JellyfinCheck`.
    JellyfinCheck { address: String },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum InstallStage {
    Downloading,
    Checking,
    Installing,
    Done,
    Failed,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum SetupEvent {
    InstallProgress { installer: InstallChoice, stage: InstallStage, message: String },
    RawPress { press: RawPress },
    DevicesChanged { devices: Vec<InputDevice> },
}

/// A text field open on the TV, as the phone page shows it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PhoneField {
    /// Which field it is, so the page can tell one field from the next.
    pub key: String,
    pub title: String,
    /// Empty for a secret field.
    pub text: String,
    /// A password: it is typed on the TV (the page is not encrypted).
    pub secret: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PhoneKey {
    /// Open the focused text field, as OK would.
    Type,
    /// Finish typing, as Done on the on-screen keyboard.
    Done,
}

// ----- Wave 2b: media, radio, app finder ------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "camelCase")]
pub enum MediaRequest {
    PlayPause,
    Play,
    Pause,
    Next,
    Previous,
    Seek { ms: u64 },
    Stop,
}

fn is_false(b: &bool) -> bool {
    !*b
}

/// One media session (Windows media sessions, spike 0.12).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NowPlaying {
    /// The tile the session belongs to, when the daemon can tell.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub app: Option<String>,
    /// The program that plays, as Windows names it (`Spotify.exe`, `Chrome`,
    /// a Store app's ID). Added for basic now playing (9 December 2026).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub artist: Option<String>,
    /// Added for basic now playing (9 December 2026).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub album: Option<String>,
    /// The album art: a small picture the daemon wrote in
    /// `<config>/cache/now-playing/` (`art-<n>.jpg`), a new file name for each track (the
    /// old one is deleted). Absent when the app gives none. Added 9 December 2026.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub art: Option<String>,
    pub playing: bool,
    /// What the playing app allows (added 9 December 2026); absent = false.
    #[serde(default, skip_serializing_if = "is_false")]
    pub can_play_pause: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub can_next: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub can_previous: bool,
    /// Added 15 December 2026 (Blue Bar's player).
    #[serde(default, skip_serializing_if = "is_false")]
    pub can_stop: bool,
    pub can_seek: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub position_ms: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration_ms: Option<u64>,
    /// When the player last said `position_ms` (unix ms): while playing, the
    /// screen counts on from here. Absent with an older daemon, or when the
    /// player gives no time. Added 11 December 2026.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub position_at: Option<u64>,
}

/// `files {action, ...}`. Nothing here changes a file.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "camelCase")]
pub enum FilesRequest {
    /// A video opens full screen as the app [`VIDEO_APP`]; a song plays in
    /// the hidden player. Both start only from a full path on this PC.
    Open { path: String },
    /// Stops the song.
    Stop,
    /// A picture, turned the right way up and no larger than this, as a file
    /// the screen can load.
    Picture { path: String, width: u32, height: u32 },
    /// Sets `musicFolder` in config.json; without a `path` only says it.
    MusicFolder {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        path: Option<String>,
    },
}

/// The app ID of a video opened from Files, in `state`, `launchFailed` and
/// `appExited`. Not a possible ID of a tile.
pub const VIDEO_APP: &str = "@video";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum FilesReply {
    /// The song that plays; `null` when none does.
    Playing { path: Option<String> },
    /// `file` is a JPEG in Tenfoot's own cache folder.
    Picture { path: String, file: String },
    #[serde(rename_all = "camelCase")]
    Settings { music_folder: Option<String> },
    /// `path`: the file or folder it is about. `message` is a plain sentence.
    Failed { path: String, message: String },
}

/// `games {action, ...}`. Nothing here changes a store's files.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "camelCase")]
pub enum GamesRequest {
    /// Looks at every store now. A second answer follows when covers had to
    /// be made ready first.
    List,
    /// Starts a game, or brings an open one back. It is an app whose ID is
    /// the game's, and Home keeps it open.
    Open { id: String },
    /// Puts a game on the Games wall or takes it off (config.json `hiddenGames`).
    Show { id: String, on: bool },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum GamesReply {
    /// Every installed game, also the hidden ones: last played first.
    List { stores: Vec<StoreGames>, games: Vec<GameTile> },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StoreGames {
    pub store: GameStore,
    pub state: StoreState,
    /// How many of its games are installed.
    pub games: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum StoreState {
    NotInstalled,
    Ready,
    /// It is there, and its files did not read.
    Unreadable,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GameTile {
    pub id: String,
    pub name: String,
    pub store: GameStore,
    /// A JPEG in Tenfoot's own cache folder.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cover: Option<String>,
    /// On the Games wall.
    pub shown: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "camelCase")]
pub enum RadioRequest {
    Search {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        query: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        country: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        tag: Option<String>,
    },
    #[serde(rename_all = "camelCase")]
    Play {
        station_uuid: String,
    },
    Stop,
    #[serde(rename_all = "camelCase")]
    Favourite {
        station_uuid: String,
        on: bool,
    },
}

/// A Radio Browser station (api.radio-browser.info). camelCase on our wire;
/// the aliases read the API's own field names.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Station {
    #[serde(alias = "stationuuid")]
    pub station_uuid: String,
    pub name: String,
    #[serde(alias = "url_resolved")]
    pub url_resolved: String,
    #[serde(default)]
    pub favicon: String,
    #[serde(default)]
    pub country: String,
    /// Comma-separated, as the API gives them.
    #[serde(default)]
    pub tags: String,
    #[serde(default)]
    pub favourite: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum RadioReply {
    Results {
        stations: Vec<Station>,
    },
    /// What is playing now (`station: null` when stopped).
    State {
        station: Option<Station>,
        playing: bool,
    },
    Failed {
        message: String,
    },
}

/// The visualizer (16 December 2026): the daemon listens to what the PC plays
/// only between `listen {on: true}` and `{on: false}`, and keeps none of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "camelCase")]
pub enum VisualiserRequest {
    Listen { on: bool },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum VisualiserReply {
    /// About 30 a second while listening.
    Levels { levels: MusicLevels },
    /// The sound cannot be heard: the picture moves by itself.
    Failed { message: String },
}

/// `launcher_core::levels::Levels` on the wire: each from 0 to 255.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MusicLevels {
    /// From bass to treble.
    pub bands: [u8; 32],
    pub bass: u8,
    pub mid: u8,
    pub high: u8,
    /// 255 on a beat, then fading.
    pub beat: u8,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "camelCase")]
pub enum CatalogRequest {
    Categories,
    Search {
        query: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        category: Option<String>,
    },
    /// Add a website entry (or an installed app) as a tile in this row.
    #[serde(rename_all = "camelCase")]
    Add {
        entry_id: String,
        row_id: String,
    },
    /// Download and install a Windows app entry (checked first). A package
    /// from the Windows app store (`winget:<id>` or `msstore:<id>`, from a
    /// `packages` answer) is installed with winget and added as a tile in
    /// `rowId` (the first row when absent); `name` is the package's name as
    /// listed, to find its new shortcut afterwards.
    #[serde(rename_all = "camelCase")]
    Install {
        entry_id: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        row_id: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        name: Option<String>,
    },
    /// Search the Windows app store (winget's own `winget` source and the
    /// Microsoft Store's `msstore`): answered with `packages`.
    Packages {
        query: String,
    },
}

/// Where a Windows app store package comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PackageSource {
    /// winget's own community source.
    Winget,
    /// The Microsoft Store.
    Msstore,
}

impl PackageSource {
    /// The source's name on winget's command line and in entry IDs.
    pub fn name(self) -> &'static str {
        match self {
            PackageSource::Winget => "winget",
            PackageSource::Msstore => "msstore",
        }
    }
}

/// One package found in the Windows app store (`catalog packages`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Package {
    pub name: String,
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    pub source: PackageSource,
}

impl Package {
    /// The `entryId` that installs it (`winget:VideoLAN.VLC`).
    pub fn entry_id(&self) -> String {
        format!("{}:{}", self.source.name(), self.id)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CatalogKind {
    Website,
    WindowsApp,
    /// One of Tenfoot's own screens (`files`).
    BuiltIn,
}

/// How a download is checked before it runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CatalogCheck {
    /// Authenticode signature.
    Signed,
    /// The SHA-256 GitHub publishes, over HTTPS from an allow-listed host.
    Sha256,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GithubRelease {
    /// `owner/name`.
    pub repo: String,
    /// Glob for the release asset, e.g. `*-Setup.exe`.
    pub asset_pattern: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tag_prefix: Option<String>,
}

/// One app-finder entry.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogEntry {
    pub id: String,
    pub name: String,
    pub kind: CatalogKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    /// winget package ID.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub winget: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub github: Option<GithubRelease>,
    #[serde(default)]
    pub checks: Vec<CatalogCheck>,
    /// Works with a remote alone.
    pub remote_friendly: bool,
    /// Needs an account.
    pub sign_in: bool,
    /// Where it works (ISO country codes), `null` for everywhere.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub region: Option<String>,
    /// One plain sentence.
    pub about: String,
    pub category: String,
    // ----- added on slint-rebuild (the app library) -----
    /// Windows apps: where the program usually is, with `%VARIABLE%`s
    /// (`%LOCALAPPDATA%\Programs\X\X.exe`); the first that exists is used.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub paths: Vec<String>,
    /// Windows apps: the program's options (`-bigpicture`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub args: Vec<String>,
    /// A Store app's application user model ID, when the app comes from the Store.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub store_app: Option<String>,
    /// How the daemon makes it fill the screen (default `auto`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fullscreen: Option<crate::apps::FullscreenMode>,
    /// More words search finds it by.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub keywords: Vec<String>,
    /// A website that refuses to play with an ad blocker (Pluto TV's
    /// "Error Code 3304"): its tile opens without blocking unless the
    /// person turns "Block adverts" on.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub refuses_ad_blockers: bool,
}

/// What kind of thing an installed app is (`installedApps`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum InstalledKind {
    /// A `.lnk` or `.url` in the Start menu or on the desktop.
    Shortcut,
    /// A Store (UWP) app.
    StoreApp,
}

/// One app already on this PC (`installedApps`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstalledApp {
    pub name: String,
    pub kind: InstalledKind,
    /// The shortcut's full path, or the Store app's application user model ID.
    pub target: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum CatalogReply {
    Categories {
        categories: Vec<String>,
    },
    Results {
        entries: Vec<CatalogEntry>,
        /// The entries (of `entries`) found on this PC, so they can be added
        /// now (added on slint-rebuild; websites are always ready).
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        installed: Vec<String>,
    },
    #[serde(rename_all = "camelCase")]
    Progress {
        entry_id: String,
        stage: InstallStage,
        message: String,
    },
    /// `appId`: the tile that was added, if any.
    #[serde(rename_all = "camelCase")]
    Done {
        entry_id: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        app_id: Option<String>,
        message: String,
    },
    #[serde(rename_all = "camelCase")]
    Failed {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        entry_id: Option<String>,
        message: String,
    },
    /// The answer to `packages`: what the Windows app store has for `query`;
    /// `message` says plainly why it could not be searched (no winget).
    Packages {
        query: String,
        packages: Vec<Package>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        message: Option<String>,
    },
}

// ----- network (added on slint-rebuild, owner's request) --------------------------

/// How the TV reaches the network.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ConnectionKind {
    Wired,
    Wifi,
    /// Not connected.
    #[default]
    None,
}

/// The `network` message and `DaemonStatus.network`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NetworkStatus {
    pub kind: ConnectionKind,
    /// Windows can reach the internet (not only the home network).
    pub internet: bool,
    /// The Wi-Fi network's name, when `kind` is `wifi`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ssid: Option<String>,
    /// 0–100, when `kind` is `wifi`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub signal: Option<u8>,
    /// This computer has a Wi-Fi adapter the launcher can use (false also
    /// when the Windows WLAN service is missing).
    #[serde(default)]
    pub wifi_adapter: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "camelCase")]
pub enum WifiRequest {
    /// Look for networks (a few seconds): answered with `wifiNetworks`.
    Scan,
    /// Join a network; `password` for a secured network the TV does not know yet.
    Connect {
        ssid: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        password: Option<String>,
    },
    /// Forget a known network (and its saved password).
    Forget { ssid: String },
    /// Leave the Wi-Fi network the TV is on.
    Disconnect,
}

/// One Wi-Fi network in reach.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WifiNetwork {
    pub ssid: String,
    /// 0–100.
    pub signal: u8,
    /// Needs a password.
    pub secure: bool,
    /// Windows remembers it (joins without asking for the password).
    pub known: bool,
    pub connected: bool,
}

/// Signal 0–100 as 0–4 bars (the icons and the list).
pub fn signal_bars(signal: u8) -> u8 {
    match signal {
        0..=9 => 0,
        10..=34 => 1,
        35..=59 => 2,
        60..=79 => 3,
        _ => 4,
    }
}

// ----- launcherctl ----------------------------------------------------------------

/// `launcherctl` to the running daemon, on its own pipe. Plan §9.6: the
/// automated acceptance tests need to inject input, read the state and the
/// foreground window, and start an app.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum CtlRequest {
    Status,
    Inject {
        action: Action,
    },
    #[serde(rename_all = "camelCase")]
    Launch {
        app_id: String,
    },
    /// Re-read a config file that `launcherctl` changed.
    Reload {
        what: ConfigFile,
    },
    Autolaunch(AutolaunchRequest),
    ShellMode(ShellModeRequest),
    /// HDMI-CEC through a USB adapter (Wave 2b).
    Cec(CecRequest),
    /// The updater (added on slint-rebuild): answered at once with `ok`, a
    /// sentence and `update` (the status; `launcherctl update check` asks
    /// `status` again until the check is over).
    Update(UpdateRequest),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "camelCase")]
pub enum CecRequest {
    Status,
    /// Turn the TV on and switch it to this input.
    On,
    Standby,
}

/// The daemon's answer to every [`CtlRequest`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CtlResponse {
    pub ok: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<DaemonStatus>,
    /// The answer to `update` (added on slint-rebuild).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub update: Option<UpdateStatus>,
}

/// What `launcherctl status` prints and the verification tool reads.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DaemonStatus {
    pub state: SessionState,
    /// Process name and title of the foreground window.
    pub foreground: Option<String>,
    pub running: Vec<String>,
    /// Apps kept open behind the launcher, the least recently used first.
    #[serde(default)]
    pub background: Vec<String>,
    pub ui_failures: u32,
    pub safe_theme: bool,
    pub autolaunch: AutolaunchStatus,
    pub shell_mode: ShellModeStatus,
    /// Added on slint-rebuild (owner's request): how the TV is connected.
    #[serde(default)]
    pub network: NetworkStatus,
}

/// Named pipes (Windows). Linux uses sockets of the same last name in the
/// runtime directory ([`socket_path`]).
pub const UI_PIPE: &str = r"\\.\pipe\tv-launcher-ui";
pub const CTL_PIPE: &str = r"\\.\pipe\tv-launcher-ctl";

/// The Unix socket that stands for a pipe name: `/run/user/<id>/tenfoot/tv-launcher-ui`.
/// `None` without `XDG_RUNTIME_DIR`: the one folder the system keeps private
/// to this user, so there is no fallback to a shared folder such as `/tmp`.
pub fn socket_path(pipe: &str) -> Option<std::path::PathBuf> {
    socket_in(std::env::var_os("XDG_RUNTIME_DIR")?.into(), pipe)
}

fn socket_in(runtime_dir: std::path::PathBuf, pipe: &str) -> Option<std::path::PathBuf> {
    let name = pipe.rsplit('\\').next()?;
    runtime_dir.is_absolute().then(|| runtime_dir.join("tenfoot").join(name))
}
/// Longest line either side accepts.
pub const MAX_LINE_BYTES: usize = 1 << 20;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pipe_name_becomes_a_socket_in_the_private_runtime_folder() {
        let run = std::env::temp_dir();
        assert_eq!(socket_in(run.clone(), UI_PIPE), Some(run.join("tenfoot").join("tv-launcher-ui")));
        assert_eq!(socket_in(run.clone(), CTL_PIPE), Some(run.join("tenfoot").join("tv-launcher-ctl")));
        assert_eq!(socket_in("relative".into(), UI_PIPE), None);
    }

    #[test]
    fn ctl_wire_format() {
        let req = CtlRequest::Inject { action: Action::Home };
        assert_eq!(serde_json::to_string(&req).unwrap(), r#"{"type":"inject","action":"home"}"#);
        let req = CtlRequest::Cec(CecRequest::Standby);
        assert_eq!(serde_json::to_string(&req).unwrap(), r#"{"type":"cec","action":"standby"}"#);
        let req = CtlRequest::Reload { what: ConfigFile::Skin };
        assert_eq!(serde_json::to_string(&req).unwrap(), r#"{"type":"reload","what":"skin"}"#);
    }

    fn wire<T: Serialize>(m: &T) -> String {
        serde_json::to_string(m).unwrap()
    }

    fn ui_cases(cases: Vec<(UiMessage, &str)>) {
        for (msg, json) in cases {
            assert_eq!(wire(&msg), json);
            assert_eq!(serde_json::from_str::<UiMessage>(json).unwrap(), msg, "{json}");
        }
    }

    fn daemon_cases(cases: Vec<(DaemonMessage, &str)>) {
        for (msg, json) in cases {
            assert_eq!(wire(&msg), json);
            assert_eq!(serde_json::from_str::<DaemonMessage>(json).unwrap(), msg, "{json}");
        }
    }

    /// The exact wire format. Changing one of these lines breaks the TypeScript side.
    #[test]
    fn wire_format_is_frozen() {
        ui_cases(vec![
            (
                UiMessage::Ready { protocol: 1, shell: "living-room".into() },
                r#"{"type":"ready","protocol":1,"shell":"living-room"}"#,
            ),
            (UiMessage::Heartbeat { frame_ms: 16.5 }, r#"{"type":"heartbeat","frameMs":16.5}"#),
            (UiMessage::Launch { app_id: "youtube".into() }, r#"{"type":"launch","appId":"youtube"}"#),
            (UiMessage::Home, r#"{"type":"home"}"#),
            (UiMessage::Theme(ThemeRequest::Lite { on: true }), r#"{"type":"theme","action":"lite","on":true}"#),
            (
                UiMessage::Autolaunch(AutolaunchRequest::OpenSignInSettings),
                r#"{"type":"autolaunch","action":"openSignInSettings"}"#,
            ),
            (UiMessage::ShellMode(ShellModeRequest::Confirm), r#"{"type":"shellMode","action":"confirm"}"#),
        ]);

        daemon_cases(vec![
            (
                DaemonMessage::State { state: SessionState::Launching { app_id: "youtube".into() } },
                r#"{"type":"state","state":{"name":"launching","appId":"youtube"}}"#,
            ),
            (DaemonMessage::Input { action: Action::PlayPause }, r#"{"type":"input","action":"playPause"}"#),
            (
                DaemonMessage::ShellMode {
                    status: ShellModeStatus::PendingConfirm { seconds_left: 30, method: ShellMethod::WinlogonUser },
                },
                r#"{"type":"shellMode","status":{"state":"pendingConfirm","secondsLeft":30,"method":"winlogonUser"}}"#,
            ),
            (
                DaemonMessage::Autolaunch {
                    status: AutolaunchStatus {
                        enabled: true,
                        method: AutolaunchMethod::ScheduledTask,
                        auto_sign_in: None,
                    },
                },
                r#"{"type":"autolaunch","status":{"enabled":true,"method":"scheduledTask","autoSignIn":null}}"#,
            ),
            (DaemonMessage::AdminMenu, r#"{"type":"adminMenu"}"#),
            (
                DaemonMessage::Running { app_ids: vec!["a".into()], background: vec!["b".into()] },
                r#"{"type":"running","appIds":["a"],"background":["b"]}"#,
            ),
            (DaemonMessage::Notice { message: "No.".into() }, r#"{"type":"notice","message":"No."}"#),
            (
                DaemonMessage::InputMap { remapped_keys: vec![166, 13] },
                r#"{"type":"inputMap","remappedKeys":[166,13]}"#,
            ),
        ]);
        // An older daemon's `running` without `background` still reads.
        let old: DaemonMessage = serde_json::from_str(r#"{"type":"running","appIds":[]}"#).unwrap();
        assert_eq!(old, DaemonMessage::Running { app_ids: vec![], background: vec![] });
    }

    #[test]
    fn icons_wire_format() {
        ui_cases(vec![
            (
                UiMessage::Icons { request: IconsRequest::Reset { app_id: "news".into() } },
                r#"{"type":"icons","request":{"action":"reset","appId":"news"}}"#,
            ),
            (
                UiMessage::Icons { request: IconsRequest::Refresh { app_id: None } },
                r#"{"type":"icons","request":{"action":"refresh","appId":null}}"#,
            ),
        ]);
        daemon_cases(vec![(
            DaemonMessage::Icons { reply: IconsReply::Done { app_id: Some("news".into()), message: "Saved.".into() } },
            r#"{"type":"icons","reply":{"kind":"done","appId":"news","message":"Saved."}}"#,
        )]);
        // The UI may leave optional fields out.
        let m: UiMessage = serde_json::from_str(r#"{"type":"icons","request":{"action":"refresh"}}"#).unwrap();
        assert_eq!(m, UiMessage::Icons { request: IconsRequest::Refresh { app_id: None } });
    }

    #[test]
    fn theme_and_display_wire_format() {
        ui_cases(vec![
            (
                UiMessage::Theme(ThemeRequest::Shell { shell: "big-and-clear".into() }),
                r#"{"type":"theme","action":"shell","shell":"big-and-clear"}"#,
            ),
            (UiMessage::Theme(ThemeRequest::Export), r#"{"type":"theme","action":"export"}"#),
            (UiMessage::Theme(ThemeRequest::ExportFile), r#"{"type":"theme","action":"exportFile"}"#),
            (UiMessage::Theme(ThemeRequest::CodeFiles), r#"{"type":"theme","action":"codeFiles"}"#),
            (
                UiMessage::Theme(ThemeRequest::ImportFile { file: "a.txt".into() }),
                r#"{"type":"theme","action":"importFile","file":"a.txt"}"#,
            ),
            (
                UiMessage::Theme(ThemeRequest::ResetShell { shell: "lavender".into() }),
                r#"{"type":"theme","action":"resetShell","shell":"lavender"}"#,
            ),
            (
                UiMessage::Theme(ThemeRequest::Wallpaper { file: Some(r"E:\Holiday\beach.jpg".into()) }),
                r#"{"type":"theme","action":"wallpaper","file":"E:\\Holiday\\beach.jpg"}"#,
            ),
            (UiMessage::Theme(ThemeRequest::Wallpaper { file: None }), r#"{"type":"theme","action":"wallpaper"}"#),
            (
                UiMessage::ShellSettings {
                    shell: "lavender".into(),
                    options: BTreeMap::from([("name".into(), "on".into())]),
                },
                r#"{"type":"shellSettings","shell":"lavender","options":{"name":"on"}}"#,
            ),
            (
                UiMessage::Theme(ThemeRequest::Import { code: "TVL1-x-0".into() }),
                r#"{"type":"theme","action":"import","code":"TVL1-x-0"}"#,
            ),
            (
                UiMessage::Display { text_scale: Some(1.25), reduce_motion: None, lite: None },
                r#"{"type":"display","textScale":1.25}"#,
            ),
            (
                UiMessage::Weather(WeatherRequest::Search { name: "Paris".into(), country: Some("FR".into()) }),
                r#"{"type":"weather","action":"search","name":"Paris","country":"FR"}"#,
            ),
            (
                UiMessage::Weather(WeatherRequest::Unit { unit: TemperatureUnit::Celsius }),
                r#"{"type":"weather","action":"unit","unit":"celsius"}"#,
            ),
        ]);
        daemon_cases(vec![
            (
                DaemonMessage::Skin { shell: "living-room".into(), skin: None, safe: true },
                r#"{"type":"skin","shell":"living-room","skin":null,"safe":true}"#,
            ),
            (DaemonMessage::ThemeCode { code: "TVL1-a-b".into() }, r#"{"type":"themeCode","code":"TVL1-a-b"}"#),
            (DaemonMessage::ThemeError { message: "No.".into() }, r#"{"type":"themeError","message":"No."}"#),
            (
                DaemonMessage::ThemeCodeFiles { folder: "C:\\x".into(), files: vec!["a.txt".into()], saved: None },
                r#"{"type":"themeCodeFiles","folder":"C:\\x","files":["a.txt"]}"#,
            ),
            (
                DaemonMessage::ShellSettings {
                    options: ShellOptions::from([("lavender".into(), BTreeMap::from([("name".into(), "on".into())]))]),
                    skins: BTreeMap::new(),
                },
                r#"{"type":"shellSettings","options":{"lavender":{"name":"on"}},"skins":{}}"#,
            ),
            (
                DaemonMessage::Display { text_scale: 1.5, reduce_motion: false, lite: true },
                r#"{"type":"display","textScale":1.5,"reduceMotion":false,"lite":true}"#,
            ),
            (
                DaemonMessage::WeatherPlaces {
                    places: vec![Place {
                        name: "Lyon".into(),
                        region: "Auvergne-Rhône-Alpes".into(),
                        country: "France".into(),
                        latitude: 45.75,
                        longitude: 4.85,
                    }],
                },
                r#"{"type":"weatherPlaces","places":[{"name":"Lyon","region":"Auvergne-Rhône-Alpes","country":"France","latitude":45.75,"longitude":4.85}]}"#,
            ),
        ]);
        let save = r##"{"type":"theme","action":"save","skin":{"version":1}}"##;
        assert!(serde_json::from_str::<UiMessage>(save).is_err(), "a half skin is refused at the door");
    }

    #[test]
    fn setup_wire_format() {
        ui_cases(vec![
            (
                UiMessage::Setup { id: 7, request: SetupRequest::Install { installer: InstallChoice::Brave } },
                r#"{"type":"setup","id":7,"request":{"kind":"install","installer":"brave"}}"#,
            ),
            (
                UiMessage::Setup { id: 1, request: SetupRequest::LoadProgress },
                r#"{"type":"setup","id":1,"request":{"kind":"loadProgress"}}"#,
            ),
            (
                UiMessage::Setup {
                    id: 2,
                    request: SetupRequest::SaveInputMap {
                        device_id: "xinput-0".into(),
                        map: [(TestAction::Ok, "a".to_string())].into_iter().collect(),
                    },
                },
                r#"{"type":"setup","id":2,"request":{"kind":"saveInputMap","deviceId":"xinput-0","map":{"ok":"a"}}}"#,
            ),
            (
                UiMessage::Setup { id: 3, request: SetupRequest::SetLook { shell: "x".into(), text_scale: 1.25 } },
                r#"{"type":"setup","id":3,"request":{"kind":"setLook","shell":"x","textScale":1.25}}"#,
            ),
            (
                UiMessage::Setup { id: 4, request: SetupRequest::TvAccount { action: TvAccountAction::OpenSettings } },
                r#"{"type":"setup","id":4,"request":{"kind":"tvAccount","action":"openSettings"}}"#,
            ),
            (
                UiMessage::Setup { id: 5, request: SetupRequest::SelfTest { app_id: "news".into() } },
                r#"{"type":"setup","id":5,"request":{"kind":"selfTest","appId":"news"}}"#,
            ),
        ]);
        daemon_cases(vec![
            (DaemonMessage::setup_ok(7, &()), r#"{"type":"setupReply","id":7,"ok":true,"result":null}"#),
            (DaemonMessage::setup_failed(7, "No."), r#"{"type":"setupReply","id":7,"ok":false,"message":"No."}"#),
            (
                DaemonMessage::SetupEvent {
                    event: SetupEvent::InstallProgress {
                        installer: InstallChoice::StremioService,
                        stage: InstallStage::Downloading,
                        message: "".into(),
                    },
                },
                r#"{"type":"setupEvent","event":{"kind":"installProgress","installer":"stremioService","stage":"downloading","message":""}}"#,
            ),
            (
                DaemonMessage::SetupEvent {
                    event: SetupEvent::RawPress {
                        press: RawPress {
                            device_id: "keyboard".into(),
                            button: "key:38".into(),
                            action: Some(Action::Up),
                            released: false,
                        },
                    },
                },
                r#"{"type":"setupEvent","event":{"kind":"rawPress","press":{"deviceId":"keyboard","button":"key:38","action":"up"}}}"#,
            ),
        ]);
        ui_cases(vec![
            (
                UiMessage::Setup { id: 8, request: SetupRequest::JellyfinDiscover },
                r#"{"type":"setup","id":8,"request":{"kind":"jellyfinDiscover"}}"#,
            ),
            (
                UiMessage::Setup { id: 9, request: SetupRequest::JellyfinCheck { address: "http://h:8096".into() } },
                r#"{"type":"setup","id":9,"request":{"kind":"jellyfinCheck","address":"http://h:8096"}}"#,
            ),
            (
                UiMessage::Setup { id: 10, request: SetupRequest::Install { installer: InstallChoice::BackWhenTv } },
                r#"{"type":"setup","id":10,"request":{"kind":"install","installer":"backWhenTv"}}"#,
            ),
        ]);
        let server = JellyfinServer { name: "Den".into(), address: "http://h:8096".into() };
        assert_eq!(
            wire(&JellyfinCheck::found(server.clone())),
            r#"{"ok":true,"server":{"name":"Den","address":"http://h:8096"}}"#
        );
        assert_eq!(wire(&JellyfinCheck::failed("No.")), r#"{"ok":false,"message":"No."}"#);
        let status: Vec<ComponentStatus> = serde_json::from_str(
            r#"[{"id":"webview2","present":true,"installers":["webview2"],"detail":"WebView2 131"},
                {"id":"vacuumTube","present":false,"installers":["vacuumTube"],"downloadMb":241}]"#,
        )
        .unwrap();
        assert_eq!(status[1].download_mb, Some(241));
    }

    #[test]
    fn wave_2b_wire_format() {
        ui_cases(vec![
            (UiMessage::CloseApp { app_id: "vt".into() }, r#"{"type":"closeApp","appId":"vt"}"#),
            (
                UiMessage::SetAppKeepOpen { app_id: "vt".into(), on: true },
                r#"{"type":"setAppKeepOpen","appId":"vt","on":true}"#,
            ),
            (UiMessage::Media(MediaRequest::Seek { ms: 5000 }), r#"{"type":"media","action":"seek","ms":5000}"#),
            (UiMessage::Media(MediaRequest::PlayPause), r#"{"type":"media","action":"playPause"}"#),
            (UiMessage::AudioLevels { on: true }, r#"{"type":"audioLevels","on":true}"#),
            (
                UiMessage::Radio(RadioRequest::Search { query: None, country: Some("GB".into()), tag: None }),
                r#"{"type":"radio","action":"search","country":"GB"}"#,
            ),
            (
                UiMessage::Files(FilesRequest::Open { path: "E:\\a.mkv".into() }),
                r#"{"type":"files","action":"open","path":"E:\\a.mkv"}"#,
            ),
            (UiMessage::Files(FilesRequest::Stop), r#"{"type":"files","action":"stop"}"#),
            (UiMessage::Games(GamesRequest::List), r#"{"type":"games","action":"list"}"#),
            (
                UiMessage::Games(GamesRequest::Show { id: "@game:steam:1".into(), on: false }),
                r#"{"type":"games","action":"show","id":"@game:steam:1","on":false}"#,
            ),
            (
                UiMessage::Files(FilesRequest::Picture { path: "p".into(), width: 1920, height: 1080 }),
                r#"{"type":"files","action":"picture","path":"p","width":1920,"height":1080}"#,
            ),
            (UiMessage::Files(FilesRequest::MusicFolder { path: None }), r#"{"type":"files","action":"musicFolder"}"#),
            (
                UiMessage::Radio(RadioRequest::Favourite { station_uuid: "u".into(), on: true }),
                r#"{"type":"radio","action":"favourite","stationUuid":"u","on":true}"#,
            ),
            (
                UiMessage::Visualiser(VisualiserRequest::Listen { on: true }),
                r#"{"type":"visualiser","action":"listen","on":true}"#,
            ),
            (
                UiMessage::Catalog(CatalogRequest::Add { entry_id: "e".into(), row_id: "watch".into() }),
                r#"{"type":"catalog","action":"add","entryId":"e","rowId":"watch"}"#,
            ),
            // App search and install from the TV (12 December 2026).
            (
                UiMessage::Catalog(CatalogRequest::Packages { query: "vlc".into() }),
                r#"{"type":"catalog","action":"packages","query":"vlc"}"#,
            ),
            (
                UiMessage::Catalog(CatalogRequest::Install {
                    entry_id: "winget:VideoLAN.VLC".into(),
                    row_id: Some("watch".into()),
                    name: Some("VLC media player".into()),
                }),
                r#"{"type":"catalog","action":"install","entryId":"winget:VideoLAN.VLC","rowId":"watch","name":"VLC media player"}"#,
            ),
            (UiMessage::CallForHelp { note: None }, r#"{"type":"callForHelp"}"#),
        ]);
        daemon_cases(vec![
            (DaemonMessage::NowPlaying { session: None }, r#"{"type":"nowPlaying","session":null}"#),
            (
                DaemonMessage::NowPlaying {
                    session: Some(NowPlaying {
                        app: Some("vt".into()),
                        title: Some("T".into()),
                        artist: None,
                        playing: true,
                        can_seek: true,
                        position_ms: Some(1),
                        duration_ms: None,
                        ..NowPlaying::default()
                    }),
                },
                r#"{"type":"nowPlaying","session":{"app":"vt","title":"T","playing":true,"canSeek":true,"positionMs":1}}"#,
            ),
            // Basic now playing (9 December 2026): the source, album, art and buttons.
            (
                DaemonMessage::NowPlaying {
                    session: Some(NowPlaying {
                        source: Some("Spotify.exe".into()),
                        title: Some("Song".into()),
                        artist: Some("Band".into()),
                        album: Some("Album".into()),
                        art: Some(r"C:\cfg\cache\now-playing\art-1.jpg".into()),
                        playing: false,
                        can_play_pause: true,
                        can_next: true,
                        ..NowPlaying::default()
                    }),
                },
                r#"{"type":"nowPlaying","session":{"source":"Spotify.exe","title":"Song","artist":"Band","album":"Album","art":"C:\\cfg\\cache\\now-playing\\art-1.jpg","playing":false,"canPlayPause":true,"canNext":true,"canSeek":false}}"#,
            ),
            // The song's position (11 December 2026): where it was, how long it
            // is, and when (unix ms) the player said so.
            (
                DaemonMessage::NowPlaying {
                    session: Some(NowPlaying {
                        title: Some("Song".into()),
                        playing: true,
                        position_ms: Some(61_500),
                        duration_ms: Some(215_000),
                        position_at: Some(1_796_000_000_000),
                        ..NowPlaying::default()
                    }),
                },
                r#"{"type":"nowPlaying","session":{"title":"Song","playing":true,"canSeek":false,"positionMs":61500,"durationMs":215000,"positionAt":1796000000000}}"#,
            ),
            (DaemonMessage::Volume { level: 40, muted: false }, r#"{"type":"volume","level":40,"muted":false}"#),
            (
                DaemonMessage::AudioLevels { bands: [0; 16] },
                r#"{"type":"audioLevels","bands":[0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0]}"#,
            ),
            (
                DaemonMessage::Files { reply: FilesReply::Playing { path: None } },
                r#"{"type":"files","reply":{"kind":"playing","path":null}}"#,
            ),
            (
                DaemonMessage::Files { reply: FilesReply::Settings { music_folder: Some("D:\\Music".into()) } },
                r#"{"type":"files","reply":{"kind":"settings","musicFolder":"D:\\Music"}}"#,
            ),
            (
                DaemonMessage::Files { reply: FilesReply::Failed { path: "p".into(), message: "No.".into() } },
                r#"{"type":"files","reply":{"kind":"failed","path":"p","message":"No."}}"#,
            ),
            (
                DaemonMessage::Games {
                    reply: GamesReply::List {
                        stores: vec![StoreGames { store: GameStore::Steam, state: StoreState::NotInstalled, games: 0 }],
                        games: vec![GameTile {
                            id: "@game:steam:1".into(),
                            name: "A".into(),
                            store: GameStore::Steam,
                            cover: None,
                            shown: true,
                        }],
                    },
                },
                r#"{"type":"games","reply":{"kind":"list","stores":[{"store":"steam","state":"notInstalled","games":0}],"games":[{"id":"@game:steam:1","name":"A","store":"steam","shown":true}]}}"#,
            ),
            (
                DaemonMessage::Radio { reply: RadioReply::State { station: None, playing: false } },
                r#"{"type":"radio","reply":{"kind":"state","station":null,"playing":false}}"#,
            ),
            (
                DaemonMessage::Visualiser { reply: VisualiserReply::Failed { message: "No.".into() } },
                r#"{"type":"visualiser","reply":{"kind":"failed","message":"No."}}"#,
            ),
            (
                DaemonMessage::Catalog { reply: CatalogReply::Failed { entry_id: None, message: "No.".into() } },
                r#"{"type":"catalog","reply":{"kind":"failed","message":"No."}}"#,
            ),
            (
                DaemonMessage::Catalog {
                    reply: CatalogReply::Packages {
                        query: "vlc".into(),
                        packages: vec![Package {
                            name: "VLC".into(),
                            id: "XPDM1ZW6815MQM".into(),
                            version: None,
                            source: PackageSource::Msstore,
                        }],
                        message: None,
                    },
                },
                r#"{"type":"catalog","reply":{"kind":"packages","query":"vlc","packages":[{"name":"VLC","id":"XPDM1ZW6815MQM","source":"msstore"}]}}"#,
            ),
            (DaemonMessage::HelpSent { url: "https://x".into() }, r#"{"type":"helpSent","url":"https://x"}"#),
            (DaemonMessage::HelpFailed { message: "No.".into() }, r#"{"type":"helpFailed","message":"No."}"#),
        ]);
        // A daemon from before the song's position: no position, no line.
        let old: DaemonMessage = serde_json::from_str(
            r#"{"type":"nowPlaying","session":{"title":"Song","playing":true,"canPlayPause":true,"canSeek":false}}"#,
        )
        .unwrap();
        let DaemonMessage::NowPlaying { session: Some(old) } = old else { panic!("nowPlaying") };
        assert_eq!((old.position_ms, old.duration_ms, old.position_at), (None, None, None));
        // An install from before the Windows app store: no row, no name.
        let old: UiMessage = serde_json::from_str(r#"{"type":"catalog","action":"install","entryId":"vlc"}"#).unwrap();
        assert_eq!(
            old,
            UiMessage::Catalog(CatalogRequest::Install { entry_id: "vlc".into(), row_id: None, name: None })
        );
        // A station straight from the Radio Browser API.
        let s: Station = serde_json::from_str(
            r#"{"stationuuid":"9617a958","name":"Classic","url_resolved":"https://s/x.mp3","favicon":"","country":"UK","tags":"classical,jazz","votes":3}"#,
        )
        .unwrap();
        assert_eq!(s.station_uuid, "9617a958");
        assert_eq!(
            wire(&s),
            r#"{"stationUuid":"9617a958","name":"Classic","urlResolved":"https://s/x.mp3","favicon":"","country":"UK","tags":"classical,jazz","favourite":false}"#
        );
        let e: CatalogEntry = serde_json::from_str(
            r#"{"id":"vacuumtube","name":"VacuumTube","kind":"windowsApp","github":{"repo":"shy1132/VacuumTube","assetPattern":"*-Setup.exe"},
                "checks":["sha256"],"remoteFriendly":true,"signIn":false,"about":"YouTube for the remote.","category":"Video"}"#,
        )
        .unwrap();
        assert_eq!(e.kind, CatalogKind::WindowsApp);
        assert_eq!(e.github.unwrap().tag_prefix, None);
    }

    #[test]
    fn ui_settings_wire_format() {
        use crate::config::WidgetPlacement;
        let widgets = HomeWidgets::from([(
            "living-room".to_string(),
            vec![WidgetPlacement { widget: "clock".into(), slot: "main".into(), on: false }],
        )]);
        ui_cases(vec![
            (
                UiMessage::UiSettings {
                    on_screen_keyboard: Some(OnScreenKeyboard::Off),
                    home_widgets: None,
                    code_asks: None,
                    show_now_playing: None,
                    ui_sounds: None,
                },
                r#"{"type":"uiSettings","onScreenKeyboard":"off"}"#,
            ),
            (
                UiMessage::UiSettings {
                    on_screen_keyboard: None,
                    home_widgets: Some(widgets.clone()),
                    code_asks: None,
                    show_now_playing: None,
                    ui_sounds: None,
                },
                r#"{"type":"uiSettings","homeWidgets":{"living-room":[{"widget":"clock","slot":"main","on":false}]}}"#,
            ),
            (
                UiMessage::UiSettings {
                    on_screen_keyboard: None,
                    home_widgets: None,
                    code_asks: Some(CodeAsks { look: false, on_startup: true, ..CodeAsks::default() }),
                    show_now_playing: None,
                    ui_sounds: None,
                },
                r#"{"type":"uiSettings","codeAsks":{"settings":true,"addingApps":true,"wifiChanges":true,"look":false,"onStartup":true}}"#,
            ),
            (UiMessage::SystemKeyboard { show: true }, r#"{"type":"systemKeyboard","show":true}"#),
            (
                UiMessage::Setup { id: 4, request: SetupRequest::ClearAdminCode },
                r#"{"type":"setup","id":4,"request":{"kind":"clearAdminCode"}}"#,
            ),
        ]);
        daemon_cases(vec![(
            DaemonMessage::UiSettings {
                on_screen_keyboard: OnScreenKeyboard::System,
                home_widgets: widgets,
                code_asks: CodeAsks::default(),
                show_now_playing: false,
                ui_sounds: false,
                screen_mode: None,
            },
            r#"{"type":"uiSettings","onScreenKeyboard":"system","homeWidgets":{"living-room":[{"widget":"clock","slot":"main","on":false}]},"codeAsks":{"settings":true,"addingApps":true,"wifiChanges":true,"look":true,"onStartup":false},"showNowPlaying":false,"uiSounds":false}"#,
        )]);
        // A daemon from before the switches: the defaults (and now playing off).
        let old: DaemonMessage =
            serde_json::from_str(r#"{"type":"uiSettings","onScreenKeyboard":"off","homeWidgets":{}}"#).unwrap();
        assert!(matches!(old, DaemonMessage::UiSettings { code_asks, .. } if code_asks == CodeAsks::default()));
        assert!(matches!(old, DaemonMessage::UiSettings { show_now_playing: false, .. }));
        // "Show what's playing" (9 December 2026).
        ui_cases(vec![(
            UiMessage::UiSettings {
                on_screen_keyboard: None,
                home_widgets: None,
                code_asks: None,
                show_now_playing: Some(true),
                ui_sounds: None,
            },
            r#"{"type":"uiSettings","showNowPlaying":true}"#,
        )]);
        let on: DaemonMessage = serde_json::from_str(
            r#"{"type":"uiSettings","onScreenKeyboard":"off","homeWidgets":{},"showNowPlaying":true}"#,
        )
        .unwrap();
        assert!(matches!(on, DaemonMessage::UiSettings { show_now_playing: true, .. }));
    }

    #[test]
    fn buttons_wire_format() {
        use crate::buttons::{InputFile, VoiceMode};
        ui_cases(vec![
            (UiMessage::Buttons(ButtonsRequest::Get), r#"{"type":"buttons","action":"get"}"#),
            (
                UiMessage::Buttons(ButtonsRequest::Set {
                    device: "keyboard".into(),
                    button: "key:116".into(),
                    to: Some(Action::Voice),
                }),
                r#"{"type":"buttons","action":"set","device":"keyboard","button":"key:116","to":"voice"}"#,
            ),
            (
                UiMessage::Buttons(ButtonsRequest::Set { device: "xinput".into(), button: "y".into(), to: None }),
                r#"{"type":"buttons","action":"set","device":"xinput","button":"y","to":null}"#,
            ),
            (UiMessage::Buttons(ButtonsRequest::Reset { device: None }), r#"{"type":"buttons","action":"reset"}"#),
            (
                UiMessage::Buttons(ButtonsRequest::VoiceMode { mode: VoiceMode::Hold }),
                r#"{"type":"buttons","action":"voiceMode","mode":"hold"}"#,
            ),
        ]);
        let m: UiMessage = serde_json::from_str(r#"{"type":"buttons","action":"holdForHome","on":false}"#).unwrap();
        assert_eq!(m, UiMessage::Buttons(ButtonsRequest::HoldForHome { on: false }));
        let file = InputFile { voice_mode: VoiceMode::Hold, ..InputFile::default() };
        let text =
            serde_json::to_string(&DaemonMessage::Buttons { file: file.clone(), ok: true, message: None }).unwrap();
        assert!(text.starts_with(r#"{"type":"buttons","file":{"schema":1,"keyboard":[],"#), "{text}");
        assert!(text.contains(r#""voiceMode":"hold""#), "{text}");
        assert_eq!(
            serde_json::from_str::<DaemonMessage>(&text).unwrap(),
            DaemonMessage::Buttons { file, ok: true, message: None }
        );
        let released = r#"{"deviceId":"keyboard","button":"key:170","action":"voice","released":true}"#;
        let press: RawPress = serde_json::from_str(released).unwrap();
        assert!(press.released && press.action == Some(Action::Voice));
        assert_eq!(serde_json::to_string(&press).unwrap(), released);
        assert_eq!(serde_json::to_string(&Action::VoiceEnd).unwrap(), r#""voiceEnd""#);
    }

    /// Shared PC or TV box, and going to the desktop without quitting
    /// (Saturday list items 1 to 3).
    #[test]
    fn rename_wire_format() {
        let m: UiMessage = serde_json::from_str(r#"{"type":"renameApp","appId":"news","name":"Papers"}"#).unwrap();
        assert_eq!(m, UiMessage::RenameApp { app_id: "news".into(), name: "Papers".into() });
        let m: UiMessage = serde_json::from_str(r#"{"type":"renameRow","rowId":"watch","title":"Films"}"#).unwrap();
        assert_eq!(m, UiMessage::RenameRow { row_id: "watch".into(), title: "Films".into() });
    }

    #[test]
    fn rows_your_way_wire_format() {
        ui_cases(vec![
            (UiMessage::AddRow { title: "Games".into(), app_id: None }, r#"{"type":"addRow","title":"Games"}"#),
            (
                UiMessage::AddRow { title: "Games".into(), app_id: Some("news".into()) },
                r#"{"type":"addRow","title":"Games","appId":"news"}"#,
            ),
            (UiMessage::RemoveRow { row_id: "games".into() }, r#"{"type":"removeRow","rowId":"games"}"#),
            (
                UiMessage::MoveRow { row_id: "games".into(), by: -1, past_hidden: false },
                r#"{"type":"moveRow","rowId":"games","by":-1}"#,
            ),
            (
                UiMessage::MoveRow { row_id: "games".into(), by: 1, past_hidden: true },
                r#"{"type":"moveRow","rowId":"games","by":1,"pastHidden":true}"#,
            ),
            (
                UiMessage::MoveApp { app_id: "news".into(), row_id: "games".into(), index: Some(2), by: None },
                r#"{"type":"moveApp","appId":"news","rowId":"games","index":2}"#,
            ),
            (
                UiMessage::MoveApp { app_id: "news".into(), row_id: "games".into(), index: None, by: None },
                r#"{"type":"moveApp","appId":"news","rowId":"games"}"#,
            ),
            (
                UiMessage::MoveApp { app_id: "news".into(), row_id: "games".into(), index: None, by: Some(-1) },
                r#"{"type":"moveApp","appId":"news","rowId":"games","by":-1}"#,
            ),
            (
                UiMessage::SetRowOrder { row_id: "games".into(), order: crate::apps::RowOrder::MostUsed },
                r#"{"type":"setRowOrder","rowId":"games","order":"mostUsed"}"#,
            ),
            (UiMessage::RecentRow { on: true }, r#"{"type":"recentRow","on":true}"#),
        ]);
    }

    #[test]
    fn desktop_wire_format() {
        ui_cases(vec![
            (UiMessage::GoToDesktop, r#"{"type":"goToDesktop"}"#),
            (UiMessage::ScreenMode { mode: ScreenMode::TvBox }, r#"{"type":"screenMode","mode":"tvBox"}"#),
        ]);
        assert_eq!(serde_json::to_string(&Action::Desktop).unwrap(), r#""desktop""#);
        let chosen: DaemonMessage = serde_json::from_str(
            r#"{"type":"uiSettings","onScreenKeyboard":"off","homeWidgets":{},"screenMode":"sharedPc"}"#,
        )
        .unwrap();
        assert!(matches!(chosen, DaemonMessage::UiSettings { screen_mode: Some(ScreenMode::SharedPc), .. }));
        let old: DaemonMessage =
            serde_json::from_str(r#"{"type":"uiSettings","onScreenKeyboard":"off","homeWidgets":{}}"#).unwrap();
        assert!(matches!(old, DaemonMessage::UiSettings { screen_mode: None, .. }), "not chosen yet");
    }

    #[test]
    fn voice_wire_format() {
        ui_cases(vec![
            (UiMessage::Voice(VoiceRequest::Start), r#"{"type":"voice","action":"start"}"#),
            (UiMessage::Voice(VoiceRequest::Cancel), r#"{"type":"voice","action":"cancel"}"#),
            (UiMessage::Voice(VoiceRequest::Download), r#"{"type":"voice","action":"download"}"#),
            (
                UiMessage::Voice(VoiceRequest::Settings { enabled: Some(false), microphone: None }),
                r#"{"type":"voice","action":"settings","enabled":false}"#,
            ),
            (
                UiMessage::Voice(VoiceRequest::Settings { enabled: None, microphone: Some(String::new()) }),
                r#"{"type":"voice","action":"settings","microphone":""}"#,
            ),
        ]);
        daemon_cases(vec![
            (
                DaemonMessage::Voice { state: VoiceState::Listening { hold: true } },
                r#"{"type":"voice","state":{"kind":"listening","hold":true}}"#,
            ),
            (
                DaemonMessage::Voice { state: VoiceState::Heard { text: "open YouTube".into() } },
                r#"{"type":"voice","state":{"kind":"heard","text":"open YouTube"}}"#,
            ),
            (DaemonMessage::Voice { state: VoiceState::Idle }, r#"{"type":"voice","state":{"kind":"idle"}}"#),
            (
                DaemonMessage::VoiceStatus {
                    status: VoiceStatus {
                        enabled: true,
                        engine: true,
                        model: ModelState::Downloading { percent: 40 },
                        model_mb: 60,
                        microphones: vec![MicrophoneInfo { id: "USB".into(), name: "USB".into(), usb: true }],
                        microphone: None,
                        listening_with: Some("USB".into()),
                    },
                },
                r#"{"type":"voiceStatus","status":{"enabled":true,"engine":true,"model":{"kind":"downloading","percent":40},"modelMb":60,"microphones":[{"id":"USB","name":"USB","usb":true}],"listeningWith":"USB"}}"#,
            ),
        ]);
    }

    #[test]
    fn app_library_wire_format() {
        let app = crate::catalog::website_app("News", "https://news.example", crate::apps::WindowMode::App);
        let added = UiMessage::AddApp { app: Box::new(app.clone()), row_id: Some("watch".into()) };
        let text = serde_json::to_string(&added).unwrap();
        assert!(text.starts_with(r#"{"type":"addApp","app":{"schema":1,"id":"news""#), "{text}");
        assert!(text.ends_with(r#""rowId":"watch"}"#), "{text}");
        assert_eq!(serde_json::from_str::<UiMessage>(&text).unwrap(), added);
        let no_row: UiMessage = serde_json::from_value(serde_json::json!({"type": "addApp", "app": app})).unwrap();
        assert!(matches!(no_row, UiMessage::AddApp { row_id: None, .. }));
        ui_cases(vec![(UiMessage::InstalledApps, r#"{"type":"installedApps"}"#)]);
        daemon_cases(vec![
            (
                DaemonMessage::InstalledApps {
                    apps: vec![InstalledApp {
                        name: "Game".into(),
                        kind: InstalledKind::StoreApp,
                        target: "Pub.Game_x!App".into(),
                    }],
                    message: None,
                },
                r#"{"type":"installedApps","apps":[{"name":"Game","kind":"storeApp","target":"Pub.Game_x!App"}]}"#,
            ),
            (
                DaemonMessage::AppAdded { ok: true, app_id: Some("news".into()), message: "Added News.".into() },
                r#"{"type":"appAdded","ok":true,"appId":"news","message":"Added News."}"#,
            ),
            (
                DaemonMessage::Catalog {
                    reply: CatalogReply::Results { entries: vec![], installed: vec!["kodi".into()] },
                },
                r#"{"type":"catalog","reply":{"kind":"results","entries":[],"installed":["kodi"]}}"#,
            ),
        ]);
        // An older reply without `installed` still reads.
        let old: DaemonMessage =
            serde_json::from_str(r#"{"type":"catalog","reply":{"kind":"results","entries":[]}}"#).unwrap();
        assert!(
            matches!(old, DaemonMessage::Catalog { reply: CatalogReply::Results { installed, .. } } if installed.is_empty())
        );
    }

    #[test]
    fn network_wire_format() {
        ui_cases(vec![
            (UiMessage::Wifi(WifiRequest::Scan), r#"{"type":"wifi","action":"scan"}"#),
            (
                UiMessage::Wifi(WifiRequest::Connect { ssid: "Home-5G".into(), password: Some("pa ss".into()) }),
                r#"{"type":"wifi","action":"connect","ssid":"Home-5G","password":"pa ss"}"#,
            ),
            (
                UiMessage::Wifi(WifiRequest::Connect { ssid: "Cafe".into(), password: None }),
                r#"{"type":"wifi","action":"connect","ssid":"Cafe"}"#,
            ),
            (
                UiMessage::Wifi(WifiRequest::Forget { ssid: "Home-5G".into() }),
                r#"{"type":"wifi","action":"forget","ssid":"Home-5G"}"#,
            ),
            (UiMessage::Wifi(WifiRequest::Disconnect), r#"{"type":"wifi","action":"disconnect"}"#),
        ]);
        daemon_cases(vec![
            (
                DaemonMessage::Network {
                    status: NetworkStatus {
                        kind: ConnectionKind::Wifi,
                        internet: true,
                        ssid: Some("Home-5G".into()),
                        signal: Some(72),
                        wifi_adapter: true,
                    },
                },
                r#"{"type":"network","status":{"kind":"wifi","internet":true,"ssid":"Home-5G","signal":72,"wifiAdapter":true}}"#,
            ),
            (
                DaemonMessage::Network {
                    status: NetworkStatus { kind: ConnectionKind::Wired, internet: false, ..NetworkStatus::default() },
                },
                r#"{"type":"network","status":{"kind":"wired","internet":false,"wifiAdapter":false}}"#,
            ),
            (
                DaemonMessage::WifiNetworks {
                    networks: vec![WifiNetwork {
                        ssid: "Home-5G".into(),
                        signal: 80,
                        secure: true,
                        known: true,
                        connected: false,
                    }],
                },
                r#"{"type":"wifiNetworks","networks":[{"ssid":"Home-5G","signal":80,"secure":true,"known":true,"connected":false}]}"#,
            ),
            (
                DaemonMessage::WifiResult { ok: false, message: "The password is not right. Try again.".into() },
                r#"{"type":"wifiResult","ok":false,"message":"The password is not right. Try again."}"#,
            ),
        ]);
        // A missing `wifiAdapter` reads as none.
        let status: NetworkStatus = serde_json::from_str(r#"{"kind":"none","internet":false}"#).unwrap();
        assert_eq!(status, NetworkStatus::default());
        assert_eq!([0, 9, 10, 34, 35, 59, 60, 79, 80, 100].map(signal_bars), [0, 0, 1, 1, 2, 2, 3, 3, 4, 4]);
    }

    #[test]
    fn daemon_status_reads_without_network() {
        let json = r#"{"state":{"name":"home"},"foreground":null,"running":[],"uiFailures":0,"safeTheme":false,
            "autolaunch":{"enabled":false,"method":"none","autoSignIn":null},"shellMode":{"state":"off"}}"#;
        let status: DaemonStatus = serde_json::from_str(json).unwrap();
        assert_eq!(status.network, NetworkStatus::default());
    }

    #[test]
    fn save_app_carries_the_registry_schema() {
        let json = r#"{"type":"saveApp","app":{"schema":1,"id":"a","name":"A",
            "launch":{"kind":"program","command":"a.exe"},"fullscreen":"off","keepOpen":true}}"#;
        let UiMessage::SaveApp { app } = serde_json::from_str(json).unwrap() else {
            panic!("not saveApp");
        };
        assert_eq!(app.fullscreen, crate::apps::FullscreenMode::Off);
        assert!(app.keep_open && !app.start_hidden);
    }

    #[test]
    fn update_wire_format() {
        ui_cases(vec![
            (UiMessage::Update(UpdateRequest::Check), r#"{"type":"update","action":"check"}"#),
            (UiMessage::Update(UpdateRequest::Rollback), r#"{"type":"update","action":"rollback"}"#),
            (
                UiMessage::Update(UpdateRequest::Settings { automatic: true }),
                r#"{"type":"update","action":"settings","automatic":true}"#,
            ),
        ]);
        daemon_cases(vec![(
            DaemonMessage::UpdateStatus {
                status: UpdateStatus {
                    current: "0.1.0".into(),
                    previous: None,
                    automatic: false,
                    last_check: Some(5),
                    can_update: true,
                    state: UpdateState::Downloading { version: "0.2.0".into(), percent: 40 },
                    notes: None,
                    updated_from: None,
                },
            },
            r#"{"type":"updateStatus","status":{"current":"0.1.0","automatic":false,"lastCheck":5,"canUpdate":true,"state":{"kind":"downloading","version":"0.2.0","percent":40}}}"#,
        )]);
        // What's new (11 December 2026): the notes of the version on offer,
        // and the version this start was updated from.
        daemon_cases(vec![(
            DaemonMessage::UpdateStatus {
                status: UpdateStatus {
                    current: "0.1.1".into(),
                    previous: None,
                    automatic: false,
                    last_check: None,
                    can_update: true,
                    state: UpdateState::Ready { version: "0.2.0".into() },
                    notes: Some("One\nTwo".into()),
                    updated_from: Some("0.1.0".into()),
                },
            },
            r#"{"type":"updateStatus","status":{"current":"0.1.1","automatic":false,"canUpdate":true,"state":{"kind":"ready","version":"0.2.0"},"notes":"One\nTwo","updatedFrom":"0.1.0"}}"#,
        )]);
        let req = CtlRequest::Update(UpdateRequest::Install);
        assert_eq!(serde_json::to_string(&req).unwrap(), r#"{"type":"update","action":"install"}"#);
        // An older daemon's answer has no `update`.
        let r: CtlResponse = serde_json::from_str(r#"{"ok":true}"#).unwrap();
        assert!(r.update.is_none());
        // The old bare `update` (no action) is refused, not guessed.
        assert!(serde_json::from_str::<UiMessage>(r#"{"type":"update"}"#).is_err());
    }

    #[test]
    fn unknown_message_is_an_error_not_a_panic() {
        assert!(serde_json::from_str::<UiMessage>(r#"{"type":"selfDestruct"}"#).is_err());
        assert!(serde_json::from_str::<UiMessage>("not json").is_err());
    }
}
