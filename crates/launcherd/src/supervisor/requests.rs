//! The UI requests that route to library code: icons (feature A), theme,
//! display, weather and the setup wizard. The work itself is in
//! `launcher_core` (`icons::requests`, `theme`, `weather`, `admin`), `setup.rs`,
//! `jellyfin.rs` and `input/`; this file decides what runs on a background
//! thread and what the UI is told afterwards.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::mpsc::{self, Sender};
use std::sync::{Mutex, OnceLock};

use launcher_core::apps::{AppEntry, BrowserChoice, Launch};
use launcher_core::browsers::BrowserKind;
use launcher_core::config::clean_shell_options;
use launcher_core::config::{ConfigPaths, HomeWidgets, OnScreenKeyboard, clean_home_widgets, snap_text_scale};
use launcher_core::icons::logos::LogoPack;
use launcher_core::icons::requests::{
    self as icon_requests, Context as IconContext, IconPick, IconsReply, IconsRequest,
};
use launcher_core::icons::{BundledSet, Fetched, Fetcher, HttpFetcher, IconSources};
use launcher_core::protocol::{
    ConfigFile, DaemonMessage, SetupEvent, SetupRequest, ThemeRequest, TvAccountAction, TvAccountStatus, WeatherRequest,
};
use launcher_core::theme::{self, SkinSource};
use launcher_core::{admin, weather};

use super::{Daemon, Desktop, SelfTest, State, phone_look};
use crate::ipc::{Incoming, JobDone};
use crate::media::MediaCommand;
use crate::state::Millis;

/// Stands in for the network where an icon request never downloads.
struct Offline;

impl Fetcher for Offline {
    fn get(&self, url: &str, _max_bytes: usize) -> Result<Fetched, String> {
        Err(format!("{url}: this request does not download"))
    }
}

/// The active theme pack: `themes/<active skin>` when it has an `icons` folder
/// (the same rule as `launcherctl icons`).
fn active_pack_dir(paths: &ConfigPaths) -> Option<PathBuf> {
    let config = paths.load_config().ok()?;
    if !launcher_core::apps::is_valid_id(&config.active_skin) {
        return None;
    }
    let dir = paths.themes_dir().join(&config.active_skin);
    dir.join("icons").is_dir().then_some(dir)
}

/// What an icon request asks for: whether it downloads (`refresh`, and once
/// the person said OK, Find a picture online), and whether it draws an app logo.
fn downloads(request: &IconsRequest, online_ok: bool) -> bool {
    let online_pick = |pick: &IconPick| pick.online();
    match request {
        IconsRequest::Refresh { .. } => true,
        IconsRequest::Search { .. } => online_ok,
        IconsRequest::Preview { pick, .. } | IconsRequest::Set { pick, .. } => online_ok && online_pick(pick),
        _ => false,
    }
}

fn draws_a_logo(request: &IconsRequest) -> bool {
    matches!(
        request,
        IconsRequest::Preview { pick: IconPick::Logo { .. }, .. }
            | IconsRequest::Set { pick: IconPick::Logo { .. }, .. }
    )
}

/// Runs one icon request with the real sources. Only `refresh` downloads,
/// and Find a picture online after the person said OK (`online_ok`).
fn run_icons(paths: &ConfigPaths, request: &IconsRequest, online_ok: bool) -> icon_requests::Handled {
    let online = downloads(request, online_ok).then(|| HttpFetcher::new().ok()).flatten();
    let fetcher: &dyn Fetcher = match &online {
        Some(f) => f,
        None => &Offline,
    };
    let bundled = BundledSet::locate();
    let pack = active_pack_dir(paths);
    let sources = IconSources {
        fetcher,
        exe: launcher_core::icons::platform_exe_icons(),
        bundled: bundled.as_ref(),
        pack_dir: pack.as_deref(),
    };
    let logos = draws_a_logo(request).then(LogoPack::load).flatten();
    icon_requests::handle(request, &IconContext { paths, sources, logos: logos.as_ref() })
}

