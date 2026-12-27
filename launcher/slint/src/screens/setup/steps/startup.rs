//! Step 8: starting up (setup/steps/Startup.tsx). Autolaunch (the existing
//! `autolaunch` message), the automatic sign-in helper (opens the Windows
//! screen; no passwords stored) and an optional TV account (opens Windows
//! account settings). Shell mode is deliberately not offered here.

use std::time::Duration;

use launcher_core::config::ScreenMode;
use launcher_core::protocol::{
    AutolaunchRequest, AutolaunchStatus, DaemonMessage, SetupRequest, TvAccountAction, TvAccountStatus, UiMessage,
    UpdateRequest,
};
use serde_json::Value;

use super::{NORMAL, Show, Step, act, line, row};
use crate::SetupAct;
use crate::screens::setup::wiz::{Wiz, model, parse, strings};

/// How long to wait for the daemon's `autolaunch` answer.
const ANSWER_WITHIN: Duration = Duration::from_secs(30);

#[derive(Default)]
pub struct Startup {
    status: Option<AutolaunchStatus>,
    /// Waiting for an `autolaunch` answer (round number for its timeout).
    waiting: Option<u64>,
    rounds: u64,
    busy: bool,
    account: Option<TvAccountStatus>,
}

impl Startup {
    fn ask(&mut self, w: &mut Wiz, request: AutolaunchRequest) {
        self.rounds += 1;
        self.waiting = Some(self.rounds);
        w.timer(ANSWER_WITHIN, self.rounds);
        w.send(UiMessage::Autolaunch(request));
    }

    fn answered(&mut self, w: &mut Wiz, status: Option<AutolaunchStatus>) {
        self.waiting = None;
        if self.busy {
            let enabled = status.as_ref().map(|s| s.enabled);
            w.update(|p| p.startup.autolaunch = enabled);
            self.busy = false;
        }
        self.status = status;
    }
}

impl Step for Startup {
    fn start(&mut self, w: &mut Wiz) {
        self.ask(w, AutolaunchRequest::Status);
        w.send(UiMessage::Update(UpdateRequest::Status));
        w.request(SetupRequest::TvAccount { action: TvAccountAction::Status });
    }

    fn select(&mut self, w: &mut Wiz, item: &str) {
        match item {
            "startup-autolaunch" => {
                let Some(status) = &self.status else { return };
                if self.busy {
                    return;
                }
                let enable = !status.enabled;
                self.busy = true;
                self.ask(w, if enable { AutolaunchRequest::Enable } else { AutolaunchRequest::Disable });
            }
            // Saturday item 12: the daily update check, asked here once.
            "startup-updates" => {
                let on = w.ctx.shared.update.as_ref().is_some_and(|u| u.automatic);
                w.send(UiMessage::Update(UpdateRequest::Settings { automatic: !on }));
            }
            // Saturday item 1: shared PC or TV box, asked in Setup.
            "startup-shared" | "startup-tvbox" => {
                let mode = if item == "startup-tvbox" { ScreenMode::TvBox } else { ScreenMode::SharedPc };
                w.send(UiMessage::ScreenMode { mode });
            }
            "startup-signin" => {
                w.send(UiMessage::Autolaunch(AutolaunchRequest::OpenSignInSettings));
                w.update(|p| p.startup.sign_in_helper_opened = true);
            }
            "startup-account" => {
                w.request(SetupRequest::TvAccount { action: TvAccountAction::OpenSettings });
                w.update(|p| p.startup.tv_account_opened = true);
            }
            _ => {}
        }
    }

    fn reply(&mut self, _w: &mut Wiz, request: &SetupRequest, result: Result<Value, String>) {
        if matches!(request, SetupRequest::TvAccount { action: TvAccountAction::Status }) {
            self.account = parse(result).ok();
        }
    }

    fn daemon(&mut self, w: &mut Wiz, message: &DaemonMessage) {
        if let DaemonMessage::Autolaunch { status } = message
            && self.waiting.is_some()
        {
            self.answered(w, Some(status.clone()));
        }
    }

