//! The Buttons screen (Settings; "Buttons your way", owner 7 December 2026):
//! what each remote, keyboard and controller button does, changing one by
//! pressing it, the voice button, and reset to defaults.
//!
//! - The map is `input.json`, kept by the daemon (`buttons {action}` answered
//!   by `buttons {file}`); the rules are `launcher_core::buttons`, the same
//!   code the daemon runs, so the screen can say before asking why a change
//!   would be refused. The daemon applies the map to every key, remote button
//!   and controller, and keys it remaps reach the core as `input` messages:
//!   every screen and shell gets them (the input rule).
//! - "Press the button you want to use": the daemon's input test mode
//!   (`setup {inputTest}`) sends each press as `setupEvent {rawPress}` with
//!   its raw code; the core captures the input meanwhile, so OK and Back are
//!   recorded instead of acting. Home always ends a capture (it acts as Home),
//!   so a Home button can never be recorded and taken away; a capture also
//!   ends after [`LISTEN`] with nothing changed, and Cancel (a click) ends it.
//! - A button that does something else today asks first (the conflict
//!   warning); one the rules refuse (a locked key, the last OK of a
//!   controller) says why and keeps listening.
//! - "Press your voice button" records whichever code the remote sends
//!   (browser-search, a media or F-key, a vendor HID usage). When the button
//!   also sends a release within [`RELEASE_WAIT`], hold-to-talk is chosen,
//!   otherwise tap to start and stop; the choice stays changeable.
//!
//! Views: "" (the list), and for the contract test and the screenshots
//! "capture" (waiting for a button), "confirm" (the conflict warning) and
//! "voice" (waiting for the voice button).

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use launcher_core::buttons::{
    ASSIGNABLE, Button, EVERY_CONTROLLER, InputFile, KEYBOARD, VoiceMode, action_name, button_name, fixed_meaning,
    is_controller,
};
use launcher_core::protocol::{
    Action, ButtonsRequest, DaemonMessage, InputDevice, InputDeviceKind, RawPress, SetupEvent, SetupRequest, UiMessage,
};
use slint::{ComponentHandle, ModelRc, VecModel};

use super::{Ctx, Screen};
use crate::{ButtonRow, ButtonsState, ChoiceData};

pub const VIEWS: &[&str] = &["", "capture", "confirm", "voice"];

/// How long a capture waits for a press.
pub const LISTEN: Duration = Duration::from_secs(10);
/// How long the voice step waits for the button's release.
pub const RELEASE_WAIT: Duration = Duration::from_millis(2_500);
/// The `setupReply` id a capture timer wakes the screen with (never a real
/// request: those count up from 1; the setup wizard uses `u64::MAX`).
const WAKE: u64 = u64::MAX - 1;
/// The `setupReply` id of the countdown's once-a-second tick.
const TICK: u64 = u64::MAX - 2;
/// Back handlers.
const CAPTURE: &str = "capture";
const CONFIRM: &str = "confirm";
/// The devices were not listed: what to do (the reason goes to the log).
const DEVICES_NOT_LISTED: &str =
    "The remotes and controllers could not be listed. Unplug the receiver, plug it back in, then open Buttons again.";

pub fn make() -> Box<dyn Screen> {
    Box::new(Buttons::default())
}

/// What a capture is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Target {
    Action(Action),
    Voice,
}

#[derive(Clone, Debug)]
struct Capture {
    target: Target,
    hint: String,
    /// The voice step: the button pressed, waiting for its release.
    pressed: Option<(String, String)>,
}

/// A change that waits for "yes".
#[derive(Clone, Debug, PartialEq)]
enum Confirm {
    Assign { device: String, button: String, to: Action, voice_mode: Option<VoiceMode> },
    Reset { device: String },
}

#[derive(Default)]
struct Buttons {
    file: InputFile,
    devices: Vec<InputDevice>,
    devices_request: Option<u64>,
    device: String,
    message: Option<(String, bool)>,
    capture: Option<Capture>,
    confirm: Option<Confirm>,
    /// Bumped by every timer start; a timer that finds another round is stale.
    round: u64,
    fired: Rc<Cell<u64>>,
    /// The capture card's countdown: seconds left, and the timer that ticks
    /// it once a second. It runs only while a capture waits for a press
    /// (nothing ticks on an idle screen: a text update, like the clock).
    left: u64,
    ticker: slint::Timer,
}