fn icons_done(handled: icon_requests::Handled) -> JobDone {
    JobDone {
        messages: vec![DaemonMessage::Icons { reply: handled.reply }],
        changed: handled.apps_changed.then_some(ConfigFile::Apps),
        ..JobDone::default()
    }
}

type QueuedWork = Box<dyn FnOnce() + Send>;

/// The icons' own thread: changes to an app's picture or colors run there one
/// at a time.
fn icon_queue() -> &'static Mutex<Sender<QueuedWork>> {
    static QUEUE: OnceLock<Mutex<Sender<QueuedWork>>> = OnceLock::new();
    QUEUE.get_or_init(|| {
        let (tx, rx) = mpsc::channel::<QueuedWork>();
        let _ = std::thread::Builder::new().name("job-icons-in-turn".into()).spawn(move || {
            for work in rx {
                work();
            }
        });
        Mutex::new(tx)
    })
}

/// Whether a request may save an app file (everything but looking and searching).
fn writes_apps(request: &IconsRequest) -> bool {
    !matches!(
        request,
        IconsRequest::Browse { .. }
            | IconsRequest::Preview { .. }
            | IconsRequest::Search { .. }
            | IconsRequest::AllowOnline
    )
}

/// A tile's reply carries the browsers this PC offers and the online answer.
fn fill_tile_reply(done: &mut JobDone, choices: Vec<BrowserChoice>, online_ok: bool) {
    for m in &mut done.messages {
        if let DaemonMessage::Icons { reply: IconsReply::Tile { browser, browsers, online_pictures, .. } } = m {
            if browser.is_some() {
                browsers.clone_from(&choices);
            }
            *online_pictures = online_ok;
        }
    }
}

impl<D: Desktop> Daemon<D> {
    // ----- feature A ---------------------------------------------------------------

    pub(super) fn icons(&mut self, request: IconsRequest) {
        if let IconsRequest::Browse { path, want } = request {
            return self.browse(path, want);
        }
        // "OK, search online": remembered in config.json (only the daemon writes it).
        if request == IconsRequest::AllowOnline && !self.config.online_pictures {
            self.config.online_pictures = true;
            if !self.save_config_and_tell() {
                self.config.online_pictures = false;
            }
        }
        let paths = self.opts.paths.clone();
        let online_ok = self.config.online_pictures;
        // Downloads, logos and picture decoding run off the loop; the rest is quick.
        let slow = matches!(
            request,
            IconsRequest::Refresh { .. } | IconsRequest::Preview { .. } | IconsRequest::Search { .. }
        ) || downloads(&request, online_ok)
            || draws_a_logo(&request);
        if writes_apps(&request) {
            // One after another, in the order asked: a logo still being drawn
            // never saves its older copy of the app over a color chosen since,
            // and two quick picks never delete each other's picture.
            let browsers = self.browser_choices();
            self.in_turn(move || {
                let mut done = icons_done(run_icons(&paths, &request, online_ok));
                fill_tile_reply(&mut done, browsers, online_ok);
                done
            });
        } else if slow {
            self.job("icons", move |_| icons_done(run_icons(&paths, &request, online_ok)));
        } else {
            let mut done = icons_done(run_icons(&paths, &request, online_ok));
            fill_tile_reply(&mut done, self.browser_choices(), online_ok);
            self.job_done(done);
        }
    }

    /// A tile just added gets its program's own picture at once, not its first letters. Nothing is said about
    /// it, and nothing is downloaded: a website keeps its letters until a picture is asked for.
    pub(super) fn icon_of_added(&mut self, app_id: Option<String>) {
        let local = |a: &AppEntry| a.icon.custom.is_none() && !matches!(a.launch, Launch::Website { .. });
        let Some(app_id) = app_id.filter(|id| self.apps.get(id).is_some_and(local)) else { return };
        let paths = self.opts.paths.clone();
        self.in_turn(move || {
            let handled = run_icons(&paths, &IconsRequest::Refresh { app_id: Some(app_id) }, false);
            JobDone { messages: Vec::new(), ..icons_done(handled) }
        });
    }

