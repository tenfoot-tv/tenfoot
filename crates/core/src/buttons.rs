//! Buttons your way (owner, 7 December 2026): which key, remote button or
//! controller button means which [`Action`], and the remapping file
//! `input.json` in the config folder. Shared by the daemon (which reads the
//! buttons and applies the map) and the UI (the Buttons screen in Settings,
//! which shows the map and asks for changes). Entries in the file override the
//! defaults; `"action": null` switches a button off.
//!
//! ```json
//! {
//!   "schema": 1,
//!   "keyboard": [{ "vk": 166, "action": "back" }, { "vk": 13, "win": true, "alt": true, "action": "home" }],
//!   "hid": [{ "page": 12, "usage": 64, "action": "menu" }],
//!   "gamepad": [{ "button": "y", "action": "menu" }, { "button": "x", "slot": 1, "action": "voice" }],
//!   "voiceMode": "hold",
//!   "adminSequence": ["up", "up", "down", "down", "left", "right", "left", "right"],
//!   "repeatDelayMs": 400,
//!   "repeatIntervalMs": 120,
//!   "chordHoldMs": 500
//! }
//! ```
//!
//! # Always a way out
//!
//! Nobody can remap themselves into a dead end:
//! - **Home always goes home.** A button that does Home today cannot be given
//!   another job ([`InputFile::assign`] refuses), and the UI's capture cannot
//!   even record one (Home ends every capture).
//! - **Fixed keys and buttons:** a keyboard's arrow keys, Enter, Escape and Home
//!   ([`LOCKED_KEYS`]) and a controller's cross-shaped pad, left stick and the
//!   Back+Start chord (Home) always keep their meaning. File entries for the
//!   locked keys are ignored, even when the file was edited by hand.
//! - **A controller always keeps an OK and a Back:** taking the last one away
//!   is refused, and a hand-edited file that does it gets A = OK and B = Back
//!   back when it is read.
//! - **Reset to defaults** is on the Buttons screen ([`InputFile::reset`]).

use std::collections::HashMap;
use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

use crate::protocol::Action;

pub const INPUT_SCHEMA: u32 = 1;

/// Modifier bits for keyboard bindings.
pub const CTRL: u8 = 1;
pub const ALT: u8 = 2;
pub const SHIFT: u8 = 4;
pub const WIN: u8 = 8;

/// HID usage pages the remote reader reports.
pub const PAGE_CONSUMER: u16 = 0x0C;
/// Windows Media Center remotes' vendor page.
pub const PAGE_MCE: u16 = 0xFFBC;

/// HID consumer usages generic voice remotes send.
pub const USAGE_VOICE_COMMAND: u16 = 0x00CF;
pub const USAGE_AC_SEARCH: u16 = 0x0221;

/// XInput slots: `xinput-0` to `xinput-3`.
pub const PAD_SLOTS: u8 = 4;

/// The device id of every keyboard-like remote and keyboard (Windows gives
/// them to the daemon as one stream of keys).
pub const KEYBOARD: &str = "keyboard";
/// "Every controller": gamepad bindings without a slot.
pub const EVERY_CONTROLLER: &str = "xinput";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct InputFile {
    pub schema: u32,
    pub keyboard: Vec<KeyBinding>,
    pub hid: Vec<HidBinding>,
    pub gamepad: Vec<PadBinding>,
    /// How the voice button works: tap to start and tap to stop, or hold.
    pub voice_mode: VoiceMode,
    /// The hidden admin combination (only at home): opens the admin menu.
    pub admin_sequence: Vec<Action>,
    /// Gamepad: first repeat after this long…
    pub repeat_delay_ms: u64,
    /// …then one every this long.
    pub repeat_interval_ms: u64,
    /// Back+Start held this long = Home.
    pub chord_hold_ms: u64,
    /// Esc (or a controller's Back) held for [`HOLD_FOR_HOME_MS`] goes home;
    /// a short press stays with the app (Saturday item 8: not every remote
    /// has a Home button). On unless switched off on the Buttons screen.
    pub hold_for_home: bool,
}

/// How long Esc or a controller's Back is held to go home.
pub const HOLD_FOR_HOME_MS: u64 = 1_000;

impl Default for InputFile {
    fn default() -> InputFile {
        InputFile {
            schema: INPUT_SCHEMA,
            keyboard: Vec::new(),
            hid: Vec::new(),
            gamepad: Vec::new(),
            voice_mode: VoiceMode::default(),
            hold_for_home: true,
            admin_sequence: vec![
                Action::Up,
                Action::Up,
                Action::Down,
                Action::Down,
                Action::Left,
                Action::Right,
                Action::Left,
                Action::Right,
            ],
            repeat_delay_ms: 400,
            repeat_interval_ms: 120,
            chord_hold_ms: 500,
        }
    }
}

/// Remotes differ in whether their voice button sends a release.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum VoiceMode {
    /// Press once to start, once to stop: `voice` on every press.
    #[default]
    Tap,
    /// Hold while talking: `voice` on the press, `voiceEnd` on the release.
    Hold,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KeyBinding {
    /// Windows virtual-key code.
    pub vk: u16,
    #[serde(default)]
    pub ctrl: bool,
    #[serde(default)]
    pub alt: bool,
    #[serde(default)]
    pub shift: bool,
    #[serde(default)]
    pub win: bool,
    pub action: Option<Action>,
}

impl KeyBinding {
    pub fn new(vk: u16, mods: u8, action: Option<Action>) -> KeyBinding {
        KeyBinding {
            vk,
            ctrl: mods & CTRL != 0,
            alt: mods & ALT != 0,
            shift: mods & SHIFT != 0,
            win: mods & WIN != 0,
            action,
        }
    }

    pub fn mods(&self) -> u8 {
        (if self.ctrl { CTRL } else { 0 })
            | (if self.alt { ALT } else { 0 })
            | (if self.shift { SHIFT } else { 0 })
            | (if self.win { WIN } else { 0 })
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HidBinding {
    pub page: u16,
    pub usage: u16,
    pub action: Option<Action>,
}

/// Gamepad buttons that can be remapped. The D-pad and the left stick always
/// move, and the Back+Start chord is always Home, so nobody can lock
/// themselves out.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PadButton {
    A,
    B,
    X,
    Y,
    /// Left and right bumpers.
    Lb,
    Rb,
    /// Stick presses.
    Ls,
    Rs,
    Guide,
    /// Back or Start pressed and released alone (not as the chord).
    Back,
    Start,
}

impl PadButton {
    pub const ALL: [PadButton; 11] = [
        PadButton::A,
        PadButton::B,
        PadButton::X,
        PadButton::Y,
        PadButton::Lb,
        PadButton::Rb,
        PadButton::Ls,
        PadButton::Rs,
        PadButton::Guide,
        PadButton::Back,
        PadButton::Start,
    ];

