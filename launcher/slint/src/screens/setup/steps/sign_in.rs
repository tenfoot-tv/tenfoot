//! Step 6: sign in once per service (setup/steps/SignIn.tsx). Open the app
//! (the existing `launch` message), sign in, press Home; then open it again
//! and ask whether the sign-in stayed. Jellyfin first needs its server: found
//! on the network (`jellyfinDiscover`) or typed in (`jellyfinCheck`); its
//! tile is saved then (`saveApp`).

use std::collections::HashMap;
use std::time::Duration;

use launcher_core::protocol::{DaemonMessage, JellyfinCheck, JellyfinServer, SessionState, SetupRequest, UiMessage};
use serde_json::Value;

use super::{NORMAL, Show, Step, WARNING, act, line, primary, row};
use crate::SetupAct;
use crate::screens::setup::progress::Progress;
use crate::screens::setup::starters::{find, name_of, normalise_jellyfin_address, starter_app};
use crate::screens::setup::wiz::{Wiz, model, parse, strings};
use crate::screens::{TextMode, TextRequest};

/// Signing in can take a while; after this the wizard stops waiting.
const OPEN_FOR: Duration = Duration::from_secs(30 * 60);
const MAX_TYPED: usize = 120;
/// The Jellyfin address field (a text field: OK asks the core for the text).
const ADDRESS_FIELD: &str = "jellyfin-typed";

#[derive(Clone, Copy, PartialEq, Eq, Default)]
enum Phase {
    #[default]
    Idle,
    Open,
    SignedIn,
    Checking,
    Ask,
}

#[derive(Default)]
struct AppRow {
    phase: Phase,
    error: Option<String>,
}

/// An app opened for signing in, until the launcher is back home.
struct Opened {
    app_id: String,
    left: bool,
    after: Phase,
    round: u64,
}

#[derive(Clone, Copy, PartialEq, Eq, Default)]
enum JfPhase {
    #[default]
    Idle,
    Searching,
    Typing,
    Checking,
}

#[derive(Default)]
struct Jellyfin {
    phase: JfPhase,
    servers: Option<Vec<JellyfinServer>>,
    typed: String,
    message: Option<String>,
}

#[derive(Default)]
pub struct SignIn {
    rows: HashMap<String, AppRow>,
    opened: Option<Opened>,
    rounds: u64,
    jellyfin: Jellyfin,
}

fn apps(p: &Progress) -> Vec<String> {
    p.apps.iter().filter(|id| find(id).is_some_and(|s| s.sign_in)).cloned().collect()
}

fn outcome_text(o: &str) -> &'static str {
    match o {
        "ok" => "Signed in, and it stays signed in.",
        "notKept" => "The sign-in did not stay. Try again and choose “Remember me” or “Stay signed in”.",
        _ => "Skipped.",
    }
}

impl SignIn {
    fn open(&mut self, w: &mut Wiz, app_id: &str, next: Phase, after: Phase) {
        let r = self.rows.entry(app_id.to_string()).or_default();
        r.error = None;
        r.phase = next;
        self.rounds += 1;
        self.opened = Some(Opened { app_id: app_id.to_string(), left: false, after, round: self.rounds });
        w.timer(OPEN_FOR, self.rounds);
        w.send(UiMessage::Launch { app_id: app_id.to_string() });
    }

    fn opened_done(&mut self, w: &mut Wiz, result: Result<(), String>) {
        let Some(o) = self.opened.take() else { return };
        let r = self.rows.entry(o.app_id.clone()).or_default();
        match result {
            Ok(()) => r.phase = o.after,
            Err(message) => {
                r.error = Some(message);
                r.phase = Phase::Idle;
            }
        }
        let focus = match r.phase {
            Phase::SignedIn => format!("signin-check-{}", o.app_id),
            Phase::Ask => format!("signin-yes-{}", o.app_id),
            _ => format!("signin-open-{}", o.app_id),
        };
        w.focus(&focus);
    }