    /// Runs `work` on the icons' own thread, after every earlier piece of work
    /// there (or straight away when the daemon runs without job threads).
    fn in_turn(&mut self, work: impl FnOnce() -> JobDone + Send + 'static) {
        let Some(jobs) = self.services.jobs.clone() else {
            let done = work();
            return self.job_done(done);
        };
        let queued: QueuedWork = Box::new(move || {
            let _ = jobs.send(Incoming::JobDone(work()));
        });
        let sent = icon_queue().lock().map(|q| q.send(queued).is_ok()).unwrap_or(false);
        if !sent {
            self.notice("Tenfoot could not change this picture. Try again.".to_string());
        }
    }

    /// What a website tile's "Browser" offers: Auto, then the browsers on
    /// this PC new enough for streaming sites, in Auto's own order.
    pub(super) fn browser_choices(&self) -> Vec<BrowserChoice> {
        let order = [
            (BrowserKind::Helium, BrowserChoice::Helium),
            (BrowserKind::Brave, BrowserChoice::Brave),
            (BrowserKind::Edge, BrowserChoice::Edge),
            (BrowserKind::Chrome, BrowserChoice::Chrome),
            (BrowserKind::Firefox, BrowserChoice::Firefox),
            (BrowserKind::LibreWolf, BrowserChoice::LibreWolf),
            (BrowserKind::Waterfox, BrowserChoice::Waterfox),
        ];
        std::iter::once(BrowserChoice::Auto)
            .chain(order.into_iter().filter(|(k, _)| self.opts.browsers.contains_key(k)).map(|(_, c)| c))
            .collect()
    }

    // ----- theme and display -------------------------------------------------------

    /// The skin to show: `null` for the shell's own skin (and in safe theme mode).
    pub(super) fn skin_message(&self) -> DaemonMessage {
        let active = theme::load_active_skin(&self.opts.paths, self.safe_theme);
        let shell = active.skin.shell.clone();
        let skin = match active.source {
            SkinSource::Saved(_) => Some(Box::new(active.skin)),
            SkinSource::ShellDefault | SkinSource::Safe { .. } => None,
        };
        DaemonMessage::Skin { shell, skin, safe: self.safe_theme }
    }

    /// The look in use, for the TV and for the phone remote.
    pub(super) fn send_skin(&mut self) {
        self.phone_dress();
        let skin = self.skin_message();
        self.send(skin);
    }

    pub(super) fn phone_dress(&self) {
        if let Some(phone) = &self.phone {
            phone.show_look(phone_look::look(&theme::load_active_skin(&self.opts.paths, self.safe_theme).skin));
        }
    }

    pub(super) fn display_message(&self) -> DaemonMessage {
        DaemonMessage::Display {
            text_scale: self.config.text_scale,
            reduce_motion: self.config.reduce_motion,
            lite: self.config.lite,
        }
    }

