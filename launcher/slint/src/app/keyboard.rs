//! The app side of text entry: the on-screen keyboard and typing in place.

use super::*;
use crate::core::keyboard;
use launcher_core::protocol::{PhoneField, PhoneKey};

impl App {
    // ----- Text entry: the on-screen keyboard -----

    /// A screen asks for text. Which keyboard answers is decided here only
    /// (`keyboard::choice`).
    pub(super) fn request_text(&mut self, from: &'static str, request: TextRequest) {
        // A real keyboard asked (a key typed on a field): it types in place.
        let how = if self.typing_start { KeyboardChoice::Off } else { keyboard::choice(self.shared.keyboard) };
        if how != KeyboardChoice::Tenfoot {
            self.start_typing(from, request, how);
            return;
        }
        self.end_typing(false);
        self.close_keyboard(None);
        self.keyboard_return = self.core.focused().map(str::to_owned);
        self.keyboard_owner = Some(from);
        self.keyboard.open(request);
        // Before the refresh: it puts the focus on the first key, which the
        // keyboard would then remember as the last key used.
        let start = self.keyboard.start_key();
        self.publish_keyboard();
        self.refresh_focus(false);
        if self.core.focus(&start) {
            self.focus_moved();
        }
    }

    /// Shows the keyboard's state in Slint.
    pub(super) fn publish_keyboard(&mut self) {
        let k = self.ui.global::<KeyboardState>();
        k.set_open(self.keyboard.is_open());
        let title = self.keyboard.request().map(|r| r.title.clone()).unwrap_or_default();
        k.set_title(title.into());
        k.set_docked(self.keyboard.request().is_some_and(|r| r.mode == crate::screens::TextMode::Search));
        k.set_shown(self.keyboard.shown().into());
        k.set_spoken(self.keyboard.spoken().into());
        let keys: Vec<KeyData> = self
            .keyboard
            .keys()
            .into_iter()
            .map(|key| KeyData {
                id: key.id.into(),
                label: key.label.into(),
                name: key.name.into(),
                row: key.row as i32,
                x: key.x as i32,
                span: key.span as i32,
                word: key.word,
                toggle: key.toggle,
                on: key.on,
                primary: key.primary,
            })
            .collect();
        k.set_keys(slint::ModelRc::from(Rc::new(slint::VecModel::from(keys))));
        self.tell_phone();
    }

    /// An action while the keyboard is open (Home is handled before).
    pub(super) fn keyboard_action(&mut self, action: Action) {
        self.refresh_focus(false);
        let step = match action {
            Action::Left => Some((-1, 0)),
            Action::Right => Some((1, 0)),
            Action::Up => Some((0, -1)),
            Action::Down => Some((0, 1)),
            _ => None,
        };
        if let Some((dx, dy)) = step {
            let from = self.core.focused().unwrap_or_default().to_string();
            let to = self.keyboard.neighbour(&from, dx, dy).unwrap_or_else(|| self.keyboard.start_key());
            if self.core.focus(&to) {
                self.focus_moved();
            }
            return;
        }
        match action {
            Action::Ok => self.press_key(),
            // Back closes the keyboard and keeps what was typed.
            Action::Back => self.close_keyboard(None),
            other => {
                if let Some(d) = digit_of(other) {
                    self.keyboard.type_char(char::from(b'0' + d));
                    self.publish_keyboard();
                    self.typed_live();
                }
            }
        }
    }

    /// OK on the focused key.
    pub(super) fn press_key(&mut self) {
        let Some(id) = self.core.focused().map(str::to_owned) else { return };
        let before = self.keyboard.find(&id);
        match self.keyboard.press(&id) {
            keyboard::Outcome::Done(text) => self.close_keyboard(Some(text)),
            keyboard::Outcome::Speak => {
                let request = if self.listening { VoiceRequest::Stop } else { VoiceRequest::Start };
                self.send_voice(request);
            }
            keyboard::Outcome::None => {
                self.publish_keyboard();
                self.typed_live();
                self.refresh_focus(false);
                // A page switch: the focus stays at about the same place.
                if self.keyboard.find(&id).is_none()
                    && let Some(to) = before.and_then(|k| self.keyboard.same_place(&k))
                    && self.core.focus(&to)
                {
                    self.focus_moved();
                }
            }
        }
    }