    fn record(&mut self, w: &mut Wiz, app_id: &str, outcome: &str) {
        let (id, o) = (app_id.to_string(), outcome.to_string());
        w.update(|p| {
            p.sign_in.insert(id, o);
        });
        self.rows.entry(app_id.to_string()).or_default().phase = Phase::Idle;
        w.focus(&format!("signin-open-{app_id}"));
    }

    fn choose_server(&mut self, w: &mut Wiz, server: JellyfinServer) {
        let Some(starter) = find("jellyfin") else { return };
        let Some(app) = starter_app(starter, None, false, Some(&server)) else { return };
        w.send(UiMessage::SaveApp { app: Box::new(app) });
        w.update(|p| p.jellyfin = Some(server));
        self.jellyfin = Jellyfin::default();
        w.focus("signin-open-jellyfin");
    }

    fn leave_typing(&mut self, w: &mut Wiz) {
        self.jellyfin.phase = JfPhase::Idle;
        w.focus("jellyfin-type");
    }

    /// Ask the core for the address (its keyboard, the Windows one or a real keyboard).
    fn ask_address(&self, w: &mut Wiz) {
        w.focus(ADDRESS_FIELD);
        w.ctx.request_text(TextRequest {
            key: ADDRESS_FIELD.into(),
            mode: TextMode::Address,
            title: "Jellyfin server address".into(),
            initial: self.jellyfin.typed.clone(),
            max_len: None,
        });
    }

    fn check_typed(&mut self, w: &mut Wiz) {
        let Some(address) = normalise_jellyfin_address(&self.jellyfin.typed) else {
            self.jellyfin.message =
                Some("That does not look like an address. It is usually like 192.168.1.20:8096.".into());
            return;
        };
        self.jellyfin.message = None;
        self.jellyfin.phase = JfPhase::Checking;
        w.request(SetupRequest::JellyfinCheck { address });
    }

    fn app_row(&self, s: &Show, app_id: &str) -> crate::SetupRowData {
        let name = name_of(app_id);
        let state = self.rows.get(app_id);
        let phase = state.map(|r| r.phase).unwrap_or_default();
        let outcome = s.progress.sign_in.get(app_id).map(String::as_str);
        let text = match phase {
            Phase::Open => format!("{name} is open. Sign in there, then press Home."),
            Phase::SignedIn => "Now check that the sign-in stays.".into(),
            Phase::Checking => format!("{name} is open again. Look, then press Home."),
            Phase::Ask => format!("Were you still signed in to {name}?"),
            Phase::Idle => outcome.map_or_else(|| "Not signed in yet.".into(), |o| outcome_text(o).into()),
        };
        let mut actions: Vec<SetupAct> = Vec::new();
        match phase {
            Phase::Idle => {
                let open = if outcome == Some("ok") {
                    format!("Open {name} again")
                } else {
                    format!("Open {name} to sign in")
                };
                actions.push(act(format!("signin-open-{app_id}"), open));
                if outcome.is_none() {
                    actions.push(act(format!("signin-skip-{app_id}"), "Skip"));
                }
            }
            Phase::SignedIn => actions.push(primary(format!("signin-check-{app_id}"), "Check the sign-in")),
            Phase::Ask => {
                actions.push(primary(format!("signin-yes-{app_id}"), "Yes, still signed in"));
                actions.push(act(format!("signin-no-{app_id}"), "No"));
            }
            Phase::Open | Phase::Checking => {}
        }
        let mut r = row(name.clone());
        r.state = text.into();
        if let Some(e) = state.and_then(|r| r.error.as_ref()) {
            r.lines = model(vec![line(format!("{name} did not open: {e}"), WARNING)]);
        }
        r.actions = model(actions);
        r.columns = true;
        r
    }

