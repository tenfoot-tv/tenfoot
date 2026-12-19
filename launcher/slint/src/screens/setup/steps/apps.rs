//! Step 5: starter apps (setup/steps/Apps.tsx). Each chosen app is saved
//! with the existing `saveApp` message when Next ("Add these apps") is
//! chosen; the daemon fetches each icon. Programs (VacuumTube, BackWhenTV)
//! must be installed first; BackWhenTV can use its website instead. YouTube
//! comes in two forms and only one is chosen. Jellyfin is saved in step 6,
//! once its server is picked. Trial apps are listed last.
//!
//! Messages: `setup systemCheck` (on arrival and after an install),
//! `setup install {installer}` (only when asked), `saveApp {app}` for each
//! chosen app but Jellyfin, and `setup saveProgress`. React sends no
//! `saveRows` here, and neither does this step.

use std::collections::BTreeSet;

use launcher_core::protocol::{ComponentId, ComponentStatus, InstallResult, SetupRequest, UiMessage};
use serde_json::Value;

use super::{NORMAL, Show, Step, WARNING, act, line, primary};
use crate::screens::setup::progress::{DONE, Progress};
use crate::screens::setup::starters::{Kind, STARTERS, Starter, installer_for, program_name, starter_app};
use crate::screens::setup::wiz::{Wiz, model, name_of, parse, strings};
use crate::{SetupChoice, SetupNotice};

pub struct Apps {
    components: Option<Vec<ComponentStatus>>,
    chosen: Option<BTreeSet<String>>,
    /// Starters that use their website because the program is not wanted or did not install.
    use_website: BTreeSet<String>,
    installing: Option<ComponentId>,
    /// Waiting for the check after an install.
    checking_after: bool,
    message: Option<String>,
}

impl Apps {
    pub fn new(p: &Progress) -> Apps {
        Apps {
            components: None,
            chosen: (!p.apps.is_empty()).then(|| p.apps.iter().cloned().collect()),
            use_website: BTreeSet::new(),
            installing: None,
            checking_after: false,
            message: None,
        }
    }

    fn component(&self, id: Option<ComponentId>) -> Option<&ComponentStatus> {
        let id = id?;
        self.components.iter().flatten().find(|c| c.id == id)
    }

    fn program_missing(&self, s: &Starter) -> bool {
        s.program().is_some() && !self.component(s.program()).is_some_and(|c| c.present)
    }

    fn is_chosen(&self, id: &str) -> bool {
        self.chosen.as_ref().is_some_and(|c| c.contains(id))
    }

    fn chosen_starters(&self) -> Vec<&'static Starter> {
        STARTERS.iter().filter(|s| self.is_chosen(s.id)).collect()
    }

    /// Chosen programs that are not installed and have no website chosen instead.
    fn blocked(&self) -> Vec<&'static Starter> {
        self.chosen_starters()
            .into_iter()
            .filter(|s| self.program_missing(s) && !self.use_website.contains(s.id))
            .collect()
    }

    fn toggle(&mut self, s: &Starter) {
        let chosen = self.chosen.get_or_insert_with(BTreeSet::new);
        if !chosen.remove(s.id) {
            // One YouTube only.
            for other in STARTERS.iter().filter(|o| o.group.is_some() && o.group == s.group) {
                chosen.remove(other.id);
            }
            chosen.insert(s.id.to_string());
        }
    }

    fn install(&mut self, w: &mut Wiz, s: &Starter) {
        let Some(program) = s.program() else { return };
        let Some(installer) = installer_for(program) else { return };
        self.installing = Some(program);
        self.message = None;
        w.request(SetupRequest::Install { installer });
    }

    fn card(&self, s: &Starter) -> SetupChoice {
        let chosen = self.is_chosen(s.id);
        let mut note = String::new();
        if let Some(h) = self.component(s.helper)
            && !h.present
        {
            note = "Needs Stremio Service, not added yet.".into();
        }
        if let Some(p) = self.component(s.program())
            && !p.present
        {
            note = if self.use_website.contains(s.id) {
                "Uses the website.".into()
            } else {
                format!("Needs {}, not added yet.", program_name(p.id))
            };
        }
        if s.trial {
            note = "May need a mouse.".into();
        }
        SetupChoice {
            id: format!("app-{}", s.id).into(),
            name: s.name.into(),
            detail: s.about.into(),
            warning: note.into(),
            mark: if chosen { "Chosen" } else { "Not chosen" }.into(),
            pressed: chosen,
            preview: -1,
            ..SetupChoice::default()
        }
    }
}

impl Step for Apps {
    fn start(&mut self, w: &mut Wiz) {
        w.request(SetupRequest::SystemCheck);
    }

    fn select(&mut self, w: &mut Wiz, item: &str) {
        if item == "app-add-own" {
            w.update(|p| p.add_own = !p.add_own);
        } else if let Some(id) = item.strip_prefix("app-") {
            if let Some(s) = STARTERS.iter().find(|s| s.id == id) {
                self.toggle(s);
            }
        } else if let Some(name) = item.strip_prefix("apps-install-") {
            if self.installing.is_none()
                && let Some(s) = self.blocked().into_iter().find(|s| s.program().is_some_and(|p| name_of(&p) == name))
            {
                self.install(w, s);
            }
        } else if let Some(id) = item.strip_prefix("apps-website-") {
            self.use_website.insert(id.to_string());
        }
    }

