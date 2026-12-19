//! Step 9: the launch-and-return self-test for each app (`selfTest`, one
//! after another), then a plain summary of what is ready and what was
//! skipped (setup/steps/FinalCheck.tsx).

use std::collections::VecDeque;

use launcher_core::protocol::{SelfTestResult, SetupRequest};
use serde_json::Value;

use super::{NORMAL, Show, Step, line, row};
use crate::SetupPair;
use crate::screens::setup::progress::{Progress, SKIPPED, STEPS};
use crate::screens::setup::starters::{find, name_of};
use crate::screens::setup::wiz::{Nav, Wiz, model, parse, strings};

fn component_name(id: &str) -> String {
    match id {
        "webview2" => "WebView2",
        "browser" => "Web browser",
        "stremioService" => "Stremio Service",
        "mpv" => "mpv player",
        "vacuumTube" => "VacuumTube",
        "backWhenTv" => "BackWhenTV",
        "graphicsDriver" => "Graphics driver",
        other => other,
    }
    .to_string()
}

/// A line of "Still to do": what, and its state.
pub type Todo = (String, String);

fn todo(name: impl Into<String>, state: impl Into<String>) -> Todo {
    (name.into(), state.into())
}

/// The summary: plain lines for what is ready, and what is left to do as a
/// list (the name, then its state).
pub fn summarise(p: &Progress) -> (Vec<String>, Vec<Todo>) {
    let mut ready = Vec::new();
    let mut skipped = Vec::new();
    for (step, title) in STEPS.iter().filter(|(s, _)| *s != "finalCheck") {
        match p.step_state(step) {
            Some(SKIPPED) => skipped.push(todo(*title, "Skipped")),
            None => skipped.push(todo(*title, "Not done yet")),
            _ => {}
        }
    }
    if p.admin_code_set {
        ready.push("The settings code is set.".into());
    } else {
        skipped.push(todo("Settings code", "Not set yet"));
    }
    for (id, outcome) in &p.components {
        let name = component_name(id);
        if outcome == "present" || outcome == "installed" {
            ready.push(format!("{name} is ready."));
        } else {
            let why = if outcome == "failed" { "Could not be added" } else { "Skipped" };
            skipped.push(todo(name, why));
        }
    }
    if let Some(w) = &p.weather {
        ready.push(format!("Weather for {}.", w.name));
    }
    for id in &p.apps {
        let test = p.self_test.get(id);
        let sign_in = p.sign_in.get(id).map(String::as_str);
        let needs = find(id).is_some_and(|s| s.sign_in);
        let name = name_of(id);
        if id == "jellyfin" && p.jellyfin.is_none() {
            skipped.push(todo("Jellyfin", "No server chosen yet"));
        } else if test.is_some_and(|t| !t.ok) {
            skipped.push(todo(name, "Did not pass the check"));
        } else if needs && sign_in == Some("notKept") {
            skipped.push(todo(name, "The sign-in does not stay"));
        } else if needs && matches!(sign_in, Some("skipped") | None) {
            skipped.push(todo(name, "Not signed in"));
        } else {
            ready.push(format!("{name} is ready."));
        }
    }
    for (device, buttons) in &p.input {
        let bad = buttons.values().filter(|b| *b == "skipped").count();
        if bad > 0 {
            let who = if device == "mouse" { "Mouse" } else { "A remote or controller" };
            skipped.push(todo(who, format!("{bad} button{} did not work", if bad > 1 { "s" } else { "" })));
        }
    }
    if p.startup.autolaunch == Some(true) {
        ready.push("Tenfoot starts by itself.".into());
    } else {
        skipped.push(todo("Start Tenfoot by itself", "Off"));
    }
    if p.add_own {
        ready.push("Next: add your own apps.".into());
    }
    (ready, skipped)
}

/// The apps to check: Jellyfin has no tile until its server is chosen.
fn apps(p: &Progress) -> Vec<String> {
    p.apps.iter().filter(|id| *id != "jellyfin" || p.jellyfin.is_some()).cloned().collect()
}

#[derive(Default)]
pub struct FinalCheck {
    running: Option<String>,
    queue: VecDeque<String>,
}

impl FinalCheck {
    fn run_next(&mut self, w: &mut Wiz) {
        self.running = self.queue.pop_front();
        if let Some(app_id) = &self.running {
            w.request(SetupRequest::SelfTest { app_id: app_id.clone() });
        }
    }
}

impl Step for FinalCheck {
    fn start(&mut self, w: &mut Wiz) {
        if !apps(w.progress).is_empty() {
            w.soft_focus("final-run");
        }
    }

    fn select(&mut self, w: &mut Wiz, item: &str) {
        if item == "final-run" && self.running.is_none() {
            self.queue = apps(w.progress).into();
            self.run_next(w);
        }
    }

    fn reply(&mut self, w: &mut Wiz, request: &SetupRequest, result: Result<Value, String>) {
        let SetupRequest::SelfTest { app_id } = request else { return };
        let r = match parse::<SelfTestResult>(result) {
            Ok(r) => r,
            Err(message) => SelfTestResult { app_id: app_id.clone(), ok: false, message },
        };
        let id = app_id.clone();
        w.update(|p| {
            p.self_test.insert(id, r);
        });
        self.run_next(w);
        if self.running.is_none() {
            w.focus(&format!("{}-next", w.progress.current));
        }
    }

    fn can_next(&self, _p: &Progress) -> bool {
        self.running.is_none()
    }

    fn next_label(&self) -> &'static str {
        "Start using Tenfoot"
    }

    fn next(&mut self, w: &mut Wiz) -> bool {
        w.nav = Some(Nav::Complete);
        true
    }

    fn show(&self, s: &Show) {
        s.state.set_intro(strings(&["Tenfoot opens each app and comes back, to check that everything works.".into()]));
        let list = apps(s.progress);
        if !list.is_empty() && self.running.is_none() {
            let text = if s.progress.self_test.is_empty() { "Check the apps" } else { "Check the apps again" };
            s.state.set_run_text(text.into());
        }
        if let Some(r) = &self.running {
            s.state.set_lines(model(vec![line(format!("Checking {}…", name_of(r)), NORMAL)]));
        }
        let rows = list
            .iter()
            .map(|id| {
                let result = s.progress.self_test.get(id);
                let mut r = row(name_of(id));
                r.state = match result {
                    Some(t) => t.message.clone(),
                    None if self.running.as_deref() == Some(id.as_str()) => "Checking…".into(),
                    None => "Not checked yet.".into(),
                }
                .into();
                r.warn = result.is_some_and(|t| !t.ok);
                r
            })
            .collect();
        s.state.set_rows(model(rows));
        let (ready, todo) = summarise(s.progress);
        s.state.set_todo_note(!todo.is_empty());
        s.state.set_ready(strings(&ready));
        s.state.set_todo(model(
            todo.into_iter().map(|(name, state)| SetupPair { name: name.into(), state: state.into() }).collect(),
        ));
    }
}
