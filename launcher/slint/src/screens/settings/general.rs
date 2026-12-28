//! General: start-up, the screen, the weather, how each app fills the
//! screen and TV-only mode, plus the on-screen keyboard choice.

use super::*;

/// How long the start-up switch waits for Tenfoot's helper before it says
/// the helper is not answering.
const HELPER_WAIT: Duration = Duration::from_secs(10);

impl Settings {
    // ----- General -----

    pub(super) fn open_general(&mut self, ctx: &mut Ctx) {
        self.town.clear();
        self.places.clear();
        self.checks = None;
        let s = state(ctx);
        s.set_weather_status("".into());
        self.apps = Some(load_apps(ctx));
        self.fullscreen_saving = false;
        self.show_display(ctx);
        self.show_weather(ctx);
        self.show_town(ctx);
        self.show_apps(ctx);
        self.show_shell(ctx);
        self.show_autolaunch(ctx);
        self.show(ctx, GENERAL);
        ctx.push_back(GENERAL);
        ctx.focus_item("settings-back");
        // A TV has neither, and no rows for them.
        if cfg!(target_os = "android") {
            return;
        }
        ctx.send(UiMessage::Autolaunch(AutolaunchRequest::Status));
        ctx.send(UiMessage::ShellMode(ShellModeRequest::Status));
        // "Waiting…" is not for ever: with no answer, the switch says what to do.
        if self.autolaunch.is_none() {
            let weak = ctx.ui.as_weak();
            Timer::single_shot(HELPER_WAIT, move || {
                let Some(ui) = weak.upgrade() else { return };
                let s = ui.global::<SettingsState>();
                if !s.get_autolaunch_known() {
                    s.set_autolaunch_silent(true);
                }
            });
        }
    }

    /// Close Tenfoot asks first, the focus on Keep Tenfoot open.
    pub(super) fn ask_close(&mut self, ctx: &mut Ctx) {
        self.show(ctx, CLOSE_ASK);
        ctx.push_back(CLOSE_ASK);
        ctx.focus_item(CLOSE_NO);
    }

    /// Back to General from the question, on Close Tenfoot.
    pub(super) fn keep_open(&mut self, ctx: &mut Ctx) {
        ctx.pop_back(CLOSE_ASK);
        self.show(ctx, GENERAL);
        ctx.focus_item("general-exit");
    }

    pub(super) fn leave_general(&mut self, ctx: &mut Ctx) {
        self.countdown = None;
        ctx.pop_back(GENERAL);
        self.show(ctx, "list");
        ctx.focus_item("settings-general");
    }

    // ----- The on-screen keyboard -----

    /// The choice made here until the daemon confirms it, else the saved one.
    pub(super) fn show_keyboard(&self, ctx: &Ctx) {
        state(ctx).set_keyboard(keyboard::value_of(self.keyboard.unwrap_or(ctx.shared.keyboard)).into());
    }

    /// The look in use, by name: the "Look and colors" row's value.
    pub(super) fn show_look(&self, ctx: &Ctx) {
        let name = launcher_core::theme::find_shell(&ctx.shared.home).map_or_else(String::new, |s| s.name);
        state(ctx).set_look_name(name.into());
    }

    pub(super) fn choose_keyboard(&mut self, ctx: &mut Ctx, value: &str) {
        if let Some(choice) = keyboard::from_value(value) {
            self.keyboard = Some(choice);
            self.show_keyboard(ctx);
            ctx.send(UiMessage::UiSettings {
                on_screen_keyboard: Some(choice),
                home_widgets: None,
                code_asks: None,
                show_now_playing: None,
                ui_sounds: None,
            });
        }
    }

    pub(super) fn show_display(&self, ctx: &Ctx) {
        let s = state(ctx);
        let d = ctx.shared.display;
        let words = text_size_words(d.text_scale);
        let short = words.split_once(" (the usual size)").map_or(words.as_str(), |_| "Normal");
        s.set_text_scale_short(short.into());
        s.set_text_scale(words.into());
        s.set_lite(d.lite);
        s.set_reduce_motion(d.reduce_motion);
        s.set_sounds(self.sounds.unwrap_or(ctx.shared.ui_sounds));
    }

