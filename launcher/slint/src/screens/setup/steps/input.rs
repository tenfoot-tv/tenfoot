//! Step 3: find the connected remotes, controllers and mice and test each
//! button that matters (arrows, OK, Back, Home); setup/steps/InputTest.tsx.
//! A button that does not register can be replaced by another (remapping).
//!
//! While a test listens, the daemon is in test mode (`inputTest {on}`) and
//! sends every press as `setupEvent rawPress`: that is the only thing the
//! test reads. The core captures the input meanwhile (`Ctx::capture_input`):
//! no key and no daemon `input` acts, so OK and Back are recorded instead of
//! choosing or leaving. Home still acts (it ends the capture and opens the
//! list of steps); a click still stops the test.
//!
//! The "button didn't register" path uses the Buttons screen's rules
//! (`launcher_core::buttons`): a button that always keeps its meaning (the
//! D-pad, a keyboard's arrows, Enter, Escape and Home) or a Home button is
//! not taken, the person is told why and the test keeps listening. "Press your
//! voice button" opens the Buttons screen's voice step (`buttons`, view `voice`).

use std::collections::BTreeMap;
use std::time::Duration;

use launcher_core::protocol::{InputDevice, InputDeviceKind, RawPress, SetupEvent, SetupRequest, TestAction};
use serde_json::Value;

use super::{NORMAL, Show, Step, WARNING, act, line, row};
use crate::screens::setup::progress::Progress;
use crate::screens::setup::wiz::{Wiz, model, name_of, parse, strings};

const SEQUENCE: [TestAction; 7] = [
    TestAction::Up,
    TestAction::Down,
    TestAction::Left,
    TestAction::Right,
    TestAction::Ok,
    TestAction::Back,
    TestAction::Home,
];
/// How long to wait for a press before offering another button.
const LISTEN: Duration = Duration::from_secs(12);
/// Timer tags: the button test's phase timer, the mouse test's.
const TAG_MOUSE: u64 = 0;

fn button_name(a: TestAction) -> &'static str {
    match a {
        TestAction::Up => "Up",
        TestAction::Down => "Down",
        TestAction::Left => "Left",
        TestAction::Right => "Right",
        TestAction::Ok => "OK",
        TestAction::Back => "Back",
        TestAction::Home => "Home",
    }
}

fn prompt(kind: InputDeviceKind, a: TestAction) -> String {
    if kind == InputDeviceKind::Gamepad {
        return match a {
            TestAction::Ok => {
                "Press the bottom button on the right of the controller (A on Xbox, Cross on PlayStation).".into()
            }
            TestAction::Back => "Press the right button (B on Xbox, Circle on PlayStation).".into(),
            TestAction::Home => {
                "Press the round button in the middle, or hold the two small buttons in the middle together.".into()
            }
            _ => format!("Press {} on the cross-shaped pad.", button_name(a)),
        };
    }
    match a {
        TestAction::Ok => "Press OK on the remote. It is often the middle button.".into(),
        TestAction::Back => "Press Back on the remote.".into(),
        TestAction::Home => "Press Home on the remote.".into(),
        _ => format!("Press the {} arrow on the remote.", button_name(a)),
    }
}

fn kind_name(kind: InputDeviceKind) -> &'static str {
    match kind {
        InputDeviceKind::Remote => "remote",
        InputDeviceKind::Gamepad => "controller",
        InputDeviceKind::Mouse => "mouse",
    }
}

fn summary(results: Option<&BTreeMap<String, String>>) -> String {
    let Some(results) = results else { return "Not tested yet".into() };
    let skipped = results.values().filter(|v| *v == "skipped").count();
    let remapped = results.values().filter(|v| *v == "remapped").count();
    if skipped == 1 {
        "1 button did not work".into()
    } else if skipped > 1 {
        format!("{skipped} buttons did not work")
    } else if remapped == 1 {
        "Works, 1 button changed".into()
    } else if remapped > 1 {
        format!("Works, {remapped} buttons changed")
    } else {
        "Works".into()
    }
}