fn state<'a>(ctx: &'a Ctx) -> ButtonsState<'a> {
    ctx.ui.global::<ButtonsState>()
}

fn model<T: Clone + 'static>(items: Vec<T>) -> ModelRc<T> {
    ModelRc::from(Rc::new(VecModel::from(items)))
}

/// The devices of `--sample` and the tests: a remote and one controller.
fn sample_devices() -> Vec<InputDevice> {
    vec![
        InputDevice { id: KEYBOARD.into(), kind: InputDeviceKind::Remote, name: "Remote or keyboard".into() },
        InputDevice { id: "xinput-0".into(), kind: InputDeviceKind::Gamepad, name: "Controller 1".into() },
    ]
}

/// The buttons in words ("Search key, Remote Voice button"), or `none`.
fn names(buttons: &[Button], none: &str) -> String {
    if buttons.is_empty() { none.into() } else { buttons.iter().map(button_name).collect::<Vec<_>>().join(", ") }
}

fn button_words(text: &str) -> String {
    text.parse::<Button>().map(|b| button_name(&b)).unwrap_or_else(|_| "button".into())
}

fn mode_words(mode: VoiceMode) -> &'static str {
    match mode {
        VoiceMode::Tap => "Press to start, press again to stop",
        VoiceMode::Hold => "Hold while you talk",
    }
}

impl Buttons {
    fn devices(&self) -> Vec<(String, String)> {
        let mut out: Vec<(String, String)> = vec![(KEYBOARD.into(), "Remote and keyboard".into())];
        let pads: Vec<&InputDevice> = self.devices.iter().filter(|d| is_controller(&d.id)).collect();
        for d in &pads {
            out.push((d.id.clone(), d.name.clone()));
        }
        if !pads.is_empty() {
            out.push((EVERY_CONTROLLER.into(), "Every controller".into()));
        }
        out
    }

    fn device_name(&self) -> String {
        self.devices().into_iter().find(|(id, _)| *id == self.device).map(|(_, n)| n).unwrap_or_default()
    }

    fn show(&self, ctx: &Ctx, view: &str) {
        let s = state(ctx);
        s.set_view(view.into());
        self.show_list(ctx);
        let (message, warning) = self.message.clone().unwrap_or_default();
        s.set_message(message.into());
        s.set_message_warning(warning);
        s.set_countdown("".into());
        if let Some(c) = &self.capture {
            let (title, text) = match (c.target, &c.pressed) {
                (Target::Voice, None) => (
                    "Press your voice button".to_string(),
                    "Press the button you talk with, hold it down for a moment, then let go.".to_string(),
                ),
                (Target::Voice, Some((_, button))) => {
                    (format!("Got it: the {}.", button_words(button)), "Now let go of the button.".to_string())
                }
                (Target::Action(a), _) => (
                    format!("Press the button you want to use for {}", action_name(a)),
                    format!(
                        "Waiting for a button… If nothing is pressed for {} seconds, nothing changes.",
                        LISTEN.as_secs()
                    ),
                ),
            };
            s.set_capture_title(title.into());
            s.set_capture_text(text.into());
            s.set_capture_hint(c.hint.as_str().into());
            let counting = c.pressed.is_none() && self.left > 0;
            s.set_countdown(if counting { self.left.to_string().into() } else { "".into() });
        }
        if let Some(c) = &self.confirm {
            let (title, text, yes, no) = match c {
                Confirm::Assign { button, to, device, .. } => {
                    let now =
                        self.file.map().action_of(device, &button.parse().unwrap_or(Button::Key { vk: 0, mods: 0 }));
                    let now = now.map(action_name).unwrap_or_default();
                    let to = action_name(*to);
                    (
                        format!("Use the {} for {to} instead?", button_words(button)),
                        format!(
                            "The {} does {now} now. If you use it for {to}, it no longer does {now}.",
                            button_words(button)
                        ),
                        format!("Use it for {to}"),
                        format!("Keep it for {now}"),
                    )
                }
                Confirm::Reset { .. } => (
                    format!("Make the buttons of the {} work as they came?", self.device_name().to_lowercase()),
                    "Your changes to them are undone.".into(),
                    "Reset".into(),
                    "Keep these buttons".into(),
                ),
            };
            s.set_confirm_title(title.into());
            s.set_confirm_text(text.into());
            s.set_yes_text(yes.into());
            s.set_no_text(no.into());
        }
    }