    pub(super) fn show_weather(&self, ctx: &Ctx) {
        let weather: Option<&UiWeather> = ctx.shared.weather.as_ref();
        let s = state(ctx);
        s.set_weather_now(match weather {
            Some(w) => format!("Now showing: {}", w.place).into(),
            None => "No place chosen yet.".into(),
        });
        s.set_weather_place(weather.map_or("", |w| w.place.as_str()).into());
        let unit = self.unit.clone().unwrap_or_else(|| {
            if weather.is_some_and(|w| w.unit == "C") { "celsius".into() } else { "fahrenheit".into() }
        });
        s.set_unit(unit.into());
    }

    pub(super) fn show_town(&self, ctx: &Ctx) {
        let s = state(ctx);
        s.set_town(self.town.as_str().into());
        let places = self
            .places
            .iter()
            .map(|p| {
                let detail: Vec<&str> =
                    [p.region.as_str(), p.country.as_str()].into_iter().filter(|x| !x.is_empty()).collect();
                PlaceData { name: p.name.as_str().into(), detail: detail.join(", ").into() }
            })
            .collect();
        s.set_places(model(places));
    }

    pub(super) fn show_apps(&self, ctx: &Ctx) {
        let s = state(ctx);
        s.set_apps_loaded(self.apps.is_some());
        let apps = self
            .apps
            .iter()
            .flatten()
            .map(|a| AppModeData {
                id: a.id.as_str().into(),
                name: a.name.as_str().into(),
                mode: mode_name(a.fullscreen).into(),
            })
            .collect();
        s.set_apps(model(apps));
    }

    pub(super) fn show_autolaunch(&self, ctx: &Ctx) {
        let s = state(ctx);
        s.set_autolaunch_known(self.autolaunch.is_some());
        s.set_autolaunch_silent(false);
        s.set_autolaunch_on(self.autolaunch.as_ref().is_some_and(|a| a.enabled));
        let sign_in = match self.autolaunch.as_ref().and_then(|a| a.auto_sign_in) {
            Some(true) => "This PC signs in by itself.",
            Some(false) => "This PC still asks for a password when it starts.",
            None => "",
        };
        s.set_sign_in(sign_in.into());
    }

    pub(super) fn show_shell(&self, ctx: &Ctx) {
        let s = state(ctx);
        let shell = match &self.shell {
            Some(ShellModeStatus::PendingConfirm { .. }) => "pending",
            Some(ShellModeStatus::On { .. }) => "on",
            _ if ctx.shared.offline || days_of_use(ctx) < SHELL_MODE_AFTER_DAYS => "later",
            _ => "off",
        };
        s.set_shell(shell.into());
        s.set_seconds_left(self.seconds_left() as i32);
        let checks = self.checks.as_deref().unwrap_or_default();
        s.set_checked(self.checks.is_some());
        s.set_checks(model(
            checks
                .iter()
                .map(|c| CheckData {
                    ok: c.ok,
                    message: c.message.as_str().into(),
                    fix: c.how_to_fix.as_deref().unwrap_or("").into(),
                })
                .collect(),
        ));
        s.set_checks_passed(!checks.is_empty() && checks.iter().all(|c| c.ok));
    }

    pub(super) fn seconds_left(&self) -> u64 {
        let Some(deadline) = self.deadline else { return 0 };
        let left = deadline.saturating_duration_since(Instant::now());
        let whole = left.as_secs() + u64::from(left.subsec_nanos() > 0);
        match &self.shell {
            Some(ShellModeStatus::PendingConfirm { seconds_left, .. }) => whole.min(u64::from(*seconds_left)),
            _ => whole,
        }
    }

