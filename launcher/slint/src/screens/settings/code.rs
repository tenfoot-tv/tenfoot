//! The settings code: the code view (opening Settings or a screen behind
//! it, choosing a new code) and its own section (`code-asks`: what asks
//! for the code, changing and removing it).

use super::*;

impl Settings {
    /// The list, open (the code was right, or nothing asks for it).
    pub(super) fn unlock(&mut self, ctx: &mut Ctx) {
        self.typed.clear();
        state(ctx).set_message("".into());
        self.show(ctx, "list");
        if let Some((screen, view)) = self.then_open.take() {
            // Opened from a home screen: Settings was only the code on the
            // way, so Back from that screen goes home, not here.
            if self.code_return == CodeReturn::Close {
                ctx.swap(screen, &view);
            } else {
                ctx.open(screen, &view);
            }
        }
    }

    /// Asks for the code (`what` it is for), unless the gate says it need not.
    pub(super) fn ask(&mut self, ctx: &mut Ctx, code_for: CodeFor, back_to: CodeReturn) {
        self.typed.clear();
        self.code_for = code_for;
        self.code_return = back_to;
        state(ctx).set_message("".into());
        self.show(ctx, "code");
        if back_to != CodeReturn::Close {
            ctx.push_back(CODE_VIEW);
        }
        ctx.focus_item("code-1");
    }

    /// Opens `screen` from the list, asking for the code first when `what` asks.
    pub(super) fn open_guarded(&mut self, ctx: &mut Ctx, what: Guarded, screen: &'static str) {
        if ctx.needs_code(what) {
            self.then_open = Some((screen, String::new()));
            self.ask(ctx, CodeFor::Open, CodeReturn::List);
        } else {
            ctx.open(screen, "");
        }
    }

    /// Cancel or Back on the code view.
    pub(super) fn leave_code(&mut self, ctx: &mut Ctx) {
        self.typed.clear();
        self.then_open = None;
        state(ctx).set_message("".into());
        match self.code_return {
            CodeReturn::Close => ctx.close(),
            CodeReturn::List => {
                ctx.pop_back(CODE_VIEW);
                self.show(ctx, "list");
                ctx.focus_item("settings-general");
            }
            CodeReturn::Section => {
                ctx.pop_back(CODE_VIEW);
                self.open_section(ctx);
            }
        }
    }

    pub(super) fn type_digit(&mut self, ctx: &mut Ctx, digit: char) {
        // Only a second new code waits for the first to be saved; the code
        // that opens Settings or its section never waits.
        let new_code = matches!(self.code_for, CodeFor::NewFirst | CodeFor::NewAgain(_));
        if self.typed.len() >= CODE_LENGTH || (new_code && self.saving.is_some()) {
            return;
        }
        self.typed.push(digit);
        state(ctx).set_message("".into());
        if self.typed.len() < CODE_LENGTH {
            self.show(ctx, "code");
            return;
        }
        let typed = std::mem::take(&mut self.typed);
        match self.code_for.clone() {
            CodeFor::Open | CodeFor::Section if ctx.code_is_right(&typed) => {
                ctx.code_entered();
                if self.code_return != CodeReturn::Close {
                    ctx.pop_back(CODE_VIEW);
                }
                if self.code_for == CodeFor::Section {
                    self.open_section(ctx);
                } else if self.then_open.is_some() {
                    self.unlock(ctx);
                } else {
                    self.unlock(ctx);
                    ctx.focus_item("settings-general");
                }
            }
            CodeFor::Open | CodeFor::Section => {
                state(ctx).set_message("That code is not right. Try again.".into());
                self.show(ctx, "code");
            }
            CodeFor::NewFirst => {
                self.code_for = CodeFor::NewAgain(typed);
                self.show(ctx, "code");
            }
            CodeFor::NewAgain(first) if first == typed => {
                let id = setup_request(ctx, SetupRequest::SetAdminCode { code: typed.clone() });
                self.saving = Some(Saving::Code(id, typed));
                self.code_status = "Saving the new code…".into();
                ctx.pop_back(CODE_VIEW);
                self.open_section(ctx);
            }
            CodeFor::NewAgain(_) => {
                self.code_for = CodeFor::NewFirst;
                state(ctx).set_message("The two codes were different. Please choose your code again.".into());
                self.show(ctx, "code");
            }
        }
    }

    // ----- The settings code's section -----

    /// The switches as shown: the last choice made here, else the daemon's.
    pub(super) fn asks(&self, ctx: &Ctx) -> CodeAsks {
        self.asks.unwrap_or(ctx.shared.code_asks)
    }