    fn show_list(&self, ctx: &Ctx) {
        let s = state(ctx);
        let devices = self
            .devices()
            .into_iter()
            .map(|(id, n)| ChoiceData { value: id.into(), label: n.into(), disabled: false })
            .collect();
        s.set_devices(model(devices));
        s.set_device(self.device.as_str().into());
        let map = self.file.map();
        let pad = is_controller(&self.device);
        let rows = ASSIGNABLE
            .iter()
            .map(|a| {
                let mut text = names(&map.buttons_for(&self.device, *a), "No button yet");
                if pad && matches!(a, Action::Up | Action::Down | Action::Left | Action::Right) {
                    let fixed = "Cross-shaped pad and left stick";
                    text = if text == "No button yet" { fixed.into() } else { format!("{fixed}, {text}") };
                }
                if pad && *a == Action::Home {
                    text = format!("{text}, Back and Start held together");
                }
                ButtonRow { action: action_name(*a).into(), buttons: text.into() }
            })
            .collect();
        s.set_rows(model(rows));
        let voice = map.buttons_for(&self.device, Action::Voice);
        s.set_voice_buttons(names(&voice, "No voice button yet. Choose this, then press it.").into());
        let modes = [VoiceMode::Tap, VoiceMode::Hold]
            .into_iter()
            .map(|m| ChoiceData { value: mode_value(m).into(), label: mode_words(m).into(), disabled: false })
            .collect();
        s.set_voice_modes(model(modes));
        s.set_voice_mode(mode_value(self.file.voice_mode).into());
        s.set_hold_home(self.file.hold_for_home);
    }