    fn timer(&mut self, w: &mut Wiz, tag: u64) {
        if self.waiting == Some(tag) {
            self.answered(w, None);
        }
    }

    fn show(&self, s: &Show) {
        s.state.set_intro(strings(&["Choose what happens when this PC is switched on.".into()]));
        let enabled = self.status.as_ref().is_some_and(|st| st.enabled);
        let mut auto = row("Start Tenfoot by itself");
        auto.about = "Tenfoot opens on its own when this PC starts. Recommended.".into();
        auto.state = if self.status.is_none() {
            "Checking…"
        } else if enabled {
            "On"
        } else {
            "Off"
        }
        .into();
        auto.actions = model(vec![SetupAct {
            pressed: enabled,
            disabled: self.busy || self.status.is_none(),
            ..act("startup-autolaunch", if enabled { "Turn off" } else { "Turn on" })
        }]);
        let mut sign_in =
            row(if cfg!(windows) { "Sign in to Windows by itself" } else { "Sign in to this PC by itself" });
        sign_in.about = "So nobody has to type a password when the TV starts. Tenfoot opens the right Windows screen; \
finish it there with a keyboard. Tenfoot never keeps the password."
            .into();
        if self.status.as_ref().and_then(|st| st.auto_sign_in) == Some(true) {
            sign_in.state = "Already on.".into();
        }
        sign_in.actions = model(vec![act("startup-signin", "Open the Windows screen")]);
        let mut account = row("A separate account for the TV (optional)");
        account.about = "Keeps the TV apart from your own files and settings. You set it up in Windows.".into();
        if let Some(a) = self.account.as_ref().filter(|a| a.exists) {
            account.state = match &a.name {
                Some(name) => format!("There is already a TV account: {name}."),
                None => "There is already a TV account.".into(),
            }
            .into();
        }
        account.actions = model(vec![act("startup-account", "Open Windows accounts")]);
        let mut screen = row("When another program comes in front");
        screen.about = "On a shared PC, Tenfoot lets it be. On a TV box, Tenfoot keeps itself and its apps in \
front; Alt+Tab or Ctrl+Alt+D still reaches the desktop."
            .into();
        let tv_box = s.shared.screen_mode == Some(ScreenMode::TvBox);
        screen.actions = model(vec![
            SetupAct { pressed: !tv_box, ..act("startup-shared", "Let it stay") },
            SetupAct { pressed: tv_box, ..act("startup-tvbox", "Keep Tenfoot in front") },
        ]);
        let mut updates = row("Check for Tenfoot updates every day");
        updates.about = "Tenfoot looks for a new version once a day and says when one is ready. \
Nothing installs until you choose it in Settings, Updates."
            .into();
        let update = s.shared.update.as_ref();
        let checking = update.is_some_and(|u| u.automatic);
        updates.state = match update {
            None => "Checking…",
            Some(_) if checking => "On",
            Some(_) => "Off",
        }
        .into();
        updates.actions = model(vec![SetupAct {
            pressed: checking,
            disabled: update.is_none_or(|u| !u.can_update),
            ..act("startup-updates", if checking { "Turn off" } else { "Turn on" })
        }]);
        if update.is_some_and(|u| !u.can_update) {
            updates.state = "This copy of Tenfoot cannot update itself.".into();
        }
        if cfg!(windows) {
            s.state.set_rows(model(vec![auto, screen, sign_in, updates, account]));
        } else {
            // Every desktop keeps these two in a place of its own.
            sign_in.about = "So nobody has to type a password when the TV starts. Turn on automatic sign-in in this \
PC’s own settings, under Users. Tenfoot never keeps the password."
                .into();
            sign_in.actions = model(Vec::new());
            s.state.set_rows(model(vec![auto, screen, sign_in, updates]));
        }
        if s.progress.startup.sign_in_helper_opened {
            s.state.set_lines(model(vec![line(
                "When you are done in Windows, come back here with the Home button.",
                NORMAL,
            )]));
        }
    }
}