    /// The countdown runs only while "keep these changes?" waits (nothing
    /// runs when nothing changes).
    pub(super) fn run_countdown(&mut self, ctx: &Ctx) {
        let Some(deadline) = self.deadline else {
            self.countdown = None;
            return;
        };
        let timer = Timer::default();
        let ui = ctx.ui.as_weak();
        timer.start(TimerMode::Repeated, Duration::from_secs(1), move || {
            if let Some(ui) = ui.upgrade() {
                let left = deadline.saturating_duration_since(Instant::now());
                let whole = left.as_secs() + u64::from(left.subsec_nanos() > 0);
                let s = ui.global::<SettingsState>();
                s.set_seconds_left((whole as i32).min(s.get_seconds_left()));
            }
        });
        self.countdown = Some(timer);
    }

    pub(super) fn search(&mut self, ctx: &mut Ctx) {
        let name = self.town.trim().to_string();
        let status = if name.is_empty() {
            "Type the name of a town first."
        } else {
            ctx.send(UiMessage::Weather(WeatherRequest::Search { name, country: None }));
            self.searching = true;
            "Looking…"
        };
        state(ctx).set_weather_status(status.into());
    }

    pub(super) fn choose_place(&mut self, ctx: &mut Ctx, index: usize) {
        let Some(place) = self.places.get(index).cloned() else { return };
        let status = format!("The weather is now for {}.", place.name);
        ctx.send(UiMessage::Weather(WeatherRequest::Set { place }));
        self.places.clear();
        self.show_town(ctx);
        state(ctx).set_weather_status(status.into());
        ctx.focus_item("general-weather-find");
    }

    /// Shown at once; the app's file is re-read when the daemon says it
    /// changed, or when it refuses the change (`reload_apps`).
    pub(super) fn choose_fullscreen(&mut self, ctx: &mut Ctx, app_id: &str, mode: &str) {
        let Some(mode) = mode_from(mode) else { return };
        let Some(app) = self.apps.iter_mut().flatten().find(|a| a.id == app_id) else { return };
        app.fullscreen = mode;
        let app = Box::new(app.clone());
        self.fullscreen_saving = true;
        ctx.send(UiMessage::SaveApp { app });
        self.show_apps(ctx);
    }