    /// A search field shows its results while the person types
    /// (`TextMode::Search`): the screen that asked hears every change.
    pub(super) fn typed_live(&mut self) {
        let Some(request) = self.keyboard.request() else { return };
        if request.mode != crate::screens::TextMode::Search {
            return;
        }
        let (key, text) = (request.key.clone(), self.keyboard.text().to_string());
        if let Some(owner) = self.keyboard_owner {
            self.run_screen(owner, |s, ctx| s.text_entered(ctx, &key, &text, false));
        }
    }

    /// Closes the keyboard and tells the screen that asked: `Some(text)` after
    /// Done, `None` after Back or Home (the text typed so far is kept).
    pub(super) fn close_keyboard(&mut self, done: Option<String>) {
        let Some((request, typed)) = self.keyboard.close() else { return };
        self.publish_keyboard();
        let owner = self.keyboard_owner.take();
        let back_to = self.keyboard_return.take();
        self.focus_asked = false;
        if let Some(owner) = owner {
            let finished = done.is_some();
            let text = done.unwrap_or(typed);
            self.run_screen(owner, |s, ctx| s.text_entered(ctx, &request.key, &text, finished));
        }
        let asked = std::mem::take(&mut self.focus_asked);
        self.refresh_focus(false);
        if !asked
            && let Some(id) = back_to
            && self.core.focus(&id)
        {
            self.focus_moved();
        }
    }

    // ----- Text typed in place: no on-screen keyboard, or the system's -----

    /// Starts typing in place into the focused item: with `system` the
    /// daemon opens the system keyboard; with `off` (the remote's OK on a
    /// field) the bar says how to turn a keyboard back on.
    pub(super) fn start_typing(&mut self, from: &'static str, request: TextRequest, how: KeyboardChoice) {
        self.end_typing(false);
        self.close_keyboard(None);
        let system = how == KeyboardChoice::System;
        let hint = match how {
            _ if self.typing_start => keyboard::TYPING_HINT,
            KeyboardChoice::System => keyboard::SYSTEM_HINT,
            _ if self.glass() => keyboard::OFF_HINT_GENERAL,
            _ => keyboard::OFF_HINT,
        };
        let field = self.core.focused().map(str::to_owned);
        self.typing = Some((from, Typing::new(request, field, system, hint)));
        if system {
            self.link.send(&UiMessage::SystemKeyboard { show: true });
        }
        self.publish_typing();
    }

    /// The focused item is the field being typed into.
    pub(super) fn typing_here(&self) -> bool {
        self.typing.as_ref().is_some_and(|(_, t)| t.field.is_some() && t.field.as_deref() == self.core.focused())
    }

    /// An action while typing in place: Enter or OK ends it (done), Back
    /// stops it (keeping the text), digits type. True when it was used.
    pub(super) fn typing_action(&mut self, action: Action) -> bool {
        let digit = digit_of(action).map(|d| char::from(b'0' + d));
        if self.typing.is_none() {
            // A digit on a focused field asks for its text, as a letter does.
            return digit.is_some() && self.focused_text_field() && self.type_in_place(digit);
        }
        match action {
            Action::Ok if self.typing_here() => self.end_typing(true),
            Action::Back => self.end_typing(false),
            _ if digit.is_some() && self.typing_here() => {
                self.type_in_place(digit);
            }
            _ => return false,
        }
        true
    }

    /// A character (`None`: Backspace) for the focused field. With no typing
    /// yet, the field is chosen as OK would, so its screen asks for the text,
    /// which is then typed in place. False when the field asked for nothing.
    pub(super) fn type_in_place(&mut self, c: Option<char>) -> bool {
        if !self.typing_here() {
            let Some(id) = self.core.focused().map(str::to_owned) else { return false };
            if !self.focused_text_field() {
                return false;
            }
            self.typing_start = true;
            let top = self.top();
            self.run_screen(top, |s, ctx| s.select(ctx, &id));
            self.typing_start = false;
            if !self.typing_here() {
                return false;
            }
        }
        let Some((owner, typing)) = self.typing.as_mut() else { return false };
        match c {
            Some(c) => typing.type_char(c),
            None => typing.backspace(),
        }
        let (owner, key, text) = (*owner, typing.request.key.clone(), typing.text.clone());
        self.publish_typing();
        self.run_screen(owner, |s, ctx| s.text_entered(ctx, &key, &text, false));
        self.refresh_focus(false);
        self.pump();
        true
    }