    /// The `button` text of a setup `rawPress`, and the text form of [`Button::Pad`].
    pub fn name(self) -> &'static str {
        match self {
            PadButton::A => "a",
            PadButton::B => "b",
            PadButton::X => "x",
            PadButton::Y => "y",
            PadButton::Lb => "lb",
            PadButton::Rb => "rb",
            PadButton::Ls => "ls",
            PadButton::Rs => "rs",
            PadButton::Guide => "guide",
            PadButton::Back => "back",
            PadButton::Start => "start",
        }
    }

    pub fn from_name(name: &str) -> Option<PadButton> {
        PadButton::ALL.into_iter().find(|b| b.name() == name)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PadBinding {
    pub button: PadButton,
    /// Only this controller (`xinput-<slot>`); absent: every controller.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slot: Option<u8>,
    pub action: Option<Action>,
}

/// Virtual-key codes used here and by the daemon.
pub mod vk {
    pub const BACKSPACE: u16 = 0x08;
    pub const TAB: u16 = 0x09;
    pub const ENTER: u16 = 0x0D;
    pub const SHIFT: u16 = 0x10;
    pub const CONTROL: u16 = 0x11;
    pub const ALT: u16 = 0x12;
    pub const ESCAPE: u16 = 0x1B;
    pub const SPACE: u16 = 0x20;
    pub const PAGE_UP: u16 = 0x21;
    pub const PAGE_DOWN: u16 = 0x22;
    pub const HOME: u16 = 0x24;
    pub const LEFT: u16 = 0x25;
    pub const UP: u16 = 0x26;
    pub const RIGHT: u16 = 0x27;
    pub const DOWN: u16 = 0x28;
    pub const DIGIT_0: u16 = 0x30;
    pub const D: u16 = 0x44;
    pub const W: u16 = 0x57;
    pub const LWIN: u16 = 0x5B;
    pub const RWIN: u16 = 0x5C;
    pub const APPS: u16 = 0x5D;
    pub const NUMPAD_0: u16 = 0x60;
    pub const F1: u16 = 0x70;
    pub const F4: u16 = 0x73;
    pub const F11: u16 = 0x7A;
    pub const F24: u16 = 0x87;
    pub const LSHIFT: u16 = 0xA0;
    pub const RSHIFT: u16 = 0xA1;
    pub const LCONTROL: u16 = 0xA2;
    pub const RCONTROL: u16 = 0xA3;
    pub const LALT: u16 = 0xA4;
    pub const RALT: u16 = 0xA5;
    pub const BROWSER_BACK: u16 = 0xA6;
    pub const BROWSER_SEARCH: u16 = 0xAA;
    pub const BROWSER_HOME: u16 = 0xAC;
    pub const VOLUME_MUTE: u16 = 0xAD;
    pub const VOLUME_DOWN: u16 = 0xAE;
    pub const VOLUME_UP: u16 = 0xAF;
    pub const NEXT_TRACK: u16 = 0xB0;
    pub const PREV_TRACK: u16 = 0xB1;
    pub const MEDIA_STOP: u16 = 0xB2;
    pub const PLAY_PAUSE: u16 = 0xB3;
    pub const PLAY: u16 = 0xFA;
}

/// Keyboard keys (without modifiers) that always keep their meaning: there is
/// always a way to move, choose, go back and go home on a keyboard.
pub const LOCKED_KEYS: [(u16, Action); 7] = [
    (vk::UP, Action::Up),
    (vk::DOWN, Action::Down),
    (vk::LEFT, Action::Left),
    (vk::RIGHT, Action::Right),
    (vk::ENTER, Action::Ok),
    (vk::ESCAPE, Action::Back),
    (vk::HOME, Action::Home),
];

/// The actions the Buttons screen offers, in its order.
pub const ASSIGNABLE: [Action; 19] = [
    Action::Up,
    Action::Down,
    Action::Left,
    Action::Right,
    Action::Ok,
    Action::Back,
    Action::Home,
    Action::Desktop,
    Action::Menu,
    Action::Voice,
    Action::PlayPause,
    Action::Stop,
    Action::FastForward,
    Action::Rewind,
    Action::RowPrev,
    Action::RowNext,
    Action::VolumeUp,
    Action::VolumeDown,
    Action::Mute,
];

const DIGITS: [Action; 10] = [
    Action::Digit0,
    Action::Digit1,
    Action::Digit2,
    Action::Digit3,
    Action::Digit4,
    Action::Digit5,
    Action::Digit6,
    Action::Digit7,
    Action::Digit8,
    Action::Digit9,
];

fn default_keys() -> HashMap<(u16, u8), Action> {
    use Action as A;
    let mut keys: HashMap<(u16, u8), Action> = [
        (vk::UP, A::Up),
        (vk::DOWN, A::Down),
        (vk::LEFT, A::Left),
        (vk::RIGHT, A::Right),
        (vk::ENTER, A::Ok),
        (vk::SPACE, A::Ok),
        (vk::ESCAPE, A::Back),
        (vk::BACKSPACE, A::Back),
        (vk::BROWSER_BACK, A::Back),
        (vk::HOME, A::Home),
        (vk::BROWSER_HOME, A::Home),
        (vk::APPS, A::Menu),
        (vk::PAGE_UP, A::RowPrev),
        (vk::PAGE_DOWN, A::RowNext),
        (vk::PLAY_PAUSE, A::PlayPause),
        (vk::PLAY, A::PlayPause),
        (vk::MEDIA_STOP, A::Stop),
        (vk::NEXT_TRACK, A::FastForward),
        (vk::PREV_TRACK, A::Rewind),
        (vk::VOLUME_UP, A::VolumeUp),
        (vk::VOLUME_DOWN, A::VolumeDown),
        (vk::VOLUME_MUTE, A::Mute),
        // Generic voice remotes: AC Search arrives as the browser-search key.
        (vk::BROWSER_SEARCH, A::Voice),
    ]
    .into_iter()
    .map(|(k, a)| ((k, 0), a))
    .collect();
    for (i, digit) in DIGITS.into_iter().enumerate() {
        let i = i as u16;
        keys.insert((vk::DIGIT_0 + i, 0), digit);
        keys.insert((vk::NUMPAD_0 + i, 0), digit);
    }
    // Media Center remotes that act as keyboards send Win+Alt+Enter for the green button.
    keys.insert((vk::ENTER, WIN | ALT), A::Home);
    // Go to the desktop and back (Win+D is Home's while Tenfoot is in front).
    keys.insert((vk::D, CTRL | ALT), A::Desktop);
    keys
}

/// Only remote buttons Windows does not already turn into keys: the others
/// (volume, media, AC Home, AC Back, AC Search) arrive as keyboard events too,
/// so mapping them here as well would act twice.
fn default_hid() -> HashMap<(u16, u16), Action> {
    use Action as A;
    [
        ((PAGE_CONSUMER, 0x0040), A::Menu),
        ((PAGE_CONSUMER, 0x0041), A::Ok),
        ((PAGE_CONSUMER, 0x0042), A::Up),
        ((PAGE_CONSUMER, 0x0043), A::Down),
        ((PAGE_CONSUMER, 0x0044), A::Left),
        ((PAGE_CONSUMER, 0x0045), A::Right),
        ((PAGE_CONSUMER, 0x0046), A::Back),
        ((PAGE_CONSUMER, USAGE_VOICE_COMMAND), A::Voice),
        ((PAGE_MCE, 0x0D), A::Home),
    ]
    .into_iter()
    .collect()
}

fn default_pad() -> HashMap<PadButton, Action> {
    use Action as A;
    [
        (PadButton::A, A::Ok),
        (PadButton::B, A::Back),
        (PadButton::Lb, A::RowPrev),
        (PadButton::Rb, A::RowNext),
        (PadButton::Guide, A::Home),
        (PadButton::Back, A::Back),
        (PadButton::Start, A::Menu),
    ]
    .into_iter()
    .collect()
}

fn locked_key(vk: u16, mods: u8) -> Option<Action> {
    if mods != 0 {
        return None;
    }
    LOCKED_KEYS.iter().find(|(k, _)| *k == vk).map(|(_, a)| *a)
}

/// Keys the launcher's own window reads itself while it is in front
/// (`launcher/slint/src/core/input.rs`): the daemon must not send them again.
/// The Menu key (Apps) is not one: the window has no action for it, so the
/// daemon sends Menu (audit 19 December, #7). Nor are a remote's Back key
/// (Browser Back), Browser Home, Play/Pause and Stop: Slint's winit backend
/// has no names for them, so the window never gets them.
fn ui_reads_key(vk: u16, mods: u8) -> bool {
    mods == 0
        && (matches!(
            vk,
            vk::UP
                | vk::DOWN
                | vk::LEFT
                | vk::RIGHT
                | vk::ENTER
                | vk::SPACE
                | vk::ESCAPE
                | vk::BACKSPACE
                | vk::HOME
                | vk::PAGE_UP
                | vk::PAGE_DOWN
        ) || (vk::DIGIT_0..vk::DIGIT_0 + 10).contains(&vk)
            || (vk::NUMPAD_0..vk::NUMPAD_0 + 10).contains(&vk))
}

// ----- One button, as text -----------------------------------------------------------

/// One button on any device, with the text form the input test's `rawPress`
/// uses (`button`): `key:<vk>` (or `key:<vk>:<modifier bits>`),
/// `hid:<page>:<usage>`, or a controller button's name (`a`, `lb`, `start`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Button {
    Key { vk: u16, mods: u8 },
    Hid { page: u16, usage: u16 },
    Pad(PadButton),
}

/// Why a button's text could not be read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ButtonError {
    /// The cross-shaped pad (`dpadUp` …): it always moves.
    Fixed,
    Unknown(String),
}

