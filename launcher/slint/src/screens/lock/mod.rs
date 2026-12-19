//! The startup code screen (config.json `codeAsks.onStartup`; owner,
//! 7 December 2026): Tenfoot starts here when a settings code is set and the
//! family chose "On startup". Once the code is right the screen closes and
//! nothing else asks until Tenfoot restarts (`Ctx::code_entered`; the gate in
//! `launcher_core::admin` decides). The core opens it (`App::lock_at_startup`).
//!
//! Neither Back nor Home leaves it: Back does nothing and Home puts the focus
//! back on the first key (`Screen::home`, as the setup wizard's step list;
//! the contract test allows both). The daemon's admin combination still opens
//! Settings over it, which asks for the code itself.
//!
//! Focus ids: "lock-0" ... "lock-9", "lock-delete".

use launcher_core::protocol::Action;
use slint::ComponentHandle;

use super::{Ctx, Screen};
use crate::LockState;
use crate::core::input::digit_of;

const CODE_LENGTH: usize = 4;
/// The Back handler that keeps Back on this screen.
const BACK_KEY: &str = "lock";
const FIRST_KEY: &str = "lock-1";

pub fn make() -> Box<dyn Screen> {
    Box::new(Lock::default())
}

#[derive(Default)]
struct Lock {
    typed: String,
    message: String,
}

impl Lock {
    fn show(&self, ctx: &Ctx) {
        let s = ctx.ui.global::<LockState>();
        s.set_typed(self.typed.len() as i32);
        s.set_message(self.message.as_str().into());
    }

    fn type_digit(&mut self, ctx: &mut Ctx, digit: char) {
        if self.typed.len() >= CODE_LENGTH {
            return;
        }
        self.typed.push(digit);
        self.message.clear();
        if self.typed.len() == CODE_LENGTH {
            let typed = std::mem::take(&mut self.typed);
            if ctx.code_is_right(&typed) {
                ctx.code_entered();
                ctx.pop_back(BACK_KEY);
                self.show(ctx);
                ctx.close();
                return;
            }
            self.message = "That code is not right. Try again.".into();
        }
        self.show(ctx);
    }
}

impl Screen for Lock {
    fn enter(&mut self, ctx: &mut Ctx, _view: &str) {
        *self = Lock::default();
        ctx.push_back(BACK_KEY);
        self.show(ctx);
        ctx.focus_item(FIRST_KEY);
    }

    fn leave(&mut self, _ctx: &mut Ctx) {
        self.typed.clear();
    }

    fn select(&mut self, ctx: &mut Ctx, item: &str) {
        if item == "lock-delete" {
            self.typed.pop();
            self.show(ctx);
        } else if let Some(d) = item.strip_prefix("lock-").and_then(|d| d.chars().next()).filter(char::is_ascii_digit) {
            self.type_digit(ctx, d);
        }
    }

    /// Back stays here: there is nowhere to go before the code.
    fn back(&mut self, _ctx: &mut Ctx, _key: &str) {}

    /// Home stays here too, with the focus on the first key.
    fn home(&mut self, ctx: &mut Ctx) -> bool {
        ctx.focus_item(FIRST_KEY);
        true
    }

    fn action(&mut self, ctx: &mut Ctx, action: Action) {
        if let Some(d) = digit_of(action) {
            self.type_digit(ctx, char::from(b'0' + d));
        }
    }
}