    fn view(&self) -> &'static str {
        if self.capture.is_some() {
            "capture"
        } else if self.confirm.is_some() {
            "confirm"
        } else {
            "list"
        }
    }

    fn refresh(&self, ctx: &Ctx) {
        self.show(ctx, self.view());
    }

    // ----- Capture -----

    /// Starts a timer that wakes the screen through the core (as the setup
    /// wizard's timers do); a newer round makes it stale.
    fn arm(&mut self, wait: Duration) {
        self.round += 1;
        let (round, fired) = (self.round, self.fired.clone());
        slint::Timer::single_shot(wait, move || {
            fired.set(round);
            crate::app::deliver(DaemonMessage::SetupReply { id: WAKE, ok: true, result: None, message: None });
        });
    }

    /// Starts the countdown from the full wait.
    fn count_down(&mut self) {
        self.left = LISTEN.as_secs();
        self.ticker.start(slint::TimerMode::Repeated, Duration::from_secs(1), || {
            crate::app::deliver(DaemonMessage::SetupReply { id: TICK, ok: true, result: None, message: None });
        });
    }

    fn tick(&mut self, ctx: &mut Ctx) {
        if self.capture.as_ref().is_none_or(|c| c.pressed.is_some()) {
            self.ticker.stop();
            return;
        }
        self.left = self.left.saturating_sub(1);
        if self.left == 0 {
            self.ticker.stop();
        }
        self.refresh(ctx);
    }

    fn start_capture(&mut self, ctx: &mut Ctx, target: Target) {
        self.message = None;
        self.confirm = None;
        self.capture = Some(Capture { target, hint: String::new(), pressed: None });
        ctx.setup(SetupRequest::InputTest { on: true });
        ctx.capture_input(true);
        ctx.push_back(CAPTURE);
        self.arm(LISTEN);
        self.count_down();
        self.refresh(ctx);
        ctx.focus_item("buttons-cancel");
    }

    /// The daemon leaves test mode and the keys act again.
    fn stop_capture(&mut self, ctx: &mut Ctx) {
        self.ticker.stop();
        self.left = 0;
        if self.capture.take().is_some() {
            ctx.setup(SetupRequest::InputTest { on: false });
            ctx.capture_input(false);
            ctx.pop_back(CAPTURE);
        }
        self.round += 1;
    }

    /// Back to the list, with the focus on `item`.
    fn back_to_list(&mut self, ctx: &mut Ctx, item: &str) {
        self.stop_capture(ctx);
        if self.confirm.take().is_some() {
            ctx.pop_back(CONFIRM);
        }
        self.refresh(ctx);
        ctx.focus_item(item);
    }

    /// The device a press counts for: the chosen one when it is "every
    /// controller" and a controller pressed, else the one that pressed.
    fn device_of(&self, press: &RawPress) -> String {
        if self.device == EVERY_CONTROLLER && is_controller(&press.device_id) {
            EVERY_CONTROLLER.into()
        } else {
            press.device_id.clone()
        }
    }

    /// Why this press cannot do `to`, or `None` (a dry run of the daemon's rules).
    fn refusal(&self, device: &str, button: &str, to: Action) -> Option<String> {
        if let Some(why) = fixed_meaning(device, button) {
            return Some(why);
        }
        self.file.clone().assign(device, button, Some(to)).err()
    }

    fn press(&mut self, ctx: &mut Ctx, press: &RawPress) {
        let Some(capture) = self.capture.clone() else { return };
        if press.device_id == "mouse" {
            return;
        }
        let device = self.device_of(press);
        match (capture.target, &capture.pressed) {
            (Target::Action(to), _) if !press.released => {
                if let Some(why) = self.refusal(&device, &press.button, to) {
                    self.hint(ctx, why);
                    return;
                }
                self.stop_capture(ctx);
                self.device = device.clone();
                self.ask_or_assign(ctx, device, press.button.clone(), to, None);
            }
            (Target::Voice, None) if !press.released => {
                if let Some(why) = self.refusal(&device, &press.button, Action::Voice) {
                    self.hint(ctx, why);
                    return;
                }
                if let Some(c) = &mut self.capture {
                    c.pressed = Some((device, press.button.clone()));
                    c.hint.clear();
                }
                self.ticker.stop();
                self.arm(RELEASE_WAIT);
                self.refresh(ctx);
            }
            (Target::Voice, Some((device, button))) if press.released && *button == press.button => {
                let (device, button) = (device.clone(), button.clone());
                self.finish_voice(ctx, device, button, VoiceMode::Hold);
            }
            _ => {}
        }
    }

    fn hint(&mut self, ctx: &mut Ctx, why: String) {
        if let Some(c) = &mut self.capture {
            c.hint = format!("{why} Press another button.");
        }
        self.arm(LISTEN);
        self.count_down();
        self.refresh(ctx);
    }

    fn finish_voice(&mut self, ctx: &mut Ctx, device: String, button: String, mode: VoiceMode) {
        self.stop_capture(ctx);
        self.device = device.clone();
        self.ask_or_assign(ctx, device, button, Action::Voice, Some(mode));
    }

    /// A button that does something else today asks first.
    fn ask_or_assign(&mut self, ctx: &mut Ctx, device: String, button: String, to: Action, mode: Option<VoiceMode>) {
        let now = button.parse::<Button>().ok().and_then(|b| self.file.map().action_of(&device, &b));
        let change = Confirm::Assign { device, button, to, voice_mode: mode };
        if now.is_some_and(|n| n != to) {
            self.confirm = Some(change);
            ctx.push_back(CONFIRM);
            self.refresh(ctx);
            ctx.focus_item("buttons-yes");
        } else {
            self.apply(ctx, change);
        }
    }

    fn apply(&mut self, ctx: &mut Ctx, change: Confirm) {
        let focus = match change {
            Confirm::Assign { device, button, to, voice_mode } => {
                ctx.send(UiMessage::Buttons(ButtonsRequest::Set { device, button, to: Some(to) }));
                if let Some(mode) = voice_mode {
                    ctx.send(UiMessage::Buttons(ButtonsRequest::VoiceMode { mode }));
                }
                if to == Action::Voice {
                    "buttons-voice".to_string()
                } else {
                    ASSIGNABLE.iter().position(|a| *a == to).map(|i| format!("buttons-action-{i}")).unwrap_or_default()
                }
            }
            Confirm::Reset { device } => {
                ctx.send(UiMessage::Buttons(ButtonsRequest::Reset { device: Some(device) }));
                "buttons-reset".into()
            }
        };
        self.back_to_list(ctx, &focus);
    }

    fn timer(&mut self, ctx: &mut Ctx) {
        if self.fired.get() != self.round {
            return;
        }
        let Some(c) = self.capture.clone() else { return };
        match (c.target, c.pressed) {
            // The voice button sent no release: tap to start and stop.
            (Target::Voice, Some((device, button))) => self.finish_voice(ctx, device, button, VoiceMode::Tap),
            (target, _) => {
                self.message = Some(("No button was pressed, so nothing changed.".into(), false));
                let focus = match target {
                    Target::Voice => "buttons-voice".to_string(),
                    Target::Action(a) => ASSIGNABLE
                        .iter()
                        .position(|x| *x == a)
                        .map(|i| format!("buttons-action-{i}"))
                        .unwrap_or_default(),
                };
                self.back_to_list(ctx, &focus);
            }
        }
    }

    // ----- The sample views -----

    fn sample_press(button: &str) -> RawPress {
        RawPress { device_id: KEYBOARD.into(), button: button.into(), action: None, released: false }
    }
}