impl fmt::Display for ButtonError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ButtonError::Fixed => f.write_str("The cross-shaped pad always moves; it cannot be changed."),
            ButtonError::Unknown(text) => write!(f, "\"{text}\" is not a button Tenfoot knows."),
        }
    }
}

impl fmt::Display for Button {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Button::Key { vk, mods: 0 } => write!(f, "key:{vk}"),
            Button::Key { vk, mods } => write!(f, "key:{vk}:{mods}"),
            Button::Hid { page, usage } => write!(f, "hid:{page}:{usage}"),
            Button::Pad(b) => f.write_str(b.name()),
        }
    }
}

/// A decimal number without signs, spaces or leading zeros ("0" itself is fine).
fn number<T: FromStr>(text: &str) -> Option<T> {
    let canonical =
        !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit()) && (text.len() == 1 || !text.starts_with('0'));
    if canonical { text.parse().ok() } else { None }
}

impl FromStr for Button {
    type Err = ButtonError;

    fn from_str(text: &str) -> Result<Button, ButtonError> {
        let unknown = || ButtonError::Unknown(text.chars().take(40).collect());
        if text.starts_with("dpad") {
            return Err(ButtonError::Fixed);
        }
        if let Some(rest) = text.strip_prefix("key:") {
            let mut parts = rest.split(':');
            let vk = parts.next().and_then(number::<u16>).ok_or_else(unknown)?;
            let mods = match parts.next() {
                None => 0,
                Some(m) => number::<u8>(m).filter(|m| (1..16).contains(m)).ok_or_else(unknown)?,
            };
            if parts.next().is_some() {
                return Err(unknown());
            }
            return Ok(Button::Key { vk, mods });
        }
        if let Some(rest) = text.strip_prefix("hid:") {
            let (page, usage) = rest.split_once(':').ok_or_else(unknown)?;
            let page = number::<u16>(page).ok_or_else(unknown)?;
            let usage = number::<u16>(usage).ok_or_else(unknown)?;
            return Ok(Button::Hid { page, usage });
        }
        PadButton::from_name(text).map(Button::Pad).ok_or_else(unknown)
    }
}

/// A device id's controller slot: `xinput-2` -> 2. `None` for the keyboard
/// and for "every controller".
pub fn slot_of(device: &str) -> Option<u8> {
    device.strip_prefix("xinput-").and_then(number::<u8>).filter(|s| *s < PAD_SLOTS)
}

/// A controller (one, or every one).
pub fn is_controller(device: &str) -> bool {
    device == EVERY_CONTROLLER || slot_of(device).is_some()
}

// ----- Names for the TV --------------------------------------------------------------

/// An action in words ("Play or pause").
pub fn action_name(action: Action) -> String {
    use Action as A;
    let name = match action {
        A::Up => "Up",
        A::Down => "Down",
        A::Left => "Left",
        A::Right => "Right",
        A::Ok => "OK",
        A::Back => "Back",
        A::Home => "Home",
        A::Desktop => "Go to the desktop",
        A::Menu => "Menu",
        A::Voice => "Voice",
        A::VoiceEnd => "Voice (let go)",
        A::RowPrev => "Previous row",
        A::RowNext => "Next row",
        A::PlayPause => "Play or pause",
        A::Stop => "Stop",
        A::FastForward => "Fast forward",
        A::Rewind => "Rewind",
        A::VolumeUp => "Volume up",
        A::VolumeDown => "Volume down",
        A::Mute => "Mute",
        other => {
            let digit = DIGITS.iter().position(|d| *d == other).unwrap_or(0);
            return format!("Number {digit}");
        }
    };
    name.into()
}

