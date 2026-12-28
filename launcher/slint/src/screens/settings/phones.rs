//! Phones that connect by themselves: the list with its switch, and the two
//! questions (letting one in, forgetting one). The daemon keeps the list.
use super::{Settings, state};
use crate::screens::Ctx;
use launcher_core::protocol::{PairedPhone, PhoneAsk, UiMessage};

pub const LIST: &str = "phones";
pub const QUESTION: &str = "phone-question";

#[derive(Default)]
pub struct Phones {
    paired: Vec<PairedPhone>,
    question: Option<Question>,
}

enum Question {
    Allow(PhoneAsk),
    Forget(PairedPhone),
}

impl Settings {
    pub(super) fn phones_paired(&mut self, ctx: &mut Ctx, on: bool, phones: &[PairedPhone]) {
        let fewer = phones.len() < self.phones.paired.len();
        self.phones.paired = phones.to_vec();
        let s = state(ctx);
        s.set_phones_on(on);
        s.set_phones(super::model(phones.iter().map(|p| p.name.as_str().into()).collect::<Vec<_>>()));
        // The phone the focus was on may be the one that is gone.
        if fewer && s.get_view() == LIST {
            ctx.focus_item("phones-back");
        }
    }

    /// The question shows on the Phone remote screen only: whoever turned the
    /// remote on is there, and has typed the settings code if one is asked for.
    pub(super) fn phone_asks(&mut self, ctx: &mut Ctx, ask: Option<&PhoneAsk>) {
        match ask {
            Some(ask) if ctx.is_shown() && state(ctx).get_view() == "phone" => {
                let s = state(ctx);
                s.set_phone_question("Let this phone connect by itself?".into());
                s.set_phone_words(
                    format!(
                        "Allow it only if {} shows this number too. It can then control Tenfoot at any time. Answer with a remote, a controller or a mouse: phones can't.",
                        ask.name
                    )
                    .into(),
                );
                s.set_phone_number(ask.number.as_str().into());
                s.set_phone_yes("Allow".into());
                self.ask_about_phone(ctx, Question::Allow(ask.clone()));
            }
            Some(ask) => ctx.send(UiMessage::PhoneAnswer { id: ask.id, allow: false }),
            None if matches!(self.phones.question, Some(Question::Allow(_))) => self.close_question(ctx),
            None => {}
        }
    }

    fn ask_about_phone(&mut self, ctx: &mut Ctx, question: Question) {
        self.phones.question = Some(question);
        self.show(ctx, QUESTION);
        ctx.push_back(QUESTION);
        ctx.focus_item("phone-no");
    }

    fn close_question(&mut self, ctx: &mut Ctx) {
        ctx.pop_back(QUESTION);
        match self.phones.question.take() {
            Some(Question::Forget(_)) => {
                self.show(ctx, LIST);
                ctx.focus_item("phones-back");
            }
            _ => {
                self.show(ctx, "phone");
                ctx.focus_item("phone-back");
            }
        }
    }

    /// Back is no.
    pub(super) fn answer_about_phone(&mut self, ctx: &mut Ctx, yes: bool) {
        match &self.phones.question {
            Some(Question::Allow(ask)) => ctx.send(UiMessage::PhoneAnswer { id: ask.id, allow: yes }),
            Some(Question::Forget(phone)) if yes => ctx.send(UiMessage::PhoneForget { id: phone.id.clone() }),
            _ => {}
        }
        self.close_question(ctx);
    }

    pub(super) fn leave_phones(&mut self, ctx: &mut Ctx) {
        ctx.pop_back(LIST);
        self.show(ctx, "phone");
        ctx.focus_item("phones-open");
    }

    pub(super) fn phones_select(&mut self, ctx: &mut Ctx, item: &str) {
        match item {
            "phones-open" => {
                self.show(ctx, LIST);
                ctx.push_back(LIST);
                ctx.focus_item("phones-back");
            }
            "phones-back" => self.leave_phones(ctx),
            "phones-switch" => ctx.send(UiMessage::PhoneByItself { on: !state(ctx).get_phones_on() }),
            "phone-yes" | "phone-no" => self.answer_about_phone(ctx, item == "phone-yes"),
            _ => {
                let at = item.strip_prefix("phones-forget-").and_then(|n| n.parse::<usize>().ok());
                let Some(phone) = at.and_then(|n| self.phones.paired.get(n)).cloned() else { return };
                let s = state(ctx);
                s.set_phone_question(format!("Forget {}?", phone.name).into());
                s.set_phone_words("It can no longer connect. To use it again, scan a new code.".into());
                s.set_phone_number("".into());
                s.set_phone_yes("Forget".into());
                self.ask_about_phone(ctx, Question::Forget(phone));
            }
        }
    }
}
