//! Step 2: what this computer has (setup/steps/SystemCheck.tsx). For anything
//! missing: what it is, and add or skip. The daemon installs (scripts/setup/,
//! signature checked), one thing at a time; the graphics driver only gets
//! instructions.

use launcher_core::protocol::{ComponentStatus, InstallResult, SetupEvent, SetupRequest};
use serde_json::Value;

use super::{Show, Step};
use crate::screens::setup::components::Components;
use crate::screens::setup::progress::Progress;
use crate::screens::setup::wiz::{Wiz, model, name_of, parse, strings};

/// The check did not finish.
const CHECK_FAILED: &str = "The check did not finish. Try again, or skip this step.";

fn skipped(p: &Progress) -> impl Fn(&str) -> bool + '_ {
    |key| p.components.get(key).map(String::as_str) == Some("skipped")
}

#[derive(Default)]
pub struct System {
    c: Components,
}

impl System {
    fn check(&mut self, w: &mut Wiz) {
        let request = self.c.check();
        w.request(request);
    }

    fn send(w: &mut Wiz, request: Option<SetupRequest>) {
        if let Some(request) = request {
            w.request(request);
        }
    }
}

impl Step for System {
    fn start(&mut self, w: &mut Wiz) {
        self.check(w);
    }

    fn select(&mut self, w: &mut Wiz, item: &str) {
        if item == "system-retry" {
            self.check(w);
        } else if item == "system-install-all" {
            let next = self.c.install_all(skipped(w.progress));
            Self::send(w, next);
        } else if let Some(name) = item.strip_prefix("skip-") {
            let name = name.to_string();
            w.update(|p| {
                p.components.insert(name, "skipped".into());
            });
        } else {
            let request = self.c.select(item);
            Self::send(w, request);
        }
    }

    fn reply(&mut self, w: &mut Wiz, request: &SetupRequest, result: Result<Value, String>) {
        match request {
            SetupRequest::SystemCheck => {
                let list = parse::<Vec<ComponentStatus>>(result);
                if let Ok(list) = &list {
                    w.update(|p| {
                        for c in list.iter().filter(|c| c.present) {
                            let key = name_of(&c.id);
                            if p.components.get(&key).map(String::as_str) != Some("installed") {
                                p.components.insert(key, "present".into());
                            }
                        }
                    });
                }
                if self.c.checked(list, CHECK_FAILED) && self.c.missing(skipped(w.progress)).len() > 1 {
                    w.soft_focus("system-install-all");
                }
            }
            SetupRequest::Install { .. } => {
                // Given up on after a while: it may still be running, so the
                // rest of "add everything" does not start (its progress is
                // followed again).
                let unanswered = matches!(&result, Err(m) if m == crate::screens::setup::wiz::NO_ANSWER);
                let Some((id, ok)) = self.c.installed(parse::<InstallResult>(result)) else { return };
                let key = name_of(&id);
                w.update(|p| {
                    p.components.insert(key, if ok { "installed" } else { "failed" }.into());
                });
                self.check(w);
                if unanswered {
                    self.c.stop_queue();
                } else {
                    let next = self.c.install_next();
                    Self::send(w, next);
                }
            }
            _ => {}
        }
    }

    fn event(&mut self, w: &mut Wiz, event: &SetupEvent) {
        // An install given up on that has now ended: check again.
        if self.c.event(event) {
            self.check(w);
        }
    }

    fn can_next(&self, _p: &Progress) -> bool {
        self.c.items().is_some() && !self.c.busy()
    }

    fn show(&self, s: &Show) {
        s.state.set_intro(strings(&[
            "Tenfoot checks that this PC has what it needs. Anything missing can be added here.".into(),
        ]));
        if self.c.failed() {
            s.state.set_extra_id("system-retry".into());
            s.state.set_extra_text("Check again".into());
        }
        s.state.set_lines(model(self.c.lines()));
        s.state.set_install_all(self.c.missing(skipped(s.progress)).len() > 1 && !self.c.busy());
        s.state.set_rows(model(self.c.rows(skipped(s.progress), true)));
    }
}