fn key_name(vk: u16) -> String {
    let fixed = match vk {
        vk::BACKSPACE => "Backspace",
        vk::TAB => "Tab",
        vk::ENTER => "Enter",
        vk::ESCAPE => "Escape",
        vk::SPACE => "Space",
        vk::PAGE_UP => "Page Up",
        vk::PAGE_DOWN => "Page Down",
        0x23 => "End",
        vk::HOME => "Home",
        vk::LEFT => "Left arrow",
        vk::UP => "Up arrow",
        vk::RIGHT => "Right arrow",
        vk::DOWN => "Down arrow",
        0x2D => "Insert",
        0x2E => "Delete",
        vk::APPS => "Menu",
        vk::BROWSER_BACK => "Browser back",
        0xA7 => "Browser forward",
        0xA8 => "Browser refresh",
        0xA9 => "Browser stop",
        vk::BROWSER_SEARCH => "Search",
        0xAB => "Favourites",
        vk::BROWSER_HOME => "Browser home",
        vk::VOLUME_MUTE => "Mute",
        vk::VOLUME_DOWN => "Volume down",
        vk::VOLUME_UP => "Volume up",
        vk::NEXT_TRACK => "Next track",
        vk::PREV_TRACK => "Previous track",
        vk::MEDIA_STOP => "Stop",
        vk::PLAY_PAUSE => "Play/Pause",
        0xB4 => "Mail",
        0xB5 => "Media",
        vk::PLAY => "Play",
        _ => "",
    };
    if !fixed.is_empty() {
        return fixed.into();
    }
    match vk {
        0x30..=0x39 | 0x41..=0x5A => char::from(vk as u8).to_string(),
        0x60..=0x69 => format!("Number pad {}", vk - vk::NUMPAD_0),
        vk::F1..=vk::F24 => format!("F{}", vk - vk::F1 + 1),
        _ => format!("Key {vk}"),
    }
}

fn hid_name(page: u16, usage: u16) -> String {
    let known = match (page, usage) {
        (PAGE_CONSUMER, 0x0040) => "Menu",
        (PAGE_CONSUMER, 0x0041) => "OK",
        (PAGE_CONSUMER, 0x0042) => "Up",
        (PAGE_CONSUMER, 0x0043) => "Down",
        (PAGE_CONSUMER, 0x0044) => "Left",
        (PAGE_CONSUMER, 0x0045) => "Right",
        (PAGE_CONSUMER, 0x0046) => "Back",
        (PAGE_CONSUMER, USAGE_VOICE_COMMAND) => "Voice",
        (PAGE_CONSUMER, USAGE_AC_SEARCH) => "Search",
        (PAGE_MCE, 0x0D) => "Green start",
        _ => "",
    };
    if known.is_empty() { format!("Remote button {page}:{usage}") } else { format!("Remote {known} button") }
}

/// A button in words for the TV ("Search key", "Controller A",
/// "Remote button 12:205").
pub fn button_name(button: &Button) -> String {
    match *button {
        Button::Key { vk, mods } => {
            let mut name = String::new();
            for (bit, word) in [(CTRL, "Ctrl+"), (ALT, "Alt+"), (SHIFT, "Shift+"), (WIN, "Windows+")] {
                if mods & bit != 0 {
                    name.push_str(word);
                }
            }
            name.push_str(&key_name(vk));
            name.push_str(" key");
            name
        }
        Button::Hid { page, usage } => hid_name(page, usage),
        Button::Pad(b) => {
            let n = match b {
                PadButton::A => "A",
                PadButton::B => "B",
                PadButton::X => "X",
                PadButton::Y => "Y",
                PadButton::Lb => "left bumper",
                PadButton::Rb => "right bumper",
                PadButton::Ls => "left stick press",
                PadButton::Rs => "right stick press",
                PadButton::Guide => "middle button",
                PadButton::Back => "Back (View)",
                PadButton::Start => "Start (Menu)",
            };
            format!("Controller {n}")
        }
    }
}

// ----- The compiled table ------------------------------------------------------------

/// The table the daemon's router uses and the Buttons screen shows.
#[derive(Clone, Debug, PartialEq)]
pub struct InputMap {
    keys: HashMap<(u16, u8), Action>,
    /// What the UI does with a key by itself (its own table, never remapped).
    ui_keys: HashMap<(u16, u8), Action>,
    hid: HashMap<(u16, u16), Action>,
    /// Every controller.
    pad: HashMap<PadButton, Action>,
    /// One controller: `None` switches the button off on that controller.
    pad_slots: HashMap<(u8, PadButton), Option<Action>>,
    pub voice_mode: VoiceMode,
    pub hold_for_home: bool,
    pub admin_sequence: Vec<Action>,
    pub repeat_delay_ms: u64,
    pub repeat_interval_ms: u64,
    pub chord_hold_ms: u64,
}

impl Default for InputMap {
    fn default() -> InputMap {
        InputMap::from_file(&InputFile::default())
    }
}

fn set<K: std::hash::Hash + Eq>(map: &mut HashMap<K, Action>, key: K, action: Option<Action>) {
    match action {
        Some(a) => map.insert(key, a),
        None => map.remove(&key),
    };
}

impl InputMap {
    /// Defaults with the file's entries on top, without the way-out repairs.
    fn raw(file: &InputFile) -> InputMap {
        let mut keys = default_keys();
        let ui_keys = keys.iter().filter(|((k, m), _)| ui_reads_key(*k, *m)).map(|(&k, &a)| (k, a)).collect();
        for b in &file.keyboard {
            if locked_key(b.vk, b.mods()).is_none() {
                set(&mut keys, (b.vk, b.mods()), b.action);
            }
        }
        let mut hid = default_hid();
        for b in &file.hid {
            set(&mut hid, (b.page, b.usage), b.action);
        }
        let mut pad = default_pad();
        let mut pad_slots = HashMap::new();
        for b in &file.gamepad {
            match b.slot {
                None => set(&mut pad, b.button, b.action),
                Some(s) if s < PAD_SLOTS => {
                    pad_slots.insert((s, b.button), b.action);
                }
                Some(_) => {}
            }
        }
        InputMap {
            keys,
            ui_keys,
            hid,
            pad,
            pad_slots,
            voice_mode: file.voice_mode,
            hold_for_home: file.hold_for_home,
            admin_sequence: file.admin_sequence.clone(),
            repeat_delay_ms: file.repeat_delay_ms,
            repeat_interval_ms: file.repeat_interval_ms,
            chord_hold_ms: file.chord_hold_ms,
        }
    }

    /// Defaults with the file's entries on top. Call [`InputFile::problems`]
    /// first. A controller left without OK or Back gets A = OK and B = Back
    /// back (a hand-edited file cannot lock anyone out).
    pub fn from_file(file: &InputFile) -> InputMap {
        let mut map = InputMap::raw(file);
        for slot in 0..PAD_SLOTS {
            for (action, button) in [(Action::Ok, PadButton::A), (Action::Back, PadButton::B)] {
                if map.pad_missing(slot, action) {
                    map.pad_slots.insert((slot, button), Some(action));
                }
            }
        }
        map
    }

    fn pad_missing(&self, slot: u8, action: Action) -> bool {
        !PadButton::ALL.iter().any(|b| self.pad_at(slot, *b) == Some(action))
    }

    pub fn key(&self, vk: u16, mods: u8) -> Option<Action> {
        self.keys.get(&(vk, mods)).copied()
    }

    /// True when the UI, in front, already turns this key into `action` itself.
    pub fn ui_does(&self, vk: u16, mods: u8, action: Action) -> bool {
        self.ui_keys.get(&(vk, mods)) == Some(&action)
    }

    pub fn hid(&self, page: u16, usage: u16) -> Option<Action> {
        self.hid.get(&(page, usage)).copied()
    }

