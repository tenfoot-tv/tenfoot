//! The app side of voice to text: what was heard and what it did.

use super::*;
use crate::core::keyboard::TextMode;
use launcher_core::admin::Guarded;

/// Said when words are heard while a password is typed.
const PASSWORD_NOT_BY_VOICE: &str = "A password is never typed by voice. Type it with the keys.";

impl App {
    // ----- Voice to text -----

    pub(super) fn send_voice(&mut self, request: VoiceRequest) {
        self.link.send(&UiMessage::Voice(request));
        // The offline link answers at once.
        self.pump();
    }

    /// Shows the voice overlay: `phase` "" hides it; "heard" and "failed" go
    /// by themselves after a few seconds.
    pub(super) fn show_voice(&mut self, phase: &str, heard: &str, outcome: &str, hold: bool) {
        let v = self.ui.global::<Voice>();
        v.set_phase(phase.into());
        v.set_heard(heard.into());
        v.set_outcome(outcome.into());
        v.set_hold(hold);
        self.voice_timer.stop();
        if matches!(phase, "heard" | "failed") && self.options.manage_window {
            let weak = CURRENT.with(|c| c.borrow().clone());
            self.voice_timer.start(TimerMode::SingleShot, VOICE_RESULT_FOR, move || {
                if let Some(app) = weak.as_ref().and_then(std::rc::Weak::upgrade)
                    && let Ok(app) = app.try_borrow()
                {
                    app.ui.global::<Voice>().set_phase("".into());
                }
            });
        }
    }

    /// The daemon's microphone and recognizer.
    pub(super) fn voice_state(&mut self, state: &VoiceState) {
        self.listening = matches!(state, VoiceState::Listening { .. });
        match state {
            VoiceState::Idle => self.show_voice("", "", "", false),
            VoiceState::Listening { hold } => self.show_voice("listening", "", "", *hold),
            VoiceState::Recognizing => self.show_voice("working", "", "", false),
            VoiceState::Failed { message } => self.show_voice("failed", message, "", false),
            // A password is never typed by voice, and what was heard is not
            // shown either: it may be the password, said to the room.
            VoiceState::Heard { .. } if self.typing_password() => {
                self.show_voice("heard", "", PASSWORD_NOT_BY_VOICE, false);
            }
            VoiceState::Heard { text } => {
                let outcome = self.use_words(text);
                self.show_voice("heard", &for_text_field(text), &outcome, false);
            }
        }
    }

    /// A password is being typed: on Tenfoot's keyboard, or in place.
    fn typing_password(&self) -> bool {
        let password = |r: &TextRequest| r.mode == TextMode::Password;
        self.keyboard.request().is_some_and(password) || self.typing.as_ref().is_some_and(|(_, t)| password(&t.request))
    }

    /// What the words do: typed into the field being typed in, else a
    /// command (`launcher_core::voice::interpret`). Returns what happens, in words.
    pub(super) fn use_words(&mut self, heard: &str) -> String {
        if self.typing_password() {
            return PASSWORD_NOT_BY_VOICE.into();
        }
        let text = for_text_field(heard);
        if self.keyboard.is_open() {
            let before = self.keyboard.text().to_string();
            if !before.is_empty() && !before.ends_with(' ') {
                self.keyboard.type_char(' ');
            }
            text.chars().for_each(|c| self.keyboard.type_char(c));
            self.publish_keyboard();
            self.typed_live();
            return "Typed in. Press Done when it is right.".into();
        }
        if self.typing_here() || self.focused_text_field() {
            let typed_before = self.typing.as_ref().is_some_and(|(_, t)| !t.text.is_empty() && !t.text.ends_with(' '));
            let mut chars: Vec<char> = text.chars().collect();
            if typed_before {
                chars.insert(0, ' ');
            }
            for c in chars {
                if !self.type_in_place(Some(c)) {
                    break;
                }
            }
            return "Typed in. Press OK when it is right.".into();
        }
        let tiles: Vec<(String, String)> =
            self.shared.rows.iter().flat_map(|r| r.tiles.iter()).map(|t| (t.id.clone(), t.name.clone())).collect();
        let top = self.top();
        match interpret(&text, &tiles) {
            VoiceCommand::Open(id) => {
                let Some(tile) = self.shared.find_tile(&id).cloned() else {
                    return "Try 'open' and an app name.".into();
                };
                self.run_screen(top, |_, ctx| ctx.open_tile(&tile));
                format!("Opening {}.", tile.name)
            }
            VoiceCommand::NoSuchApp(name) => format!("There is no app called “{name}” on the home screen."),
            VoiceCommand::Home => {
                self.go_home(true);
                "Going home.".into()
            }
            VoiceCommand::Settings => {
                self.open("settings", "");
                "Opening Settings.".into()
            }
            VoiceCommand::Search(words) => {
                let said = if words.is_empty() {
                    "Opening the app list.".to_string()
                } else {
                    format!("Looking for “{words}” in the app list.")
                };
                *self.shared.voice_search.borrow_mut() = Some(words);
                // Through the code only when adding apps asks for it, as the
                // Add an app tile does.
                self.run_screen(top, |_, ctx| ctx.open_guarded(Guarded::AddingApps, "add-app"));
                said
            }
            VoiceCommand::Unknown => "Try 'open' and an app name.".into(),
        }
    }

    /// Whether the microphone is open, as the overlay shows it (tests).
    pub fn listening(&self) -> bool {
        self.listening
    }
}
