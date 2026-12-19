//! Step 1: welcome, and the 4-digit admin code (setup/steps/Welcome.tsx).
//! Digits come from the remote's number buttons or the on-screen pad; the
//! daemon hashes and stores the code (`setAdminCode`).

use launcher_core::admin::Guarded;
use launcher_core::protocol::SetupRequest;
use serde_json::Value;

use super::{NORMAL, Show, Step, WARNING, line};
use crate::screens::setup::progress::Progress;
use crate::screens::setup::wiz::{Wiz, model, strings};

const CODE_LENGTH: usize = 4;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Phase {
    /// The code set before: typed first, before a new one (changing the code
    /// always asks for it, `Guarded::CodeSettings`).
    Current,
    First,
    Again,
    Saving,
    Saved,
}

pub struct Welcome {
    phase: Phase,
    first: String,
    typed: String,
    message: Option<String>,
}

impl Welcome {
    pub fn new(p: &Progress) -> Welcome {
        let phase = if p.admin_code_set { Phase::Saved } else { Phase::First };
        Welcome { phase, first: String::new(), typed: String::new(), message: None }
    }

    fn entering(&self) -> bool {
        matches!(self.phase, Phase::Current | Phase::First | Phase::Again)
    }

    /// "Choose a different code": the code set before is asked for first.
    fn change(&mut self, w: &mut Wiz) {
        if w.ctx.needs_code(Guarded::CodeSettings) {
            self.typed.clear();
            self.message = None;
            self.phase = Phase::Current;
        } else {
            self.restart(None);
        }
    }

    fn restart(&mut self, why: Option<&str>) {
        self.typed.clear();
        self.first.clear();
        self.message = why.map(str::to_string);
        self.phase = Phase::First;
    }

    /// A full code was entered: remember it, or compare and save it.
    fn complete(&mut self, w: &mut Wiz) {
        let code = std::mem::take(&mut self.typed);
        if self.phase == Phase::Current {
            if w.ctx.code_is_right(&code) {
                w.ctx.code_entered();
                self.restart(None);
            } else {
                self.message = Some("That code is not right. Try again.".into());
            }
            return;
        }
        if self.phase == Phase::First {
            self.first = code;
            self.message = None;
            self.phase = Phase::Again;
            return;
        }
        if code != self.first {
            self.restart(Some("The two codes were different. Please choose your code again."));
            return;
        }
        self.typed = code.clone();
        self.phase = Phase::Saving;
        w.request(SetupRequest::SetAdminCode { code });
    }

    fn add(&mut self, w: &mut Wiz, digit: char) {
        if !self.entering() || self.typed.len() >= CODE_LENGTH {
            return;
        }
        self.typed.push(digit);
        if self.typed.len() == CODE_LENGTH {
            self.complete(w);
        }
    }
}

impl Step for Welcome {
    fn select(&mut self, w: &mut Wiz, item: &str) {
        match item {
            "code-change" => self.change(w),
            "code-clear" => self.typed.clear(),
            "code-delete" => {
                self.typed.pop();
            }
            _ => {
                if let Some(d) = item.strip_prefix("code-").and_then(|k| k.chars().next()).filter(char::is_ascii_digit)
                {
                    self.add(w, d);
                }
            }
        }
    }

    fn digit(&mut self, w: &mut Wiz, digit: u8) {
        self.add(w, char::from(b'0' + digit));
    }

    fn reply(&mut self, w: &mut Wiz, request: &SetupRequest, result: Result<Value, String>) {
        let SetupRequest::SetAdminCode { code } = request else { return };
        if self.phase != Phase::Saving {
            return;
        }
        match result {
            Ok(_) => {
                // The gate knows at once; whoever chose it needs not type it again in this visit.
                w.ctx.code_changed(Some(code));
                w.ctx.code_entered();
                w.update(|p| p.admin_code_set = true);
                self.typed.clear();
                self.message = None;
                self.phase = Phase::Saved;
            }
            Err(_) => self.restart(Some("The code could not be saved. Try again.")),
        }
    }

    // Back during the second entry starts the code again; during the current
    // code's entry it keeps the code as it is.
    fn back(&mut self, _w: &mut Wiz) -> bool {
        match self.phase {
            Phase::Again => self.restart(None),
            Phase::Current => {
                self.typed.clear();
                self.message = None;
                self.phase = Phase::Saved;
            }
            _ => return false,
        }
        true
    }

    fn can_next(&self, _p: &Progress) -> bool {
        self.phase == Phase::Saved
    }

    fn show(&self, s: &Show) {
        s.state.set_intro(strings(&[
            "Welcome to Tenfoot. A few short steps get this PC ready.".into(),
            "You can skip any step and come back to it later.".into(),
        ]));
        let phase = match self.phase {
            Phase::Saved => "saved",
            Phase::Saving => "saving",
            _ => "entering",
        };
        s.state.set_code_phase(phase.into());
        s.state.set_code_typed(self.typed.len() as i32);
        let prompt = match self.phase {
            Phase::Again => "Type the same code again.",
            Phase::Current => "First type the code you have now.",
            _ => "Type it with the numbers on the screen, or the number buttons on the remote.",
        };
        s.state.set_code_prompt(prompt.into());
        let mut lines = Vec::new();
        if self.phase == Phase::Saving {
            lines.push(line("Saving your code…", NORMAL));
        }
        if let Some(m) = &self.message {
            lines.push(line(m.clone(), WARNING));
        }
        s.state.set_lines(model(lines));
    }
}