    /// A button on every controller (its own entries aside).
    pub fn pad(&self, button: PadButton) -> Option<Action> {
        self.pad.get(&button).copied()
    }

    /// A button on the controller in `slot`.
    pub fn pad_at(&self, slot: u8, button: PadButton) -> Option<Action> {
        match self.pad_slots.get(&(slot, button)) {
            Some(own) => *own,
            None => self.pad(button),
        }
    }

    /// What a button does on a device (`keyboard`, `xinput-<n>`, `xinput`).
    pub fn action_of(&self, device: &str, button: &Button) -> Option<Action> {
        match (*button, slot_of(device)) {
            (Button::Key { vk, mods }, _) if device == KEYBOARD => self.key(vk, mods),
            (Button::Hid { page, usage }, _) if device == KEYBOARD => self.hid(page, usage),
            (Button::Pad(b), Some(slot)) => self.pad_at(slot, b),
            (Button::Pad(b), None) if device == EVERY_CONTROLLER => self.pad(b),
            _ => None,
        }
    }

    /// Every button of a device and what it does, sorted by button text.
    pub fn buttons(&self, device: &str) -> Vec<(Button, Action)> {
        let mut out: Vec<(Button, Action)> = if device == KEYBOARD {
            let keys = self.keys.iter().map(|(&(vk, mods), &a)| (Button::Key { vk, mods }, a));
            keys.chain(self.hid.iter().map(|(&(page, usage), &a)| (Button::Hid { page, usage }, a))).collect()
        } else if is_controller(device) {
            PadButton::ALL
                .iter()
                .filter_map(|b| Some((Button::Pad(*b), self.action_of(device, &Button::Pad(*b))?)))
                .collect()
        } else {
            Vec::new()
        };
        out.sort_by_key(|(b, _)| sort_key(b));
        out
    }

    /// The buttons that do `action` on a device, in a stable order.
    pub fn buttons_for(&self, device: &str, action: Action) -> Vec<Button> {
        self.buttons(device).into_iter().filter(|(_, a)| *a == action).map(|(b, _)| b).collect()
    }
}

/// Keys before remote buttons before controller buttons; within each, by code.
fn sort_key(b: &Button) -> (u8, u32, u32) {
    match *b {
        Button::Key { vk, mods } => (0, u32::from(mods), u32::from(vk)),
        Button::Hid { page, usage } => (1, u32::from(page), u32::from(usage)),
        Button::Pad(p) => (2, p as u32, 0),
    }
}

// ----- Changing the file -------------------------------------------------------------

/// What a button always means and cannot change, in a sentence (the locked
/// keyboard keys, the cross-shaped pad), or `None`.
pub fn fixed_meaning(device: &str, button: &str) -> Option<String> {
    match button.parse::<Button>() {
        Err(ButtonError::Fixed) => Some(ButtonError::Fixed.to_string()),
        Ok(b @ Button::Key { vk, mods }) if device == KEYBOARD => locked_key(vk, mods).map(|a| {
            format!(
                "The {} always means {}, so there is always a way to move, choose and go back.",
                button_name(&b),
                action_name(a)
            )
        }),
        _ => None,
    }
}

impl InputFile {
    /// Plain-words problems; an empty list means the file is usable.
    pub fn problems(&self) -> Vec<String> {
        let mut p = Vec::new();
        if self.schema > INPUT_SCHEMA {
            p.push(format!("input.json is from a newer version (schema {})", self.schema));
        }
        if !(4..=16).contains(&self.admin_sequence.len()) {
            p.push("the admin combination needs 4 to 16 presses".into());
        }
        if self.admin_sequence.contains(&Action::Home) {
            p.push("the admin combination cannot use Home (Home always goes home)".into());
        }
        if !(150..=2_000).contains(&self.repeat_delay_ms) {
            p.push("repeatDelayMs must be 150 to 2000".into());
        }
        if !(50..=1_000).contains(&self.repeat_interval_ms) {
            p.push("repeatIntervalMs must be 50 to 1000".into());
        }
        if !(200..=3_000).contains(&self.chord_hold_ms) {
            p.push("chordHoldMs must be 200 to 3000".into());
        }
        p
    }

    pub fn map(&self) -> InputMap {
        InputMap::from_file(self)
    }

    /// Gives `button` on `device` a new job (`None`: switch it off), or says
    /// in a sentence why not (see "Always a way out" above). The file is
    /// unchanged when it refuses.
    pub fn assign(&mut self, device: &str, button: &str, action: Option<Action>) -> Result<(), String> {
        let parsed: Button = button.parse().map_err(|e: ButtonError| e.to_string())?;
        if let Some(why) = fixed_meaning(device, button) {
            return Err(why);
        }
        let now = self.map().action_of(device, &parsed);
        if now == action {
            return Ok(());
        }
        if now == Some(Action::Home) {
            return Err(format!("The {} is a Home button. Home buttons always go home.", button_name(&parsed)));
        }
        if action == Some(Action::VoiceEnd) {
            return Err("Voice (let go) comes by itself from the voice button.".into());
        }
        let mut next = self.clone();
        match (parsed, device) {
            (Button::Key { vk, mods }, KEYBOARD) => {
                next.keyboard.retain(|b| !(b.vk == vk && b.mods() == mods));
                if default_keys().get(&(vk, mods)).copied() != action {
                    next.keyboard.push(KeyBinding::new(vk, mods, action));
                }
            }
            (Button::Hid { page, usage }, KEYBOARD) => {
                next.hid.retain(|b| !(b.page == page && b.usage == usage));
                if default_hid().get(&(page, usage)).copied() != action {
                    next.hid.push(HidBinding { page, usage, action });
                }
            }
            (Button::Pad(pad), d) if is_controller(d) => {
                let slot = slot_of(d);
                next.gamepad.retain(|b| !(b.button == pad && b.slot == slot));
                let every = InputMap::raw(&next).pad(pad);
                let default = if slot.is_some() { every } else { default_pad().get(&pad).copied() };
                if default != action {
                    next.gamepad.push(PadBinding { button: pad, slot, action });
                }
            }
            _ => return Err(format!("The {} is not a button of this device.", button_name(&parsed))),
        }
        if is_controller(device) {
            let raw = InputMap::raw(&next);
            let slots: Vec<u8> = match slot_of(device) {
                Some(s) => vec![s],
                None => (0..PAD_SLOTS).collect(),
            };
            for need in [Action::Ok, Action::Back] {
                if slots.iter().any(|s| raw.pad_missing(*s, need)) {
                    return Err(format!(
                        "That is the controller's last {} button. Give another button {} first.",
                        action_name(need),
                        action_name(need)
                    ));
                }
            }
        }
        *self = next;
        Ok(())
    }

