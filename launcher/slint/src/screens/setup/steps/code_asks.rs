//! Step 2: what asks for the settings code (config.json `codeAsks`; owner,
//! 7 December 2026). Right after the code is chosen, the family picks which
//! of the five switches ask for it; Settings, "Settings code", changes them
//! later. A change goes to the daemon at once (`uiSettings`), like the
//! keyboard choice.
//!
//! The switches are the code's own settings, so they are behind the code
//! (`Guarded::CodeSettings`): a code chosen in this visit (step 1) or typed
//! to open setup counts; a code set in an earlier run is asked for here first.

use launcher_core::admin::{CodeAsks, Guarded};
use launcher_core::protocol::UiMessage;

use super::{NORMAL, Show, Step, WARNING, line};
use crate::screens::setup::wiz::{Wiz, model, strings};

const CODE_LENGTH: usize = 4;

#[derive(Default)]
pub struct CodeAsksStep {
    /// The code was typed right on this step.
    unlocked: bool,
    typed: String,
    message: Option<String>,
    /// The switches as last chosen here, shown until the daemon confirms them.
    asks: Option<CodeAsks>,
}

impl CodeAsksStep {
    fn locked(&self, shared: &crate::screens::Shared) -> bool {
        !self.unlocked && shared.gate().needs_code(Guarded::CodeSettings)
    }

    fn add(&mut self, w: &mut Wiz, digit: char) {
        if !self.locked(w.ctx.shared) || self.typed.len() >= CODE_LENGTH {
            return;
        }
        self.typed.push(digit);
        self.message = None;
        if self.typed.len() < CODE_LENGTH {
            return;
        }
        let typed = std::mem::take(&mut self.typed);
        if w.ctx.code_is_right(&typed) {
            w.ctx.code_entered();
            self.unlocked = true;
            w.focus("asks-settings");
        } else {
            self.message = Some("That code is not right. Try again.".into());
        }
    }

    fn flip(&mut self, w: &mut Wiz, which: &str) {
        let mut a = self.asks.unwrap_or(w.ctx.shared.code_asks);
        let switch = match which {
            "settings" => &mut a.settings,
            "adding-apps" => &mut a.adding_apps,
            "wifi-changes" => &mut a.wifi_changes,
            "look" => &mut a.look,
            "on-startup" => &mut a.on_startup,
            _ => return,
        };
        *switch = !*switch;
        self.asks = Some(a);
        w.send(UiMessage::UiSettings {
            on_screen_keyboard: None,
            home_widgets: None,
            code_asks: Some(a),
            show_now_playing: None,
            ui_sounds: None,
        });
    }
}

impl Step for CodeAsksStep {
    fn select(&mut self, w: &mut Wiz, item: &str) {
        if item == "asks-code-delete" {
            self.typed.pop();
        } else if item == "asks-code-clear" {
            self.typed.clear();
        } else if let Some(d) =
            item.strip_prefix("asks-code-").and_then(|k| k.chars().next()).filter(char::is_ascii_digit)
        {
            self.add(w, d);
        } else if let Some(which) = item.strip_prefix("asks-")
            && !self.locked(w.ctx.shared)
        {
            self.flip(w, which);
        }
    }

    fn digit(&mut self, w: &mut Wiz, digit: u8) {
        self.add(w, char::from(b'0' + digit));
    }

    fn show(&self, s: &Show) {
        let code_set = s.shared.admin_code_hash.is_some();
        let mut intro = vec!["Choose what asks for the 4-digit code. You can change this later in Settings.".into()];
        if !code_set {
            intro.push(
                "No code is set yet (step 1), so nothing asks for one. These choices count once a code is set.".into(),
            );
        }
        s.state.set_intro(strings(&intro));
        let a = self.asks.unwrap_or(s.shared.code_asks);
        s.state.set_asks_locked(self.locked(s.shared));
        s.state.set_asks_settings(a.settings);
        s.state.set_asks_adding_apps(a.adding_apps);
        s.state.set_asks_wifi_changes(a.wifi_changes);
        s.state.set_asks_look(a.look);
        s.state.set_asks_on_startup(a.on_startup);
        s.state.set_code_typed(self.typed.len() as i32);
        let mut lines = Vec::new();
        if self.locked(s.shared) {
            lines.push(line("A code is already set. Type it to change what asks for it.", NORMAL));
        }
        if let Some(m) = &self.message {
            lines.push(line(m.clone(), WARNING));
        }
        s.state.set_lines(model(lines));
    }
}