fn mode_value(mode: VoiceMode) -> &'static str {
    match mode {
        VoiceMode::Tap => "tap",
        VoiceMode::Hold => "hold",
    }
}

impl Screen for Buttons {
    fn enter(&mut self, ctx: &mut Ctx, view: &str) {
        self.ticker.stop();
        *self = Buttons { fired: self.fired.clone(), round: self.round + 1, ..Buttons::default() };
        self.device = KEYBOARD.into();
        if ctx.shared.offline {
            self.devices = sample_devices();
        } else {
            self.devices_request = Some(ctx.setup(SetupRequest::InputDevices));
        }
        ctx.send(UiMessage::Buttons(ButtonsRequest::Get));
        self.show(ctx, "list");
        ctx.focus_item("buttons-back");
        match view {
            "capture" => self.start_capture(ctx, Target::Action(Action::Menu)),
            "voice" => self.start_capture(ctx, Target::Voice),
            "confirm" => {
                // F5 made Menu, then pressed for Voice: the conflict warning.
                self.file.assign(KEYBOARD, "key:116", Some(Action::Menu)).ok();
                ctx.send(UiMessage::Buttons(ButtonsRequest::Set {
                    device: KEYBOARD.into(),
                    button: "key:116".into(),
                    to: Some(Action::Menu),
                }));
                self.start_capture(ctx, Target::Action(Action::Voice));
                self.press(ctx, &Self::sample_press("key:116"));
            }
            _ => {}
        }
    }

    fn leave(&mut self, ctx: &mut Ctx) {
        // Leaving mid-capture (Home) must not leave the daemon in test mode.
        self.stop_capture(ctx);
        self.confirm = None;
    }