    /// Back to how the buttons came: one device (`keyboard` also resets the
    /// remote buttons; `xinput` the entries for every controller), or
    /// everything, the voice mode included. The admin combination and the
    /// repeat timings stay.
    pub fn reset(&mut self, device: Option<&str>) {
        match device {
            None => {
                self.keyboard.clear();
                self.hid.clear();
                self.gamepad.clear();
                self.voice_mode = VoiceMode::default();
            }
            Some(KEYBOARD) => {
                self.keyboard.clear();
                self.hid.clear();
            }
            Some(d) => {
                let slot = slot_of(d);
                if is_controller(d) {
                    self.gamepad.retain(|b| b.slot != slot);
                }
            }
        }
    }

    /// The keyboard keys this file changes on their own, without a modifier
    /// (sorted, once each), for the UI's `inputMap`: the UI leaves them to the
    /// daemon. A combination (Ctrl+Enter) is never the UI's anyway, and
    /// listing its key would take the plain key (Enter) from the UI.
    pub fn remapped_keys(&self) -> Vec<u16> {
        let mut keys: Vec<u16> =
            self.keyboard.iter().filter(|b| b.mods() == 0 && locked_key(b.vk, 0).is_none()).map(|b| b.vk).collect();
        keys.sort_unstable();
        keys.dedup();
        keys
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn defaults_cover_the_remote_and_voice_remotes() {
        let m = InputMap::default();
        assert_eq!(m.key(vk::UP, 0), Some(Action::Up));
        assert_eq!(m.key(vk::BROWSER_SEARCH, 0), Some(Action::Voice));
        assert_eq!(m.hid(PAGE_CONSUMER, USAGE_VOICE_COMMAND), Some(Action::Voice));
        assert_eq!(m.hid(PAGE_CONSUMER, USAGE_AC_SEARCH), None, "AC Search arrives as a key: once only");
        assert_eq!(m.pad_at(2, PadButton::A), Some(Action::Ok));
        assert_eq!(m.voice_mode, VoiceMode::Tap);
    }

    /// Saturday list item 2: a combination of its own for the desktop, which
    /// the Buttons screen can change, and names for combinations.
    #[test]
    fn holding_for_home_is_on_in_an_older_file() {
        let f: InputFile = serde_json::from_str(r#"{"schema":1,"voiceMode":"hold"}"#).unwrap();
        assert!(f.hold_for_home);
        assert!(InputMap::from_file(&f).hold_for_home);
        let off = InputFile { hold_for_home: false, ..InputFile::default() };
        assert!(serde_json::to_string(&off).unwrap().contains(r#""holdForHome":false"#));
    }

    #[test]
    fn the_desktop_has_its_own_combination() {
        let m = InputMap::default();
        assert_eq!(m.key(vk::D, CTRL | ALT), Some(Action::Desktop));
        assert_eq!(m.key(vk::D, 0), None, "a plain D types a D");
        assert!(!m.ui_does(vk::D, CTRL | ALT, Action::Desktop), "the daemon acts on it, not the window");
        assert!(ASSIGNABLE.contains(&Action::Desktop));
        assert_eq!(action_name(Action::Desktop), "Go to the desktop");
        assert_eq!(button_name(&Button::Key { vk: vk::D, mods: CTRL | ALT }), "Ctrl+Alt+D key");
        // It can move to another combination, and a combination can be Home.
        let mut f = InputFile::default();
        f.assign(KEYBOARD, "key:68:3", None).unwrap();
        f.assign(KEYBOARD, "key:119:3", Some(Action::Desktop)).unwrap();
        f.assign(KEYBOARD, "key:120:3", Some(Action::Home)).unwrap();
        let m = f.map();
        assert_eq!((m.key(vk::D, CTRL | ALT), m.key(119, CTRL | ALT)), (None, Some(Action::Desktop)));
        assert_eq!(m.key(120, CTRL | ALT), Some(Action::Home));
    }

    #[test]
    fn button_text_matches_the_input_test() {
        assert_eq!("key:13".parse(), Ok(Button::Key { vk: 13, mods: 0 }));
        assert_eq!("key:13:10".parse(), Ok(Button::Key { vk: 13, mods: WIN | ALT }));
        assert_eq!("hid:12:548".parse(), Ok(Button::Hid { page: 12, usage: 548 }));
        assert_eq!("lb".parse(), Ok(Button::Pad(PadButton::Lb)));
        assert_eq!("dpadUp".parse::<Button>(), Err(ButtonError::Fixed));
        for bad in ["", "key:", "key:x", "key:013", "key:13:0", "key:13:16", "hid:12", "z", "key:70000", "key:+1"] {
            assert!(bad.parse::<Button>().is_err(), "{bad}");
        }
        assert_eq!(button_name(&"key:170".parse().unwrap()), "Search key");
        assert_eq!(button_name(&"key:116".parse().unwrap()), "F5 key");
        assert_eq!(button_name(&"hid:12:205".parse().unwrap()), "Remote button 12:205");
        assert_eq!(button_name(&"a".parse().unwrap()), "Controller A");
    }

    #[test]
    fn devices() {
        assert_eq!(slot_of("xinput-3"), Some(3));
        assert_eq!(slot_of("xinput-4"), None);
        assert_eq!(slot_of("xinput-01"), None);
        assert!(is_controller("xinput") && is_controller("xinput-0") && !is_controller("keyboard"));
    }

    #[test]
    fn assigning_changes_one_button_and_drops_defaults() {
        let mut f = InputFile::default();
        f.assign(KEYBOARD, "key:116", Some(Action::Voice)).unwrap();
        assert_eq!(f.map().key(116, 0), Some(Action::Voice));
        assert_eq!(f.remapped_keys(), vec![116]);
        // Audit 19 December, #6: Ctrl+Enter as Menu leaves plain Enter (OK) to the window.
        let mut g = InputFile::default();
        g.assign(KEYBOARD, &Button::Key { vk: vk::ENTER, mods: CTRL }.to_string(), Some(Action::Menu)).unwrap();
        assert_eq!(g.map().key(vk::ENTER, CTRL), Some(Action::Menu));
        assert!(g.remapped_keys().is_empty(), "plain Enter is still the window's");
        f.assign(KEYBOARD, "key:116", None).unwrap();
        assert!(f.keyboard.is_empty(), "back to the default: no entry");
        f.assign("xinput-1", "x", Some(Action::Voice)).unwrap();
        assert_eq!(f.map().pad_at(1, PadButton::X), Some(Action::Voice));
        assert_eq!(f.map().pad_at(0, PadButton::X), None, "only that controller");
        f.assign(EVERY_CONTROLLER, "y", Some(Action::Menu)).unwrap();
        assert_eq!(f.map().pad_at(3, PadButton::Y), Some(Action::Menu));
        f.reset(Some("xinput-1"));
        assert_eq!(f.map().pad_at(1, PadButton::X), None);
        assert_eq!(f.map().pad_at(1, PadButton::Y), Some(Action::Menu));
        f.reset(None);
        assert_eq!(f, InputFile::default());
    }

    #[test]
    fn there_is_always_a_way_out() {
        let mut f = InputFile::default();
        assert!(f.assign(KEYBOARD, "key:27", Some(Action::Menu)).unwrap_err().contains("always means Back"));
        assert!(f.assign(KEYBOARD, "key:13", None).is_err());
        assert!(f.assign(KEYBOARD, "key:172", Some(Action::Menu)).unwrap_err().contains("Home button"));
        assert!(f.assign("xinput-0", "guide", Some(Action::Menu)).is_err());
        assert!(f.assign("xinput-0", "dpadUp", Some(Action::Menu)).is_err());
        assert!(f.assign("xinput-0", "a", Some(Action::Menu)).unwrap_err().contains("last OK"));
        // With another OK first, A may change.
        f.assign("xinput-0", "x", Some(Action::Ok)).unwrap();
        f.assign("xinput-0", "a", Some(Action::Menu)).unwrap();
        // B and Back (View) are both Back: one may go, not both.
        f.assign(EVERY_CONTROLLER, "b", Some(Action::Menu)).unwrap();
        assert!(f.assign(EVERY_CONTROLLER, "back", None).unwrap_err().contains("last Back"));
        assert!(f.assign(KEYBOARD, "a", Some(Action::Ok)).is_err(), "a controller button on the keyboard");
        assert!(f.assign(KEYBOARD, "key:1", Some(Action::VoiceEnd)).is_err());
        // A hand-edited file that drops them gets A and B back when read.
        let hand = InputFile {
            gamepad: vec![
                PadBinding { button: PadButton::A, slot: None, action: None },
                PadBinding { button: PadButton::B, slot: None, action: None },
                PadBinding { button: PadButton::Back, slot: None, action: None },
            ],
            keyboard: vec![KeyBinding::new(vk::ESCAPE, 0, None)],
            ..InputFile::default()
        };
        let m = hand.map();
        assert_eq!(m.pad_at(0, PadButton::A), Some(Action::Ok));
        assert_eq!(m.pad_at(0, PadButton::B), Some(Action::Back));
        assert_eq!(m.key(vk::ESCAPE, 0), Some(Action::Back));
        assert!(hand.remapped_keys().is_empty(), "locked keys are never the daemon's to send");
    }

    // ----- Properties -----

    fn arb_action() -> impl Strategy<Value = Option<Action>> {
        prop::option::of(prop::sample::select(ASSIGNABLE.to_vec()))
    }

    fn arb_button() -> impl Strategy<Value = Button> {
        prop_oneof![
            (any::<u16>(), 0u8..16).prop_map(|(vk, mods)| Button::Key { vk, mods }),
            (any::<u16>(), any::<u16>()).prop_map(|(page, usage)| Button::Hid { page, usage }),
            prop::sample::select(PadButton::ALL.to_vec()).prop_map(Button::Pad),
        ]
    }

    /// Mostly the buttons that matter (defaults, locked keys), some random.
    fn arb_button_text() -> impl Strategy<Value = String> {
        prop_oneof![
            prop::sample::select(vec![
                "key:13",
                "key:27",
                "key:36",
                "key:8",
                "key:166",
                "key:170",
                "key:172",
                "key:116",
                "hid:12:65",
                "hid:12:70",
                "hid:12:207",
                "a",
                "b",
                "x",
                "back",
                "start",
                "guide",
            ])
            .prop_map(String::from),
            arb_button().prop_map(|b| b.to_string()),
        ]
    }

    fn arb_device() -> impl Strategy<Value = &'static str> {
        prop::sample::select(vec![KEYBOARD, EVERY_CONTROLLER, "xinput-0", "xinput-1", "xinput-3"])
    }

    fn arb_file() -> impl Strategy<Value = InputFile> {
        prop::collection::vec((arb_device(), arb_button_text(), arb_action()), 0..24).prop_map(|changes| {
            let mut f = InputFile::default();
            for (d, b, a) in changes {
                let _ = f.assign(d, &b, a);
            }
            f
        })
    }

    proptest! {
        #[test]
        fn button_text_round_trips(b in arb_button()) {
            prop_assert_eq!(b.to_string().parse::<Button>(), Ok(b));
        }

        #[test]
        fn reading_any_text_is_canonical(text in "\\PC{0,16}|(key|hid):[0-9:]{0,12}") {
            if let Ok(b) = text.parse::<Button>() {
                prop_assert_eq!(b.to_string(), text);
            }
        }

        #[test]
        fn input_json_reads_back_the_same(f in arb_file(), mode in prop::sample::select(vec![VoiceMode::Tap, VoiceMode::Hold])) {
            let f = InputFile { voice_mode: mode, ..f };
            let text = serde_json::to_string(&f).unwrap();
            prop_assert_eq!(serde_json::from_str::<InputFile>(&text).unwrap(), f);
        }

        /// Whatever is assigned, in any order: the locked keys, the Home
        /// buttons, and an OK and a Back on every controller stay.
        #[test]
        fn no_sequence_of_changes_locks_anyone_out(f in arb_file()) {
            let m = f.map();
            let raw = InputMap::raw(&f);
            for (k, a) in LOCKED_KEYS {
                prop_assert_eq!(m.key(k, 0), Some(a));
            }
            prop_assert_eq!(m.key(vk::BROWSER_HOME, 0), Some(Action::Home));
            prop_assert_eq!(m.pad(PadButton::Guide), Some(Action::Home));
            for slot in 0..PAD_SLOTS {
                prop_assert!(!raw.pad_missing(slot, Action::Ok), "slot {} has no OK", slot);
                prop_assert!(!raw.pad_missing(slot, Action::Back), "slot {} has no Back", slot);
            }
            prop_assert!(f.problems().is_empty());
        }

        /// An accepted change does what it says; a refused one changes nothing.
        #[test]
        fn assign_is_exact(f in arb_file(), d in arb_device(), b in arb_button_text(), a in arb_action()) {
            let mut g = f.clone();
            match g.assign(d, &b, a) {
                Ok(()) => prop_assert_eq!(g.map().action_of(d, &b.parse().unwrap()), a),
                Err(_) => prop_assert_eq!(g, f),
            }
        }

        /// Assigning what a button already does changes nothing (idempotence).
        #[test]
        fn assigning_twice_is_assigning_once(f in arb_file(), d in arb_device(), b in arb_button_text(), a in arb_action()) {
            let mut once = f.clone();
            if once.assign(d, &b, a).is_ok() {
                let mut twice = once.clone();
                prop_assert!(twice.assign(d, &b, a).is_ok());
                prop_assert_eq!(twice, once);
            }
        }
    }

    /// Mutation testing (docs/testing/mutants.md): every digit key, the keys
    /// the window reads itself, controller slots out of range, and devices
    /// that do not have a kind of button.
    #[test]
    fn digits_ui_keys_slots_and_devices_are_exact() {
        let m = InputMap::default();
        for (i, digit) in DIGITS.into_iter().enumerate() {
            let i = i as u16;
            assert_eq!(m.key(vk::DIGIT_0 + i, 0), Some(digit));
            assert_eq!(m.key(vk::NUMPAD_0 + i, 0), Some(digit));
            assert!(m.ui_does(vk::DIGIT_0 + i, 0, digit), "the window reads digit {i} itself");
            assert!(m.ui_does(vk::NUMPAD_0 + i, 0, digit), "the window reads numpad {i} itself");
        }
        assert!(!m.ui_does(vk::DIGIT_0 + 10, 0, Action::Ok), "the key after 9 is not a digit");
        assert!(!m.ui_does(vk::NUMPAD_0 + 10, 0, Action::Ok));
        assert!(m.ui_does(vk::UP, 0, Action::Up));
        assert!(!m.ui_does(vk::UP, 0, Action::Down), "only the action it does");
        assert!(!m.ui_does(vk::UP, CTRL, Action::Up), "not with a modifier");
        assert!(!m.ui_does(vk::ENTER, WIN | ALT, Action::Home), "the green button is the daemon's");
        assert!(!m.ui_does(vk::VOLUME_UP, 0, Action::VolumeUp), "volume is the daemon's");
        assert_eq!(m.key(vk::APPS, 0), Some(Action::Menu));
        assert!(!m.ui_does(vk::APPS, 0, Action::Menu), "the window has no Menu key: the daemon sends it");
        for (key, action) in [
            (vk::BROWSER_BACK, Action::Back),
            (vk::BROWSER_HOME, Action::Home),
            (vk::PLAY_PAUSE, Action::PlayPause),
            (vk::MEDIA_STOP, Action::Stop),
        ] {
            assert_eq!(m.key(key, 0), Some(action));
            assert!(!m.ui_does(key, 0, action), "the window never gets key {key}: the daemon sends it");
        }
        assert_eq!(m.key(vk::ENTER, WIN | ALT), Some(Action::Home));

        // A controller entry for a slot that does not exist changes nothing.
        let f = InputFile {
            gamepad: vec![PadBinding { button: PadButton::X, slot: Some(PAD_SLOTS), action: Some(Action::Voice) }],
            ..InputFile::default()
        };
        let m = f.map();
        assert_eq!(m.pad_at(PAD_SLOTS, PadButton::X), None);
        assert!(!m.pad_slots.contains_key(&(PAD_SLOTS, PadButton::X)));

        // Keyboard buttons only on the keyboard, controller buttons only on controllers.
        let up = Button::Key { vk: vk::UP, mods: 0 };
        let ok = Button::Hid { page: PAGE_CONSUMER, usage: 0x0041 };
        assert_eq!(m.action_of(KEYBOARD, &up), Some(Action::Up));
        assert_eq!(m.action_of(KEYBOARD, &ok), Some(Action::Ok));
        assert_eq!(m.action_of("xinput-0", &up), None);
        assert_eq!(m.action_of("xinput-0", &ok), None);
        assert_eq!(m.action_of(EVERY_CONTROLLER, &up), None);
        assert_eq!(m.action_of(KEYBOARD, &Button::Pad(PadButton::A)), None);
        assert_eq!(m.action_of(EVERY_CONTROLLER, &Button::Pad(PadButton::A)), Some(Action::Ok));
    }

    #[test]
    fn button_errors_say_what_is_wrong() {
        assert!(ButtonError::Fixed.to_string().contains("always moves"));
        assert_eq!(ButtonError::Unknown("zz".into()).to_string(), "\"zz\" is not a button Tenfoot knows.");
    }

    /// The Buttons screen's lists: every button of a device, keys before
    /// remote buttons before controller buttons, then by code.
    #[test]
    fn button_lists_are_complete_and_in_order() {
        let m = InputMap::default();
        let home: Vec<String> = m.buttons_for(KEYBOARD, Action::Home).iter().map(Button::to_string).collect();
        assert_eq!(home, ["key:36", "key:172", "key:13:10", "hid:65468:13"]);
        let keys = m.buttons(KEYBOARD);
        assert_eq!(keys.len(), m.keys.len() + m.hid.len());
        assert!(keys.contains(&(Button::Key { vk: vk::UP, mods: 0 }, Action::Up)));
        let order: Vec<(u8, u32, u32)> = keys.iter().map(|(b, _)| sort_key(b)).collect();
        assert!(order.windows(2).all(|w| w[0] < w[1]), "sorted: {order:?}");
        let pads: Vec<Button> = m.buttons("xinput-0").into_iter().map(|(b, _)| b).collect();
        let want = [
            PadButton::A,
            PadButton::B,
            PadButton::Lb,
            PadButton::Rb,
            PadButton::Guide,
            PadButton::Back,
            PadButton::Start,
        ];
        assert_eq!(pads, want.map(Button::Pad));
        let back = m.buttons_for(EVERY_CONTROLLER, Action::Back);
        assert_eq!(back, [Button::Pad(PadButton::B), Button::Pad(PadButton::Back)]);
        assert!(m.buttons("television").is_empty());
    }

    #[test]
    fn fixed_meanings_belong_to_their_device() {
        assert!(fixed_meaning("xinput-0", "dpadUp").is_some_and(|t| t.contains("always moves")));
        assert!(fixed_meaning(KEYBOARD, "key:27").is_some_and(|t| t.contains("always means Back")));
        assert_eq!(fixed_meaning("xinput-0", "key:27"), None, "the Escape key is not a controller's");
        assert_eq!(fixed_meaning(KEYBOARD, "key:116"), None);
    }

    #[test]
    fn a_newer_input_file_is_a_problem() {
        assert!(InputFile::default().problems().is_empty());
        let newer = InputFile { schema: INPUT_SCHEMA + 1, ..InputFile::default() };
        assert_eq!(newer.problems().len(), 1);
    }

    /// Assigning one button never drops another's entry: the same key with
    /// another modifier, another remote button, the same button on another
    /// controller.
    #[test]
    fn assigning_keeps_the_other_entries() {
        let mut f = InputFile::default();
        f.assign(KEYBOARD, "key:116", Some(Action::Voice)).unwrap();
        f.assign(KEYBOARD, "key:116:1", Some(Action::Menu)).unwrap();
        f.assign(KEYBOARD, "key:116", None).unwrap();
        assert_eq!(f.map().key(116, CTRL), Some(Action::Menu));
        assert_eq!(f.map().key(116, 0), None);

        f.assign(KEYBOARD, "hid:12:65", Some(Action::Menu)).unwrap();
        assert_eq!(f.map().hid(PAGE_CONSUMER, 0x41), Some(Action::Menu));
        f.assign(KEYBOARD, "hid:12:66", Some(Action::Voice)).unwrap();
        f.assign(KEYBOARD, "hid:12:65", Some(Action::Ok)).unwrap();
        assert_eq!(f.hid, vec![HidBinding { page: PAGE_CONSUMER, usage: 0x42, action: Some(Action::Voice) }]);

        f.assign("xinput-1", "x", Some(Action::Voice)).unwrap();
        f.assign("xinput-2", "x", Some(Action::Menu)).unwrap();
        f.assign("xinput-1", "x", None).unwrap();
        assert_eq!(f.map().pad_at(2, PadButton::X), Some(Action::Menu));
        assert_eq!(f.map().pad_at(1, PadButton::X), None);
    }
}