    /// Ends typing in place; `done` (Enter or OK) gives the text to the screen
    /// as finished. Every change before was already given as not done.
    pub(super) fn end_typing(&mut self, done: bool) {
        let Some((owner, typing)) = self.typing.take() else { return };
        if typing.system {
            self.link.send(&UiMessage::SystemKeyboard { show: false });
        }
        self.publish_typing();
        if done {
            let (key, text) = (typing.request.key, typing.text);
            self.run_screen(owner, |s, ctx| s.text_entered(ctx, &key, &text, true));
        }
    }

    pub(super) fn publish_typing(&mut self) {
        let k = self.ui.global::<KeyboardState>();
        let typing = self.typing.as_ref().map(|(_, t)| t);
        k.set_typing(typing.is_some());
        k.set_typing_title(typing.map(|t| t.request.title.clone()).unwrap_or_default().into());
        k.set_typing_shown(typing.map(Typing::shown).unwrap_or_default().into());
        k.set_typing_spoken(typing.map(Typing::spoken).unwrap_or_default().into());
        k.set_typing_hint(typing.map(|t| t.hint).unwrap_or_default().into());
        self.tell_phone();
    }

    /// Phones can reach the page now, or no longer can.
    pub(super) fn phone_connected(&mut self, on: bool) {
        if self.phone.is_some() == on {
            return;
        }
        self.phone = on.then_some(None);
        self.tell_phone();
    }

    /// The phone page follows the open text field; a password stays on the TV.
    fn tell_phone(&mut self) {
        let Some(told) = self.phone.as_mut() else { return };
        let open = match (&self.typing, self.keyboard.request()) {
            (_, Some(request)) => Some((request, self.keyboard.text())),
            (Some((_, typing)), None) => Some((&typing.request, typing.text.as_str())),
            (None, None) => None,
        };
        let field = open.map(|(request, text)| {
            let secret = request.mode == crate::screens::TextMode::Password;
            let text = if secret { String::new() } else { text.to_string() };
            PhoneField { key: request.key.clone(), title: request.title.clone(), text, secret }
        });
        if *told != field {
            told.clone_from(&field);
            self.link.send(&UiMessage::PhoneField { field });
        }
    }

    /// The open field's whole text, typed on the phone. Nothing without an
    /// open field, and nothing into a password.
    pub(super) fn phone_text(&mut self, text: &str) {
        let password = |r: &TextRequest| r.mode == crate::screens::TextMode::Password;
        if let Some(request) = self.keyboard.request() {
            if !password(request) {
                self.keyboard.set_text(text);
                self.publish_keyboard();
                self.typed_live();
            }
            return;
        }
        let Some((owner, typing)) = self.typing.as_mut().filter(|(_, t)| !password(&t.request)) else { return };
        typing.set_text(text);
        let (owner, key, text) = (*owner, typing.request.key.clone(), typing.text.clone());
        self.publish_typing();
        self.run_screen(owner, |s, ctx| s.text_entered(ctx, &key, &text, false));
        self.refresh_focus(false);
        self.pump();
    }

    pub(super) fn phone_key(&mut self, key: PhoneKey) {
        let open = self.keyboard.is_open() || self.typing.is_some();
        match key {
            PhoneKey::Type if !open && self.focused_text_field() => self.action(Action::Ok),
            PhoneKey::Done if self.keyboard.is_open() => {
                let text = self.keyboard.text().to_string();
                self.close_keyboard(Some(text));
            }
            PhoneKey::Done if open => self.end_typing(true),
            _ => {}
        }
    }

    /// An app chosen on the phone page opens as OK on its tile would.
    pub(super) fn phone_open(&mut self, app_id: &str) {
        if self.shared.gate().startup_locked() {
            return;
        }
        let Some(tile) = self.shared.find_tile(app_id).cloned() else { return };
        let top = self.top();
        self.run_screen(top, |_, ctx| ctx.open_tile(&tile));
        self.refresh_focus(false);
        self.pump();
    }

    /// Text typed in place (tests): the request's key and the text.
    pub fn typing(&self) -> Option<(String, String)> {
        self.typing.as_ref().map(|(_, t)| (t.request.key.clone(), t.text.clone()))
    }

    /// Whether the on-screen keyboard is open (tests).
    pub fn keyboard_open(&self) -> bool {
        self.keyboard.is_open()
    }

    /// The text in the on-screen keyboard's field (tests).
    pub fn keyboard_text(&self) -> String {
        self.keyboard.text().to_string()
    }

    /// The on-screen keyboard itself (tests read its keys).
    pub fn keyboard(&self) -> &Keyboard {
        &self.keyboard
    }
}