    pub(super) fn theme(&mut self, request: ThemeRequest) {
        let paths = self.opts.paths.clone();
        // A new shell is `activeShell` in config.json: tell the UI that too.
        let shell_changed = matches!(request, ThemeRequest::Shell { .. } | ThemeRequest::ResetShell { .. });
        let reset_shell = matches!(request, ThemeRequest::ResetShell { .. });
        let result = match request {
            ThemeRequest::ResetShell { shell } => theme::reset_shell(&paths, &shell).map(|_| None),
            ThemeRequest::ImportFile { file } => {
                theme::import_code_file(&paths, &file).map(|(_, message)| Some(message))
            }
            ThemeRequest::ExportFile => {
                match theme::export_code_file(&paths) {
                    Ok((code, file)) => {
                        self.send(DaemonMessage::ThemeCode { code });
                        let files = self.code_files_message(Some(file));
                        self.send(files);
                    }
                    Err(message) => self.send(DaemonMessage::ThemeError { message }),
                }
                return;
            }
            ThemeRequest::CodeFiles => {
                let files = self.code_files_message(None);
                return self.send(files);
            }
            ThemeRequest::Set { skin } => theme::set_active_skin(&paths, &skin).map(|_| None),
            ThemeRequest::Reset => theme::reset_skin(&paths).map(|_| None),
            ThemeRequest::Save { skin } => {
                theme::save_own_skin(&paths, &skin).and_then(|name| theme::set_active_skin(&paths, &name)).map(|_| None)
            }
            ThemeRequest::Shell { shell } => theme::set_shell(&paths, &shell).map(|_| None),
            // Checking, decoding and copying a picture is slow (and a USB
            // stick can stall): a worker does it, and the loop applies it in
            // `wallpaper_ready`.
            ThemeRequest::Wallpaper { file: Some(file) } => {
                self.job("wallpaper", move |_| JobDone {
                    wallpaper: Some(theme::prepare_wallpaper(&paths, std::path::Path::new(&file))),
                    ..JobDone::default()
                });
                return;
            }
            ThemeRequest::Wallpaper { file: None } => theme::use_wallpaper(&paths, None).map(|_| None),
            ThemeRequest::Import { code } => theme::import_code(&paths, &code).map(|(_, message)| Some(message)),
            ThemeRequest::Export => {
                let message = match theme::export_code(&paths) {
                    Ok(code) => DaemonMessage::ThemeCode { code },
                    Err(message) => DaemonMessage::ThemeError { message },
                };
                return self.send(message);
            }
            ThemeRequest::Lite { on } => return self.display(None, None, Some(on)),
        };
        self.theme_result(result, shell_changed, reset_shell);
    }

    /// A background picture prepared on a worker: the active skin uses it now.
    pub(super) fn wallpaper_ready(&mut self, prepared: Result<theme::PreparedWallpaper, String>) {
        let paths = self.opts.paths.clone();
        let result = prepared.and_then(|picture| theme::use_wallpaper(&paths, Some(&picture))).map(|_| None);
        self.theme_result(result, false, false);
    }

    fn theme_result(&mut self, result: Result<Option<String>, String>, shell_changed: bool, reset_shell: bool) {
        match result {
            Ok(note) => {
                if shell_changed {
                    self.config_changed(ConfigFile::Config);
                }
                self.config_changed(ConfigFile::Skin);
                self.send_skin();
                // Saving, importing and resetting change what each shell comes back with.
                let shells = self.shell_settings_message();
                self.send(shells);
                if reset_shell {
                    let settings = self.ui_settings_message();
                    self.send(settings);
                }
                if let Some(message) = note {
                    self.send(DaemonMessage::Notice { message });
                }
            }
            Err(message) => {
                self.log(format!("theme: {message}"));
                self.send(DaemonMessage::ThemeError { message });
            }
        }
    }

    /// Device display settings. Text sizes snap to `config::TEXT_SCALES`.
    pub(super) fn display(&mut self, text_scale: Option<f64>, reduce_motion: Option<bool>, lite: Option<bool>) {
        let before = self.config.clone();
        if let Some(scale) = text_scale {
            self.config.text_scale = snap_text_scale(scale);
        }
        if let Some(on) = reduce_motion {
            self.config.reduce_motion = on;
        }
        if let Some(on) = lite {
            self.config.lite = on;
        }
        if !self.save_config_and_tell() {
            // Not saved: the screen is told what is saved, not the choice.
            self.config = before;
        }
        let display = self.display_message();
        self.send(display);
    }

    /// The UI's own settings (added on slint-rebuild): only the fields given
    /// change; a shell in `home_widgets` replaces that shell's widgets.
    pub(super) fn ui_settings(
        &mut self,
        keyboard: Option<OnScreenKeyboard>,
        widgets: Option<HomeWidgets>,
        code_asks: Option<admin::CodeAsks>,
        show_now_playing: Option<bool>,
        ui_sounds: Option<bool>,
    ) {
        let before = self.config.clone();
        if let Some(keyboard) = keyboard {
            self.config.on_screen_keyboard = keyboard;
        }
        if let Some(show) = show_now_playing {
            self.config.show_now_playing = show;
            self.services.media.send(MediaCommand::Show(show));
        }
        if let Some(on) = ui_sounds {
            self.config.ui_sounds = on;
        }
        if let Some(asks) = code_asks {
            self.config.code_asks = asks;
        }
        if let Some(widgets) = widgets {
            let mut all = std::mem::take(&mut self.config.home_widgets);
            all.extend(widgets);
            self.config.home_widgets = clean_home_widgets(all);
        }
        if !self.save_config_and_tell() {
            // Not saved: the screen is told what is saved, not the choice,
            // and the next save does not carry it along.
            if before.show_now_playing != self.config.show_now_playing {
                self.services.media.send(MediaCommand::Show(before.show_now_playing));
            }
            self.config = before;
        }
        let settings = self.ui_settings_message();
        self.send(settings);
    }