    pub(super) fn show_code_asks(&self, ctx: &Ctx) {
        let s = state(ctx);
        let a = self.asks(ctx);
        s.set_code_set(ctx.shared.admin_code_hash.is_some());
        s.set_asks_settings(a.settings);
        s.set_asks_adding_apps(a.adding_apps);
        s.set_asks_wifi_changes(a.wifi_changes);
        s.set_asks_look(a.look);
        s.set_asks_on_startup(a.on_startup);
        s.set_code_status(self.code_status.as_str().into());
    }

    /// The section itself is behind the code (always, when one is set).
    pub(super) fn enter_section(&mut self, ctx: &mut Ctx) {
        self.code_status.clear();
        if ctx.needs_code(Guarded::CodeSettings) {
            self.ask(ctx, CodeFor::Section, CodeReturn::List);
        } else {
            self.open_section(ctx);
        }
    }

    pub(super) fn open_section(&mut self, ctx: &mut Ctx) {
        self.show_code_asks(ctx);
        self.show(ctx, CODE_ASKS);
        ctx.push_back(CODE_ASKS);
        ctx.focus_item("settings-back");
    }

    pub(super) fn leave_section(&mut self, ctx: &mut Ctx) {
        ctx.pop_back(CODE_ASKS);
        self.show(ctx, "list");
        ctx.focus_item("settings-code");
    }

    /// Turns one switch on or off and tells the daemon. Only reachable behind
    /// the code, so turning one off has asked for it.
    pub(super) fn flip(&mut self, ctx: &mut Ctx, which: &str) {
        // From the switches as shown, so a second quick press turns it back.
        let mut a = self.asks(ctx);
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
        ctx.send(UiMessage::UiSettings {
            on_screen_keyboard: None,
            home_widgets: None,
            code_asks: Some(a),
            show_now_playing: None,
            ui_sounds: None,
        });
        self.show_code_asks(ctx);
    }

    pub(super) fn code_section_select(&mut self, ctx: &mut Ctx, item: &str) {
        match item {
            "code-new" => {
                self.code_status.clear();
                self.ask(ctx, CodeFor::NewFirst, CodeReturn::Section);
            }
            "code-remove" if self.saving.is_none() => {
                let id = setup_request(ctx, SetupRequest::ClearAdminCode);
                self.saving = Some(Saving::Removal(id));
                self.code_status = "Removing the code…".into();
                self.show_code_asks(ctx);
            }
            _ => {
                if let Some(which) = item.strip_prefix("asks-") {
                    self.flip(ctx, which);
                }
            }
        }
    }

    /// No answer came to a new code or its removal (the link dropped, or
    /// it took too long): it is not waited for, and the code can be changed
    /// again. Whether it was saved, config.json tells (`configChanged`).
    pub(super) fn code_unanswered(&mut self, ctx: &mut Ctx) {
        let Some(saving) = self.saving.take() else { return };
        self.code_status = match saving {
            Saving::Code(..) => format!("{NO_ANSWER} The new code may not be saved. Try again."),
            Saving::Removal(_) => format!("{NO_ANSWER} The code may not be removed. Try again."),
        };
        self.show_code_asks(ctx);
    }

    /// The daemon's answer to a new code or its removal (`unanswered`: the
    /// screen's own, when the daemon's did not come in time).
    pub(super) fn code_saved(&mut self, ctx: &mut Ctx, id: u64, ok: bool, unanswered: bool) {
        let Some(saving) = self.saving.clone() else { return };
        let (Saving::Code(want, _) | Saving::Removal(want)) = saving;
        if want != id {
            return;
        }
        if unanswered {
            self.code_unanswered(ctx);
            return;
        }
        self.saving = None;
        // The core takes the change after this call; until then `shared` has the old hash.
        let mut code_set = ctx.shared.admin_code_hash.is_some();
        self.code_status = match (saving, ok) {
            (Saving::Code(_, code), true) => {
                ctx.code_changed(Some(&code));
                code_set = true;
                "The new code is saved.".into()
            }
            (Saving::Removal(_), true) => {
                ctx.code_changed(None);
                code_set = false;
                "The code is removed. Nothing asks for a code now.".into()
            }
            (Saving::Code(..), false) => "The new code could not be saved. Try again.".into(),
            (Saving::Removal(_), false) => "The code could not be removed. Try again.".into(),
        };
        if state(ctx).get_view() == CODE_ASKS {
            self.show_code_asks(ctx);
            state(ctx).set_code_set(code_set);
            if !code_set {
                // "Remove the code" is gone: the focus goes to the button above it.
                ctx.focus_item("code-new");
            }
        }
    }
}
