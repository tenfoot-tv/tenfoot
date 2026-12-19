//! Settings, Voice (ui/screens/settings/voice.slint): voice to text on or
//! off, the speech model download and the microphone. Everything comes from
//! the daemon's `voiceStatus` (`Shared.voice`) and goes back as `voice`
//! requests; the daemon owns the microphone and the download (rule 1).

use launcher_core::protocol::{ModelState, UiMessage, VoiceRequest, VoiceStatus};
use slint::ComponentHandle;

use super::{Ctx, model};
use crate::{ChoiceData, VoiceSettings};

pub const VIEW: &str = "voice";
const AUTOMATIC: &str = "auto";

/// What the view shows, worked out from the daemon's status.
#[derive(Debug, PartialEq)]
struct Shown {
    model: &'static str,
    model_line: String,
    model_button: String,
    /// (value, label): "auto" first, then each microphone by its place.
    microphones: Vec<(String, String)>,
    microphone: String,
    microphone_line: String,
}

fn shown(status: Option<&VoiceStatus>) -> Shown {
    let Some(v) = status else {
        return Shown {
            model: "missing",
            model_line: "Waiting for Tenfoot’s helper…".into(),
            model_button: String::new(),
            microphones: Vec::new(),
            microphone: AUTOMATIC.into(),
            microphone_line: String::new(),
        };
    };
    let size = format!("about {} MB", v.model_mb);
    let (model, model_line) = match (&v.model, v.engine) {
        (_, false) => ("none", "This copy of Tenfoot was built without speech recognition.".to_string()),
        (ModelState::Missing, _) => {
            ("missing", format!("Voice needs the speech model ({size}). It is not downloaded yet."))
        }
        (ModelState::Downloading { percent }, _) => {
            ("downloading", format!("Downloading the speech model: {percent}%"))
        }
        (ModelState::Ready, _) => ("ready", "The speech model is ready.".to_string()),
        (ModelState::Failed { message }, _) => ("failed", format!("The download did not finish: {message}")),
    };
    let mut microphones = vec![(AUTOMATIC.to_string(), "Automatic".to_string())];
    microphones.extend(v.microphones.iter().enumerate().map(|(i, m)| (i.to_string(), m.name.clone())));
    let microphone = v
        .microphone
        .as_ref()
        .and_then(|id| v.microphones.iter().position(|m| &m.id == id))
        .map_or_else(|| AUTOMATIC.to_string(), |i| i.to_string());
    let microphone_line = match (&v.microphone, &v.listening_with) {
        (Some(id), _) if !v.microphones.iter().any(|m| &m.id == id) => {
            format!("The chosen microphone ({id}) is not plugged in.")
        }
        (_, Some(name)) => format!("Listening with: {name}"),
        _ => String::new(),
    };
    Shown {
        model,
        model_line,
        model_button: format!("Voice: download the speech model, {size}"),
        microphones,
        microphone,
        microphone_line,
    }
}

pub fn show(ctx: &Ctx) {
    let s = shown(ctx.shared.voice.as_ref());
    let g = ctx.ui.global::<VoiceSettings>();
    g.set_enabled(ctx.shared.voice.as_ref().is_none_or(|v| v.enabled));
    g.set_model(s.model.into());
    g.set_model_line(s.model_line.into());
    g.set_model_button(s.model_button.into());
    g.set_microphones(model(
        s.microphones
            .into_iter()
            .map(|(value, label)| ChoiceData { value: value.into(), label: label.into(), disabled: false })
            .collect(),
    ));
    g.set_microphone(s.microphone.into());
    g.set_microphone_line(s.microphone_line.into());
}

/// Opening the view asks for a fresh status (the microphone list may have changed).
pub fn open(ctx: &mut Ctx) {
    show(ctx);
    ctx.send(UiMessage::Voice(VoiceRequest::Status));
}

/// A press on one of the view's items; false when the item is not the view's.
pub fn select(ctx: &mut Ctx, item: &str) -> bool {
    let settings = |enabled, microphone| UiMessage::Voice(VoiceRequest::Settings { enabled, microphone });
    match item {
        "voice-on" => {
            let on = ctx.shared.voice.as_ref().is_none_or(|v| v.enabled);
            ctx.send(settings(Some(!on), None));
        }
        "voice-model" => ctx.send(UiMessage::Voice(VoiceRequest::Download)),
        "voice-buttons" => ctx.open("buttons", ""),
        _ => {
            let Some(choice) = item.strip_prefix("voice-mic-") else { return false };
            let id = match choice {
                AUTOMATIC => Some(String::new()),
                i => i
                    .parse::<usize>()
                    .ok()
                    .and_then(|i| ctx.shared.voice.as_ref().and_then(|v| v.microphones.get(i)).map(|m| m.id.clone())),
            };
            if let Some(id) = id {
                ctx.ui.global::<VoiceSettings>().set_microphone(choice.into());
                ctx.send(settings(None, Some(id)));
            }
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use launcher_core::protocol::MicrophoneInfo;

    fn status() -> VoiceStatus {
        VoiceStatus {
            enabled: true,
            engine: true,
            model: ModelState::Missing,
            model_mb: 60,
            microphones: vec![
                MicrophoneInfo { id: "Remote".into(), name: "Remote".into(), usb: true },
                MicrophoneInfo { id: "Webcam".into(), name: "Webcam".into(), usb: true },
            ],
            microphone: None,
            listening_with: Some("Remote".into()),
        }
    }

    #[test]
    fn the_download_says_its_size() {
        let s = shown(Some(&status()));
        assert_eq!(s.model, "missing");
        assert_eq!(s.model_button, "Voice: download the speech model, about 60 MB");
        assert!(s.model_line.contains("about 60 MB"));
    }

    #[test]
    fn microphones_are_chosen_by_place() {
        let mut v = status();
        assert_eq!(shown(Some(&v)).microphone, "auto");
        v.microphone = Some("Webcam".into());
        let s = shown(Some(&v));
        assert_eq!(s.microphone, "1");
        assert_eq!(s.microphones.len(), 3);
        assert_eq!(s.microphones[2], ("1".to_string(), "Webcam".to_string()));
    }

    #[test]
    fn a_missing_microphone_is_said() {
        let mut v = status();
        v.microphone = Some("Old headset".into());
        let s = shown(Some(&v));
        assert_eq!(s.microphone, "auto");
        assert!(s.microphone_line.contains("not plugged in"));
    }

    #[test]
    fn no_engine_wins_over_the_model() {
        let mut v = status();
        v.engine = false;
        v.model = ModelState::Ready;
        assert_eq!(shown(Some(&v)).model, "none");
    }
}