    fn reply(&mut self, w: &mut Wiz, request: &SetupRequest, result: Result<Value, String>) {
        match request {
            SetupRequest::SystemCheck => {
                // A failed check says why (code-quality review #5); only a
                // check that worked and found nothing is an empty list.
                let list: Vec<ComponentStatus> = parse(result).unwrap_or_else(|e| {
                    self.message = Some(format!("The check of this PC did not finish: {e}"));
                    Vec::new()
                });
                // First visit: suggest the TV app for YouTube when it is already installed.
                let has_tube = list.iter().any(|c| c.id == ComponentId::VacuumTube && c.present);
                self.components = Some(list);
                if self.chosen.is_none() {
                    let youtube = if has_tube { "youtube-tv-app" } else { "youtube" };
                    self.chosen = Some(["stremio", "roku-channel", youtube].iter().map(|s| s.to_string()).collect());
                    w.soft_focus(&format!("app-{}", STARTERS[0].id));
                }
                if self.checking_after {
                    self.checking_after = false;
                    self.installing = None;
                }
            }
            SetupRequest::Install { .. } => {
                let Some(program) = self.installing else { return };
                let name = program_name(program);
                let ok = match parse::<InstallResult>(result) {
                    Ok(r) if r.ok => true,
                    Ok(r) => {
                        self.message = Some(format!("{name} could not be added: {}", r.message));
                        false
                    }
                    Err(_) => {
                        self.message = Some(format!("{name} could not be added."));
                        false
                    }
                };
                let key = name_of(&program);
                w.update(|p| {
                    p.components.insert(key, if ok { "installed" } else { "failed" }.into());
                });
                // A program that will not install falls back to its website, where there is one.
                if !ok {
                    for s in STARTERS.iter().filter(|s| s.program() == Some(program) && s.fallback().is_some()) {
                        self.use_website.insert(s.id.to_string());
                    }
                }
                self.checking_after = true;
                w.request(SetupRequest::SystemCheck);
            }
            _ => {}
        }
    }

    fn can_next(&self, _p: &Progress) -> bool {
        self.chosen.is_some() && self.installing.is_none() && self.blocked().is_empty()
    }

    fn next_label(&self) -> &'static str {
        "Add these apps"
    }

    /// Saves each chosen app (`saveApp`), then goes on.
    fn next(&mut self, w: &mut Wiz) -> bool {
        let mut saved = Vec::new();
        for s in self.chosen_starters() {
            if s.kind == Kind::Jellyfin {
                // Saved in step 6, with the server.
                saved.push(s.id.to_string());
                continue;
            }
            let path = self.component(s.program()).and_then(|c| c.path.as_deref());
            let Some(app) = starter_app(s, path, self.use_website.contains(s.id), None) else { continue };
            w.send(UiMessage::SaveApp { app: Box::new(app) });
            saved.push(s.id.to_string());
        }
        w.update(|p| p.apps = saved);
        w.finish(DONE);
        true
    }

    fn show(&self, s: &Show) {
        s.state.set_intro(strings(&["Choose the apps for the home screen. You can change them later.".into()]));
        let notices = if self.chosen.is_some() {
            self.blocked()
                .iter()
                .map(|st| {
                    let program = st.program().unwrap_or(ComponentId::VacuumTube);
                    let name = program_name(program);
                    let size = self
                        .component(Some(program))
                        .and_then(|c| c.download_mb)
                        .map(|mb| format!(" (a download of about {mb} MB)"))
                        .unwrap_or_default();
                    let tail = if st.fallback().is_some() {
                        ", or use the website instead"
                    } else {
                        ", or choose something else"
                    };
                    let mut actions = Vec::new();
                    if self.installing.is_none() {
                        let key = name_of(&program);
                        actions.push(primary(format!("apps-install-{key}"), format!("Add {name}")));
                        if st.fallback().is_some() {
                            actions.push(act(format!("apps-website-{}", st.id), "Use the website"));
                        }
                    }
                    SetupNotice {
                        text: format!("{} needs {name}. Add it now{size}{tail}.", st.name).into(),
                        actions: model(actions),
                    }
                })
                .collect()
        } else {
            Vec::new()
        };
        s.state.set_notices(model(notices));
        let mut lines = Vec::new();
        if let Some(p) = self.installing {
            lines.push(line(format!("Adding {}. This can take a few minutes…", program_name(p)), NORMAL));
        }
        if let Some(m) = &self.message {
            lines.push(line(m.clone(), WARNING));
        }
        if self.chosen.is_none() {
            lines.push(line("Loading…", NORMAL));
            s.state.set_lines(model(lines));
            return;
        }
        s.state.set_lines(model(lines));
        let mut main: Vec<SetupChoice> = STARTERS.iter().filter(|st| !st.trial).map(|st| self.card(st)).collect();
        let add_own = s.progress.add_own;
        main.push(SetupChoice {
            id: "app-add-own".into(),
            name: "Add your own".into(),
            detail: "Add another website or program when setup is finished.".into(),
            mark: if add_own { "Chosen" } else { "Not chosen" }.into(),
            pressed: add_own,
            preview: -1,
            ..SetupChoice::default()
        });
        s.state.set_choices(model(main));
        s.state.set_heading_2("Also worth a try".into());
        s.state.set_choices_2(model(STARTERS.iter().filter(|st| st.trial).map(|st| self.card(st)).collect()));
    }
}