    pub(super) fn general_select(&mut self, ctx: &mut Ctx, item: &str) {
        let d = ctx.shared.display;
        let display = |text_scale, reduce_motion, lite| UiMessage::Display { text_scale, reduce_motion, lite };
        match item {
            "settings-back" => self.leave_general(ctx),
            TOWN_FIELD => ctx.request_text(TextRequest {
                key: TOWN_FIELD.into(),
                mode: TextMode::Text,
                title: "Town or city".into(),
                initial: self.town.clone(),
                max_len: None,
            }),
            "general-autolaunch" => {
                let on = self.autolaunch.as_ref().is_some_and(|a| a.enabled);
                let request = if on { AutolaunchRequest::Disable } else { AutolaunchRequest::Enable };
                ctx.send(UiMessage::Autolaunch(request));
            }
            "general-signin" => ctx.send(UiMessage::Autolaunch(AutolaunchRequest::OpenSignInSettings)),
            "power-open" => {
                self.power_from_general = true;
                self.power_menu(ctx);
                ctx.push_back("power");
            }
            "general-timer" => {
                self.timer_from_power = state(ctx).get_view() == EXIT;
                self.show(ctx, "timer");
                ctx.push_back("timer");
                ctx.focus_item("timer-back");
            }
            "timer-back" => self.leave_timer(ctx),
            "timer-screen" => ctx.send(UiMessage::SleepScreenOnly { on: !state(ctx).get_screen_only() }),
            "timer-off" | "timer-30" | "timer-60" | "timer-90" => {
                ctx.send(UiMessage::SleepTimer { minutes: item[6..].parse().ok() });
                self.leave_timer(ctx);
            }
            "general-wake" => ctx.send(UiMessage::HomeAfterWake { on: !state(ctx).get_wake() }),
            "general-backup" => ctx.pick("general-backup", "Save a backup", BrowseWant::Folder),
            "general-restore" => ctx.pick("general-restore", "Restore a backup", BrowseWant::Folder),
            "general-phone" => {
                self.show(ctx, "phone");
                ctx.push_back("phone");
                ctx.focus_item("phone-back");
            }
            "phone-back" => self.leave_phone(ctx),
            "phone-yes" | "phone-no" => self.phones_select(ctx, item),
            _ if item.starts_with("phones-") => self.phones_select(ctx, item),
            "phone-switch" => {
                let on = state(ctx).get_phone_url().is_empty();
                ctx.send(UiMessage::PhoneRemote { on });
            }
            "general-exit" => self.ask_close(ctx),
            CLOSE_NO => self.keep_open(ctx),
            CLOSE_YES => {
                self.keep_open(ctx);
                ctx.send(UiMessage::ExitToDesktop);
            }
            "general-desktop" => ctx.send(UiMessage::GoToDesktop),
            "general-screen-sharedPc" => ctx.send(UiMessage::ScreenMode { mode: ScreenMode::SharedPc }),
            "general-screen-tvBox" => ctx.send(UiMessage::ScreenMode { mode: ScreenMode::TvBox }),
            "general-lite" => ctx.send(display(None, None, Some(!d.lite))),
            "general-motion" => ctx.send(display(None, Some(!d.reduce_motion), None)),
            MUSIC_FOLDER => ctx.pick(MUSIC_FOLDER, "Choose the music folder", BrowseWant::Folder),
            "general-sounds" => {
                // From the switch as shown, so a second quick press turns it back.
                let on = !self.sounds.unwrap_or(ctx.shared.ui_sounds);
                self.sounds = Some(on);
                ctx.send(UiMessage::UiSettings {
                    on_screen_keyboard: None,
                    home_widgets: None,
                    code_asks: None,
                    show_now_playing: None,
                    ui_sounds: Some(on),
                });
                state(ctx).set_sounds(on);
            }
            "general-weather-find" => self.search(ctx),
            "general-shell-keep" => ctx.send(UiMessage::ShellMode(ShellModeRequest::Confirm)),
            "general-shell-revert" | "general-shell-off" => ctx.send(UiMessage::ShellMode(ShellModeRequest::Disable)),
            "general-shell-check" => ctx.send(UiMessage::ShellMode(ShellModeRequest::SelfCheck)),
            "general-shell-on" => ctx.send(UiMessage::ShellMode(ShellModeRequest::Enable)),
            // One step at a time; the daemon's `display` redraws every screen at once.
            "general-text-smaller" | "general-text-bigger" => {
                let scale = step_text_scale(d.text_scale, item.ends_with("bigger"));
                if scale != snap_text_scale(d.text_scale) {
                    ctx.send(display(Some(scale), None, None));
                }
            }
            _ => {
                if let Some(unit) = item.strip_prefix("general-unit-") {
                    let unit = match unit {
                        "celsius" => launcher_core::config::TemperatureUnit::Celsius,
                        "fahrenheit" => launcher_core::config::TemperatureUnit::Fahrenheit,
                        _ => return,
                    };
                    let name =
                        if unit == launcher_core::config::TemperatureUnit::Celsius { "celsius" } else { "fahrenheit" };
                    self.unit = Some(name.into());
                    state(ctx).set_unit(name.into());
                    ctx.send(UiMessage::Weather(WeatherRequest::Unit { unit }));
                } else if let Some(i) = item.strip_prefix("general-weather-place-").and_then(|i| i.parse().ok()) {
                    self.choose_place(ctx, i);
                } else if let Some((app_id, mode)) = fullscreen_choice(item) {
                    let app_id = app_id.to_string();
                    self.choose_fullscreen(ctx, &app_id, mode);
                }
            }
        }
    }
}