    fn jellyfin_row(&self) -> crate::SetupRowData {
        let j = &self.jellyfin;
        let mut lines = Vec::new();
        match j.phase {
            JfPhase::Searching => lines.push(line("Looking for Jellyfin on this network…", NORMAL)),
            JfPhase::Checking => lines.push(line("Checking the address…", NORMAL)),
            _ => {}
        }
        if let Some(m) = &j.message {
            lines.push(line(m.clone(), WARNING));
        }
        let mut actions: Vec<SetupAct> = Vec::new();
        match j.phase {
            JfPhase::Idle => {
                for (i, server) in j.servers.iter().flatten().enumerate() {
                    actions.push(SetupAct {
                        detail: server.address.clone().into(),
                        choice: true,
                        ..act(format!("jellyfin-server-{i}"), server.name.clone())
                    });
                }
                let search = if j.servers.is_some() { "Look again" } else { "Find Jellyfin on this network" };
                actions.push(act("jellyfin-search", search));
                actions.push(act("jellyfin-type", "Type the address"));
            }
            JfPhase::Typing => {
                actions
                    .push(SetupAct { disabled: j.typed.is_empty(), ..primary("jellyfin-check", "Use this address") });
                actions.push(act("jellyfin-cancel", "Cancel"));
            }
            _ => {}
        }
        let mut r = row("Jellyfin");
        r.about = "First choose the Jellyfin server at home.".into();
        r.lines = model(lines);
        r.actions = model(actions);
        r.columns = true;
        if j.phase == JfPhase::Typing {
            r.keyboard = true;
            r.typed = j.typed.clone().into();
            r.typing_hint = "Type the server address, for example 192.168.1.20:8096.".into();
        }
        r
    }
}

impl Step for SignIn {
    fn start(&mut self, w: &mut Wiz) {
        if let Some(first) = apps(w.progress).first() {
            let id = if first == "jellyfin" && w.progress.jellyfin.is_none() {
                "jellyfin-search".to_string()
            } else {
                format!("signin-open-{first}")
            };
            w.soft_focus(&id);
        }
    }

    fn select(&mut self, w: &mut Wiz, item: &str) {
        if self.opened.is_some() {
            return;
        }
        if let Some(id) = item.strip_prefix("signin-open-") {
            self.open(w, id, Phase::Open, Phase::SignedIn);
        } else if let Some(id) = item.strip_prefix("signin-check-") {
            self.open(w, id, Phase::Checking, Phase::Ask);
        } else if let Some(id) = item.strip_prefix("signin-skip-") {
            self.record(w, id, "skipped");
        } else if let Some(id) = item.strip_prefix("signin-yes-") {
            self.record(w, id, "ok");
        } else if let Some(id) = item.strip_prefix("signin-no-") {
            self.record(w, id, "notKept");
        } else if item == "jellyfin-change" {
            w.update(|p| p.jellyfin = None);
            w.focus("jellyfin-search");
        } else if item == "jellyfin-search" {
            self.jellyfin.message = None;
            self.jellyfin.phase = JfPhase::Searching;
            w.request(SetupRequest::JellyfinDiscover);
        } else if item == "jellyfin-type" {
            self.jellyfin.phase = JfPhase::Typing;
            self.ask_address(w);
        } else if item == ADDRESS_FIELD {
            if self.jellyfin.phase == JfPhase::Typing {
                self.ask_address(w);
            }
        } else if item == "jellyfin-cancel" {
            self.leave_typing(w);
        } else if item == "jellyfin-check" {
            if !self.jellyfin.typed.is_empty() {
                self.check_typed(w);
            }
        } else if let Some(i) = item.strip_prefix("jellyfin-server-").and_then(|i| i.parse::<usize>().ok())
            && let Some(server) = self.jellyfin.servers.as_ref().and_then(|s| s.get(i)).cloned()
        {
            self.choose_server(w, server);
        }
    }

    /// The address from the core: shown as it is typed; Done checks it.
    fn text_entered(&mut self, w: &mut Wiz, key: &str, text: &str, done: bool) {
        if key != ADDRESS_FIELD || self.jellyfin.phase != JfPhase::Typing {
            return;
        }
        self.jellyfin.typed = text.chars().take(MAX_TYPED).collect();
        if done {
            if self.jellyfin.typed.trim().is_empty() {
                w.focus(ADDRESS_FIELD);
            } else {
                self.check_typed(w);
            }
        }
    }