    fn select(&mut self, ctx: &mut Ctx, item: &str) {
        match item {
            "buttons-back" => ctx.close(),
            // Only a click reaches it while a capture listens.
            "buttons-cancel" => {
                let focus = match self.capture.as_ref().map(|c| c.target) {
                    Some(Target::Action(a)) => ASSIGNABLE
                        .iter()
                        .position(|x| *x == a)
                        .map(|i| format!("buttons-action-{i}"))
                        .unwrap_or_default(),
                    _ => "buttons-voice".into(),
                };
                self.back_to_list(ctx, &focus);
            }
            "buttons-voice" => self.start_capture(ctx, Target::Voice),
            "buttons-reset" => {
                self.confirm = Some(Confirm::Reset { device: self.device.clone() });
                ctx.push_back(CONFIRM);
                self.refresh(ctx);
                ctx.focus_item("buttons-no");
            }
            "buttons-yes" => {
                if let Some(change) = self.confirm.clone() {
                    self.apply(ctx, change);
                }
            }
            "buttons-no" => {
                let focus = match &self.confirm {
                    Some(Confirm::Reset { .. }) => "buttons-reset".to_string(),
                    Some(Confirm::Assign { to: Action::Voice, .. }) => "buttons-voice".into(),
                    Some(Confirm::Assign { to, .. }) => ASSIGNABLE
                        .iter()
                        .position(|a| a == to)
                        .map(|i| format!("buttons-action-{i}"))
                        .unwrap_or_default(),
                    None => "buttons-back".into(),
                };
                self.back_to_list(ctx, &focus);
            }
            _ => {
                if let Some(device) = item.strip_prefix("buttons-device-") {
                    if self.devices().iter().any(|(id, _)| id == device) {
                        self.device = device.into();
                        self.message = None;
                        self.refresh(ctx);
                    }
                } else if item == "buttons-hold-home" {
                    let on = !self.file.hold_for_home;
                    ctx.send(UiMessage::Buttons(ButtonsRequest::HoldForHome { on }));
                } else if let Some(mode) = item.strip_prefix("buttons-voice-mode-") {
                    let mode = if mode == "hold" { VoiceMode::Hold } else { VoiceMode::Tap };
                    ctx.send(UiMessage::Buttons(ButtonsRequest::VoiceMode { mode }));
                } else if let Some(a) = item
                    .strip_prefix("buttons-action-")
                    .and_then(|i| i.parse::<usize>().ok())
                    .and_then(|i| ASSIGNABLE.get(i))
                {
                    self.start_capture(ctx, Target::Action(*a));
                }
            }
        }
    }

    fn back(&mut self, ctx: &mut Ctx, key: &str) {
        // The capture takes no Back (it records it); a confirmation does.
        if key == CONFIRM {
            self.select(ctx, "buttons-no");
        }
    }

    fn message(&mut self, ctx: &mut Ctx, message: &DaemonMessage) {
        match message {
            DaemonMessage::Buttons { file, ok, message } => {
                self.file = file.clone();
                if let Some(m) = message {
                    self.message = Some((m.clone(), !ok));
                }
                self.refresh(ctx);
            }
            DaemonMessage::SetupReply { id: WAKE, .. } => self.timer(ctx),
            DaemonMessage::SetupReply { id: TICK, .. } => self.tick(ctx),
            // The devices, or why they could not be listed (code-quality
            // review #5: an error is not an empty list).
            DaemonMessage::SetupReply { id, ok, result, message } if Some(*id) == self.devices_request => {
                let found = match (ok, result) {
                    (true, Some(r)) => serde_json::from_value(r.clone()).map_err(|e| e.to_string()),
                    _ => Err(message.clone().unwrap_or_else(|| "the daemon gave no reason.".into())),
                };
                match found {
                    Ok(devices) => self.devices = devices,
                    Err(e) => {
                        // The reason goes to the log: from the sofa it means nothing.
                        eprintln!("The remotes and controllers could not be listed: {e}");
                        self.message = Some((DEVICES_NOT_LISTED.into(), true));
                    }
                }
                self.refresh(ctx);
            }
            DaemonMessage::SetupEvent { event: SetupEvent::DevicesChanged { devices } } => {
                self.devices = devices.clone();
                self.refresh(ctx);
            }
            DaemonMessage::SetupEvent { event: SetupEvent::RawPress { press } } => self.press(ctx, press),
            _ => {}
        }
    }

    fn data_changed(&mut self, ctx: &mut Ctx) {
        self.refresh(ctx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sample_devices_are_a_remote_and_a_controller() {
        let b = Buttons { devices: sample_devices(), device: KEYBOARD.into(), ..Buttons::default() };
        let ids: Vec<String> = b.devices().into_iter().map(|(id, _)| id).collect();
        assert_eq!(ids, ["keyboard", "xinput-0", "xinput"]);
    }

    #[test]
    fn refusals_come_from_the_shared_rules() {
        let b = Buttons::default();
        assert!(b.refusal(KEYBOARD, "key:27", Action::Menu).is_some());
        assert!(b.refusal("xinput-0", "dpadUp", Action::Menu).is_some());
        assert!(b.refusal(KEYBOARD, "key:116", Action::Voice).is_none());
        assert_eq!(launcher_core::buttons::slot_of("xinput-0"), Some(0));
    }
}
