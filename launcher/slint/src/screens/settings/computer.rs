//! Settings, This computer (ui/screens/settings/computer.slint): what Tenfoot
//! uses on this PC and adding what is missing, after Setup (brother, 9
//! December: Brave offered "in Setup and in Settings"). The rows and the
//! installs are Setup's own (`setup::components`), without Skip. The daemon
//! answers `systemCheck` and runs `install` (rule 1); offline, Setup's
//! pretend daemon answers instead, and the link's own empty answers are
//! left alone, as the wizard does.

use std::collections::HashMap;

use launcher_core::protocol::{ComponentStatus, DaemonMessage, InstallResult, SetupRequest};
use slint::ComponentHandle;

use super::Ctx;
use crate::ComputerState;
use crate::screens::setup::components::Components;
use crate::screens::setup::mock::Mock;
use crate::screens::setup::wiz::{model, parse};

pub const VIEW: &str = "computer";
const CHECK_FAILED: &str = "The check did not finish. Try Check again.";

#[derive(Default)]
pub struct Computer {
    c: Components,
    /// Requests sent and not answered yet, by id.
    pending: HashMap<u64, SetupRequest>,
    /// Offline: Setup's pretend daemon.
    mock: Mock,
}

impl Computer {
    /// Opens the view: asks what this computer has.
    pub fn open(&mut self, ctx: &mut Ctx) {
        let request = self.c.check();
        self.ask(ctx, request);
        self.show(ctx);
    }

    fn ask(&mut self, ctx: &mut Ctx, request: SetupRequest) {
        if !ctx.shared.offline {
            // Answered by the daemon, or failed after a while (`setup_request`).
            let id = super::setup_request(ctx, request.clone());
            self.pending.insert(id, request);
            return;
        }
        ctx.setup(request.clone());
        // Offline: answered at once by Setup's pretend daemon.
        let answer = match &request {
            SetupRequest::SystemCheck => Some(Ok(serde_json::to_value(self.mock.components()).unwrap_or_default())),
            SetupRequest::Install { installer } => {
                Some(Ok(serde_json::to_value(self.mock.install(*installer)).unwrap_or_default()))
            }
            _ => None,
        };
        if let Some(result) = answer {
            self.answered(ctx, &request, result);
        }
    }

    fn answered(&mut self, ctx: &mut Ctx, request: &SetupRequest, result: Result<serde_json::Value, String>) {
        match request {
            SetupRequest::SystemCheck => {
                self.c.checked(parse::<Vec<ComponentStatus>>(result), CHECK_FAILED);
            }
            SetupRequest::Install { .. } => {
                // Given up on after a while: it may still be running, so
                // nothing else starts (its progress is followed again).
                let unanswered = matches!(&result, Err(m) if m == super::NO_ANSWER);
                if self.c.installed(parse::<InstallResult>(result)).is_some() {
                    let check = self.c.check();
                    self.ask(ctx, check);
                    if unanswered {
                        self.c.stop_queue();
                    } else if let Some(next) = self.c.install_next() {
                        self.ask(ctx, next);
                    }
                }
            }
            _ => {}
        }
        self.show(ctx);
    }

    /// OK on an item of the view. False when it is not one of this view's.
    pub fn select(&mut self, ctx: &mut Ctx, item: &str) -> bool {
        let request = match item {
            "computer-check" if !self.c.busy() => Some(self.c.check()),
            "computer-check" => None,
            "driver-help" => self.c.select(item),
            _ if item.starts_with("install-") => self.c.select(item),
            _ => return false,
        };
        if let Some(request) = request {
            self.ask(ctx, request);
        }
        self.show(ctx);
        true
    }

    /// The daemon's answers to this view's requests, and install progress.
    pub fn message(&mut self, ctx: &mut Ctx, message: &DaemonMessage) {
        match message {
            DaemonMessage::SetupReply { id, ok, result, message } => {
                let Some(request) = self.pending.remove(id) else { return };
                let result = if *ok {
                    Ok(result.clone().unwrap_or(serde_json::Value::Null))
                } else {
                    Err(message
                        .clone()
                        .unwrap_or_else(|| "Tenfoot's helper could not do that. Try again, or restart the PC.".into()))
                };
                self.answered(ctx, &request, result);
            }
            DaemonMessage::SetupEvent { event } => {
                // A followed install that ended: what this computer has now.
                if self.c.event(event) {
                    let check = self.c.check();
                    self.ask(ctx, check);
                }
                self.show(ctx);
            }
            _ => {}
        }
    }

    /// The link dropped: what was asked is not answered now, so a check is
    /// said to have failed and an install no longer keeps the view busy.
    pub fn link_lost(&mut self, ctx: &mut Ctx) {
        if self.pending.is_empty() {
            return;
        }
        for request in std::mem::take(&mut self.pending).into_values() {
            match request {
                SetupRequest::SystemCheck => {
                    self.c.checked(Err(super::NO_ANSWER.into()), CHECK_FAILED);
                }
                SetupRequest::Install { .. } => {
                    self.c.installed(Err(super::NO_ANSWER.into()));
                    self.c.stop_queue();
                }
                _ => {}
            }
        }
        self.show(ctx);
    }

    pub fn show(&self, ctx: &Ctx) {
        let s = ctx.ui.global::<ComputerState>();
        s.set_lines(model(self.c.lines()));
        s.set_rows(model(self.c.rows(|_| false, false)));
        s.set_idle(!self.c.busy());
    }
}