    fn reply(&mut self, w: &mut Wiz, request: &SetupRequest, result: Result<Value, String>) {
        match request {
            SetupRequest::JellyfinDiscover if self.jellyfin.phase == JfPhase::Searching => {
                // A failed search says why (code-quality review #5); only a
                // search that worked and found nothing says none answered.
                let (found, why) = match parse::<Vec<JellyfinServer>>(result) {
                    Ok(found) => (found, None),
                    Err(e) => (Vec::new(), Some(format!("The search for Jellyfin did not finish: {e}"))),
                };
                if found.is_empty() {
                    let why = why.unwrap_or_else(|| "No Jellyfin server answered on this network.".into());
                    self.jellyfin.message = Some(format!("{why} You can type its address instead."));
                    w.focus("jellyfin-search");
                } else {
                    w.focus("jellyfin-server-0");
                }
                self.jellyfin.servers = Some(found);
                self.jellyfin.phase = JfPhase::Idle;
            }
            SetupRequest::JellyfinCheck { address } if self.jellyfin.phase == JfPhase::Checking => {
                match parse::<JellyfinCheck>(result) {
                    Ok(JellyfinCheck::Found { ok: true, server }) => {
                        self.choose_server(w, JellyfinServer { address: address.clone(), ..server });
                    }
                    Ok(JellyfinCheck::Failed { message, .. }) => {
                        self.jellyfin.message = Some(message);
                        self.jellyfin.phase = JfPhase::Typing;
                    }
                    Ok(JellyfinCheck::Found { .. }) | Err(_) => {
                        self.jellyfin.message = Some("Tenfoot’s helper did not answer.".into());
                        self.jellyfin.phase = JfPhase::Typing;
                    }
                }
            }
            _ => {}
        }
    }

    fn daemon(&mut self, w: &mut Wiz, message: &DaemonMessage) {
        let Some(o) = &mut self.opened else { return };
        match message {
            DaemonMessage::State { state: SessionState::Home } if o.left => self.opened_done(w, Ok(())),
            DaemonMessage::State { state } if !matches!(state, SessionState::Home) => o.left = true,
            DaemonMessage::LaunchFailed { app_id, message } if *app_id == o.app_id => {
                let message = message.clone();
                self.opened_done(w, Err(message));
            }
            _ => {}
        }
    }

    fn timer(&mut self, w: &mut Wiz, tag: u64) {
        if self.opened.as_ref().is_some_and(|o| o.round == tag) {
            self.opened_done(w, Err("Sign-in was not checked: the app did not come back. Press Home in the app, then try again.".into()));
        }
    }

    /// Back while the address field shows: leave it (the typed address stays).
    fn back(&mut self, w: &mut Wiz) -> bool {
        if self.jellyfin.phase != JfPhase::Typing {
            return false;
        }
        self.leave_typing(w);
        true
    }

    fn show(&self, s: &Show) {
        s.state.set_intro(strings(&[
            "Some apps need you to sign in once. Each app opens in turn: sign in, then press Home to come back here."
                .into(),
        ]));
        let list = apps(s.progress);
        if list.is_empty() {
            // A card, so the empty step does not look broken: its title says
            // the state, the line under it what to do.
            let mut empty = row("No apps need a sign-in");
            empty.about = "Choose apps in the step before, or choose Next.".into();
            s.state.set_rows(model(vec![empty]));
            return;
        }
        let rows = list
            .iter()
            .map(|id| {
                if id == "jellyfin" && s.progress.jellyfin.is_none() {
                    self.jellyfin_row()
                } else {
                    self.app_row(s, id)
                }
            })
            .collect();
        s.state.set_rows(model(rows));
        if list.iter().any(|id| id == "jellyfin")
            && let Some(server) = &s.progress.jellyfin
        {
            s.state.set_extra_id("jellyfin-change".into());
            s.state.set_extra_text(format!("Use a different Jellyfin server (now {})", server.address).into());
        }
    }
}