/// The daemon leaves test mode and the keys act again.
fn stop_listening(w: &mut Wiz) {
    w.request(SetupRequest::InputTest { on: false });
    w.ctx.capture_input(false);
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Phase {
    Listen,
    Remap,
}

/// One device being tested.
struct Test {
    device: InputDevice,
    index: usize,
    phase: Phase,
    hint: Option<String>,
    results: BTreeMap<String, String>,
    map: BTreeMap<TestAction, String>,
    /// The mouse test: the mouse moved.
    moved: bool,
    /// Bumped on every phase change; older timers are ignored.
    round: u64,
}

impl Test {
    fn action(&self) -> TestAction {
        SEQUENCE[self.index]
    }

    fn matches(&self, p: &RawPress) -> bool {
        let kind = self.device.kind;
        p.device_id == self.device.id
            || (p.device_id == "daemon" && kind != InputDeviceKind::Mouse)
            || (p.device_id == "keyboard" && kind == InputDeviceKind::Remote)
    }
}

#[derive(Default)]
pub struct Input {
    devices: Option<Vec<InputDevice>>,
    /// Why the devices could not be listed (the daemon's sentence).
    error: Option<String>,
    testing: Option<Test>,
}

impl Input {
    fn find(&mut self, w: &mut Wiz) {
        w.request(SetupRequest::InputDevices);
    }

    fn arm(&mut self, w: &mut Wiz) {
        if let Some(t) = &mut self.testing {
            t.round += 1;
            if t.device.kind == InputDeviceKind::Mouse {
                if !t.moved {
                    w.timer(LISTEN * 2, TAG_MOUSE);
                }
            } else {
                w.timer(LISTEN, t.round);
            }
        }
    }

    fn start_test(&mut self, w: &mut Wiz, device: InputDevice) {
        if device.kind != InputDeviceKind::Mouse {
            w.request(SetupRequest::InputTest { on: true });
            w.ctx.capture_input(true);
        }
        self.testing = Some(Test {
            device,
            index: 0,
            phase: Phase::Listen,
            hint: None,
            results: BTreeMap::new(),
            map: BTreeMap::new(),
            moved: false,
            round: 0,
        });
        self.arm(w);
    }

    fn advance(&mut self, w: &mut Wiz, outcome: &str) {
        let Some(t) = &mut self.testing else { return };
        t.results.insert(name_of(&t.action()), outcome.into());
        t.hint = None;
        t.phase = Phase::Listen;
        if t.index + 1 < SEQUENCE.len() {
            t.index += 1;
            self.arm(w);
        } else {
            self.finish(w);
        }
    }

    /// The test is over: the daemon leaves test mode, changed buttons are
    /// saved (`saveInputMap`) and the outcome is remembered.
    fn finish(&mut self, w: &mut Wiz) {
        let Some(t) = self.testing.take() else { return };
        if t.device.kind != InputDeviceKind::Mouse {
            stop_listening(w);
        }
        if !t.map.is_empty() {
            w.request(SetupRequest::SaveInputMap { device_id: t.device.id.clone(), map: t.map.clone() });
        }
        let id = t.device.id.clone();
        w.update(|p| {
            p.input.insert(id.clone(), t.results.clone());
            let saved = p.input_maps.entry(id).or_default();
            for (action, button) in &t.map {
                saved.insert(name_of(action), button.clone());
            }
        });
        w.focus(&format!("test-{}", t.device.id));
    }

    fn press(&mut self, w: &mut Wiz, p: &RawPress) {
        let Some(t) = &mut self.testing else { return };
        if t.device.kind == InputDeviceKind::Mouse || !t.matches(p) || p.released {
            return;
        }
        let action = t.action();
        if t.phase == Phase::Remap {
            let refused = launcher_core::buttons::fixed_meaning(&p.device_id, &p.button)
                .filter(|_| p.action != Some(action.action()))
                .or_else(|| {
                    (p.action == Some(launcher_core::protocol::Action::Home) && action != TestAction::Home)
                        .then(|| "Home buttons always go home.".to_string())
                });
            if let Some(why) = refused {
                t.hint = Some(format!("{why} Press another button."));
                return;
            }
            t.map.insert(action, p.button.clone());
            self.advance(w, "remapped");
        } else if p.action == Some(action.action()) {
            self.advance(w, "ok");
        } else {
            t.hint = Some(format!("That was a different button. {}", prompt(t.device.kind, action)));
        }
    }
}

impl Step for Input {
    fn start(&mut self, w: &mut Wiz) {
        self.find(w);
    }

    fn select(&mut self, w: &mut Wiz, item: &str) {
        match item {
            "input-voice" => w.ctx.open("buttons", "voice"),
            "input-find" => {
                self.devices = None;
                self.find(w);
            }
            // Only a click reaches it while a button test listens (the capture).
            "input-stop" => {
                let Some(t) = &self.testing else { return };
                if t.device.kind != InputDeviceKind::Mouse {
                    stop_listening(w);
                }
                let id = t.device.id.clone();
                self.testing = None;
                w.focus(&format!("test-{id}"));
            }
            "mouse-click" => {
                if let Some(t) = &mut self.testing {
                    t.results = BTreeMap::from([("move".into(), "ok".into()), ("click".into(), "ok".into())]);
                    self.finish(w);
                }
            }
            _ => {
                if let Some(id) = item.strip_prefix("test-")
                    && self.testing.is_none()
                    && let Some(d) = self.devices.iter().flatten().find(|d| d.id == id).cloned()
                {
                    self.start_test(w, d);
                }
            }
        }
    }

    fn reply(&mut self, w: &mut Wiz, request: &SetupRequest, result: Result<Value, String>) {
        if matches!(request, SetupRequest::InputDevices) {
            let first = self.devices.is_none();
            // A failed list says why (code-quality review #5); only a list
            // that worked and found nothing says nothing was found.
            let found = parse(result);
            // The reason goes to the log: from the sofa it means nothing.
            self.error = found.as_ref().err().map(|e| {
                eprintln!("The remotes and controllers could not be listed: {e}");
                "The remotes and controllers could not be listed. Unplug the receiver, plug it back in, then choose Look for devices again.".to_string()
            });
            self.devices = Some(found.unwrap_or_default());
            if first && let Some(d) = self.devices.iter().flatten().next() {
                w.soft_focus(&format!("test-{}", d.id));
            }
        }
    }

    fn event(&mut self, w: &mut Wiz, event: &SetupEvent) {
        match event {
            SetupEvent::DevicesChanged { devices } => {
                self.devices = Some(devices.clone());
                self.error = None;
            }
            SetupEvent::RawPress { press } => self.press(w, press),
            SetupEvent::InstallProgress { .. } => {}
        }
    }

    fn timer(&mut self, w: &mut Wiz, tag: u64) {
        let Some(t) = &mut self.testing else { return };
        if t.device.kind == InputDeviceKind::Mouse {
            if tag == TAG_MOUSE && !t.moved {
                t.results = BTreeMap::from([("move".into(), "skipped".into()), ("click".into(), "skipped".into())]);
                self.finish(w);
            }
            return;
        }
        if tag != t.round {
            return;
        }
        if t.phase == Phase::Listen {
            t.phase = Phase::Remap;
            self.arm(w);
        } else {
            self.advance(w, "skipped");
        }
    }

    fn mouse_moved(&mut self, _w: &mut Wiz) {
        if let Some(t) = &mut self.testing
            && t.device.kind == InputDeviceKind::Mouse
        {
            t.moved = true;
        }
    }

    fn footer(&self) -> bool {
        self.testing.is_none()
    }

    fn watch_mouse(&self) -> bool {
        self.testing.as_ref().is_some_and(|t| t.device.kind == InputDeviceKind::Mouse && !t.moved)
    }

    // Leaving the step mid-test must not leave the daemon in test mode.
    fn leave(&mut self, w: &mut Wiz) {
        stop_listening(w);
    }

    fn can_next(&self, _p: &Progress) -> bool {
        true
    }

    fn show(&self, s: &Show) {
        s.state.set_intro(strings(&["Let’s check that the buttons you use every day work.".into()]));
        if let Some(t) = &self.testing {
            s.state.set_testing(true);
            s.state.set_test_title(format!("Testing the {}", kind_name(t.device.kind)).into());
            if t.device.kind == InputDeviceKind::Mouse {
                if t.moved {
                    s.state.set_test_prompt("The mouse works. Now click this button.".into());
                    s.state.set_mouse_click(true);
                } else {
                    s.state.set_test_prompt("Move the mouse.".into());
                }
                return;
            }
            let action = t.action();
            s.state.set_test_count(format!("Button {} of {}", t.index + 1, SEQUENCE.len()).into());
            if t.phase == Phase::Listen {
                s.state.set_test_prompt(prompt(t.device.kind, action).into());
            } else {
                let name = button_name(action);
                s.state.set_test_prompt(format!("We did not see {name}.").into());
                s.state.set_test_text(
                    format!(
                        "Press the button you want to use for {name} instead. Or wait, and this button is skipped."
                    )
                    .into(),
                );
            }
            s.state.set_test_hint(t.hint.clone().unwrap_or_default().into());
            s.state.set_test_waiting("Waiting for a button…".into());
            return;
        }
        let Some(devices) = &self.devices else {
            s.state.set_lines(model(vec![line("Looking for remotes, controllers and mice…", NORMAL)]));
            return;
        };
        if let Some(e) = &self.error {
            s.state.set_lines(model(vec![line(e.clone(), WARNING)]));
        } else if devices.is_empty() {
            s.state.set_lines(model(vec![line("No remote, controller or mouse was found.", WARNING)]));
        }
        let mut rows: Vec<_> = devices
            .iter()
            .map(|d| {
                let results = s.progress.input.get(&d.id);
                let kind = kind_name(d.kind);
                let text =
                    if results.is_some() { format!("Test the {kind} again") } else { format!("Test the {kind}") };
                let mut r = row(d.name.clone());
                // Not tested yet is quiet (the row's name stands out first);
                // a result is the row's state.
                if results.is_some() {
                    r.state = summary(results).into();
                } else {
                    r.about = summary(results).into();
                }
                r.actions = model(vec![act(format!("test-{}", d.id), text)]);
                r
            })
            .collect();
        let mut voice = row("Voice button");
        voice.about = "For a remote with a microphone button".into();
        voice.actions = model(vec![act("input-voice", "Press your voice button")]);
        rows.push(voice);
        s.state.set_rows(model(rows));
        s.state.set_extra_id("input-find".into());
        s.state.set_extra_text("Look for devices again".into());
        s.state.set_extra_note("Plugged in a controller just now? Choose Look for devices again.".into());
    }
}