    pub(super) fn ui_settings_message(&self) -> DaemonMessage {
        DaemonMessage::UiSettings {
            on_screen_keyboard: self.config.on_screen_keyboard,
            home_widgets: self.config.home_widgets.clone(),
            code_asks: self.config.code_asks,
            show_now_playing: self.config.show_now_playing,
            ui_sounds: self.config.ui_sounds,
            screen_mode: self.config.screen_mode,
        }
    }

    /// Shared PC or TV box (`screenMode`): saved, and the UI hears it back.
    pub(super) fn set_screen_mode(&mut self, mode: launcher_core::config::ScreenMode) {
        self.config.screen_mode = Some(mode);
        self.save_config_and_tell();
        let settings = self.ui_settings_message();
        self.send(settings);
    }

    /// A new code (its hash) or none, saved; the UI hears `configChanged`
    /// and reads the new hash, so the change counts at once.
    fn store_admin_code(&mut self, id: u64, hash: Option<String>) {
        self.config.admin_code_hash = hash;
        let reply = match self.opts.paths.save_config(&self.config) {
            Ok(()) => DaemonMessage::setup_ok(id, &()),
            Err(e) => DaemonMessage::setup_failed(id, format!("The code could not be saved ({e}).")),
        };
        self.send(reply);
        self.config_changed(ConfigFile::Config);
    }

    /// One shell's own settings (added on slint-rebuild): only the options its
    /// `shell.json` offers, with allowed values, are kept; defaults are not stored.
    pub(super) fn shell_settings(&mut self, shell: &str, options: &BTreeMap<String, String>) {
        match theme::find_shell(shell) {
            Some(info) => {
                let all = info.resolve_options(Some(options));
                let kept = info.check_options(&all).unwrap_or_default();
                let mut stored = std::mem::take(&mut self.config.shell_options);
                stored.insert(info.id, kept);
                self.config.shell_options = clean_shell_options(stored);
                self.save_config_and_tell();
            }
            None => self.log(format!("shellSettings: there is no shell called {shell:?}")),
        }
        let message = self.shell_settings_message();
        self.send(message);
    }

    /// Every shell's settings, and the saved skin each one comes back with.
    pub(super) fn shell_settings_message(&self) -> DaemonMessage {
        let skins = self
            .config
            .shell_skins
            .iter()
            .filter_map(|(shell, name)| {
                let skin = theme::load_saved_skin(&self.opts.paths, name).ok()?;
                (skin.shell == *shell).then(|| (shell.clone(), skin))
            })
            .collect();
        DaemonMessage::ShellSettings { options: self.config.shell_options.clone(), skins }
    }

    fn code_files_message(&self, saved: Option<String>) -> DaemonMessage {
        let paths = &self.opts.paths;
        DaemonMessage::ThemeCodeFiles {
            folder: theme::codes_dir(paths).display().to_string(),
            files: theme::code_files(paths),
            saved,
        }
    }

    /// Saves `config.json` and tells the UI; false (after a notice) when it
    /// could not be saved.
    pub(super) fn save_config_and_tell(&mut self) -> bool {
        match self.opts.paths.save_config(&self.config) {
            Ok(()) => {
                self.config_changed(ConfigFile::Config);
                true
            }
            Err(e) => {
                self.notice(format!("The settings could not be saved ({e})."));
                false
            }
        }
    }

    // ----- weather -------------------------------------------------------------------

    pub(super) fn weather(&mut self, request: WeatherRequest) {
        match request {
            WeatherRequest::Search { name, country } => {
                let get = self.services.http_get;
                self.job("weather", move |_| {
                    let message = match weather::search_places(&name, country.as_deref(), get) {
                        Ok(found) => DaemonMessage::WeatherPlaces {
                            places: found.iter().map(weather::PlaceChoice::to_wire).collect(),
                        },
                        Err(e) => DaemonMessage::Notice { message: format!("{}: {e}.", weather::SEARCH_FAILED) },
                    };
                    JobDone { messages: vec![message], ..JobDone::default() }
                });
            }
            WeatherRequest::Set { place } => {
                self.config.weather = Some(weather::place_from_wire(&place));
                self.save_config_and_tell();
            }
            WeatherRequest::Unit { unit } => {
                self.config.temperature_unit = unit;
                self.save_config_and_tell();
            }
        }
    }

    // ----- the setup wizard ---------------------------------------------------------

    pub(super) fn setup(&mut self, id: u64, request: SetupRequest, now: Millis) {
        let ok_null = |id| DaemonMessage::setup_ok(id, &());
        let paths = self.opts.paths.clone();
        match request {
            SetupRequest::LoadProgress => {
                if self.config.first_run_at.is_none() {
                    self.config.first_run_at = Some(weather::now_secs());
                    if let Err(e) = paths.save_config(&self.config) {
                        self.log(format!("config.json not saved: {e}"));
                    }
                }
                let reply = match crate::setup::load_progress(&paths) {
                    Ok(progress) => DaemonMessage::setup_ok(id, &progress),
                    Err(e) => DaemonMessage::setup_failed(id, e),
                };
                self.send(reply);
            }
            SetupRequest::SaveProgress { progress } => {
                let reply = match crate::setup::save_progress(&paths, &progress) {
                    Ok(()) => ok_null(id),
                    Err(e) => DaemonMessage::setup_failed(id, e),
                };
                self.send(reply);
            }
            SetupRequest::SetAdminCode { code } => match admin::hash_code(&code) {
                Ok(hash) => self.store_admin_code(id, Some(hash)),
                Err(e) => self.send(DaemonMessage::setup_failed(id, e)),
            },
            SetupRequest::ClearAdminCode => self.store_admin_code(id, None),
            SetupRequest::SystemCheck => {
                let (scripts, dir) = (self.services.scripts.clone(), self.services.scripts_dir.clone());
                self.job("system-check", move |_| {
                    let reply = match crate::setup::system_check(scripts.as_ref(), dir.as_deref()) {
                        Ok(list) => DaemonMessage::setup_ok(id, &list),
                        Err(e) => DaemonMessage::setup_failed(id, e),
                    };
                    JobDone { messages: vec![reply], ..JobDone::default() }
                });
            }
            SetupRequest::Install { installer } => {
                let (scripts, dir) = (self.services.scripts.clone(), self.services.scripts_dir.clone());
                self.log(format!("setup: installing {installer:?}"));
                self.job("install", move |outbox| {
                    let mut progress = |event: SetupEvent| {
                        let _ = outbox.send(DaemonMessage::SetupEvent { event });
                    };
                    let result = crate::setup::install(scripts.as_ref(), dir.as_deref(), installer, &mut progress);
                    let browser = matches!(
                        installer,
                        launcher_core::protocol::InstallChoice::Brave | launcher_core::protocol::InstallChoice::Chrome
                    );
                    JobDone {
                        rescan_browsers: browser && result.ok,
                        messages: vec![DaemonMessage::setup_ok(id, &result)],
                        ..JobDone::default()
                    }
                });
            }
            SetupRequest::OpenDriverHelp => {
                let (scripts, dir) = (self.services.scripts.clone(), self.services.scripts_dir.clone());
                self.job("driver-help", move |_| {
                    let reply = match crate::setup::driver_help(scripts.as_ref(), dir.as_deref()) {
                        Ok(()) => DaemonMessage::setup_ok(id, &()),
                        Err(e) => DaemonMessage::setup_failed(id, e),
                    };
                    JobDone { messages: vec![reply], ..JobDone::default() }
                });
            }
            SetupRequest::InputDevices => {
                let devices = self.services.input.devices();
                self.send(DaemonMessage::setup_ok(id, &devices));
            }
            SetupRequest::InputTest { on } => {
                self.services.input.set_testing(on);
                self.send(ok_null(id));
            }
            SetupRequest::SaveInputMap { device_id, map } => {
                let reply = match crate::input::map::save_test_map(&paths, &device_id, &map) {
                    Ok(()) => {
                        self.services.input.request_reload();
                        self.send_input_map();
                        ok_null(id)
                    }
                    Err(e) => DaemonMessage::setup_failed(id, e),
                };
                self.send(reply);
            }
            SetupRequest::WeatherCountries => self.send(DaemonMessage::setup_ok(id, &weather::countries())),
            SetupRequest::WeatherPlaces { country, name } => {
                let get = self.services.http_get;
                self.job("weather-places", move |_| {
                    let reply = match weather::places_in_country(&country, name.as_deref(), get) {
                        Ok(places) => DaemonMessage::setup_ok(id, &places),
                        Err(e) => DaemonMessage::setup_failed(id, format!("The towns could not be loaded: {e}.")),
                    };
                    JobDone { messages: vec![reply], ..JobDone::default() }
                });
            }
            SetupRequest::SetWeatherPlace { place } => {
                self.config.weather = Some(weather::place_from_wire(&place));
                self.save_config_and_tell();
                self.send(ok_null(id));
            }
            SetupRequest::SetLook { shell, text_scale } => match theme::set_shell(&paths, &shell) {
                Ok(_) => {
                    self.reload();
                    self.config.text_scale = snap_text_scale(text_scale);
                    self.save_config_and_tell();
                    self.send_skin();
                    let display = self.display_message();
                    self.send(display);
                    self.send(ok_null(id));
                }
                Err(e) => self.send(DaemonMessage::setup_failed(id, e)),
            },
            SetupRequest::TvAccount { action } => {
                if action == TvAccountAction::OpenSettings
                    && let Err(e) = self.services.scripts.open("ms-settings:otherusers")
                {
                    return self.send(DaemonMessage::setup_failed(id, e));
                }
                let facts = self.handler.facts();
                let status = TvAccountStatus {
                    exists: facts.tv_account_is_standard,
                    name: std::env::var("USERNAME").ok().filter(|_| facts.tv_account_is_standard),
                };
                self.send(DaemonMessage::setup_ok(id, &status));
            }
            SetupRequest::SelfTest { app_id } => {
                if self.self_test.is_some() {
                    return self.send(DaemonMessage::setup_failed(id, "Another test is still running."));
                }
                if *self.session.state() != State::Home {
                    return self.send(DaemonMessage::setup_failed(id, "Another app is still open."));
                }
                self.last_failure = None;
                match self.launch(&app_id, now) {
                    Ok(()) => self.self_test = Some(SelfTest { id, app: app_id, since: now, returning: false }),
                    Err(e) => self.send(DaemonMessage::setup_failed(id, e)),
                }
                // A start that failed at once is reported on the next tick.
            }
            SetupRequest::JellyfinDiscover => {
                let net = self.services.network.clone();
                self.job("jellyfin-discover", move |_| {
                    let reply = match crate::jellyfin::discover(net.as_ref()) {
                        Ok(servers) => DaemonMessage::setup_ok(id, &servers),
                        Err(e) => DaemonMessage::setup_failed(id, e),
                    };
                    JobDone { messages: vec![reply], ..JobDone::default() }
                });
            }
            SetupRequest::JellyfinCheck { address } => {
                let net = self.services.network.clone();
                self.job("jellyfin-check", move |_| {
                    let result = crate::jellyfin::check(net.as_ref(), &address);
                    JobDone { messages: vec![DaemonMessage::setup_ok(id, &result)], ..JobDone::default() }
                });
            }
        }
    }
}
