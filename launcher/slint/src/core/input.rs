//! Keyboard keys to the plan §4.6 actions (launcher/ui/src/core/input.ts).
//! Remotes that act as keyboards send these keys; the daemon sends the rest
//! as `input` messages, which take the same path in the core.

use std::collections::HashSet;

use launcher_core::protocol::Action;
use slint::platform::Key;

/// What a key press carries (Slint's `KeyEvent`, reduced to what the core reads).
#[derive(Clone, Debug, Default)]
pub struct KeyPress {
    /// Slint's key text: a character, or one of `slint::platform::Key`'s codes.
    pub text: String,
    pub alt: bool,
    pub control: bool,
    pub meta: bool,
    /// The key is held and this is the system's auto-repeat, not a new press.
    pub repeat: bool,
}

impl KeyPress {
    pub fn key(key: Key) -> KeyPress {
        KeyPress { text: char::from(key).to_string(), ..KeyPress::default() }
    }

    pub fn text(text: &str) -> KeyPress {
        KeyPress { text: text.to_string(), ..KeyPress::default() }
    }

    /// The same key, as the system's auto-repeat while it is held.
    pub fn repeated(self) -> KeyPress {
        KeyPress { repeat: true, ..self }
    }
}

fn is(text: &str, key: Key) -> bool {
    let mut chars = text.chars();
    chars.next() == Some(char::from(key)) && chars.next().is_none()
}

const KEYS: [(Key, Action); 12] = [
    (Key::UpArrow, Action::Up),
    (Key::DownArrow, Action::Down),
    (Key::LeftArrow, Action::Left),
    (Key::RightArrow, Action::Right),
    (Key::Return, Action::Ok),
    (Key::Space, Action::Ok),
    (Key::Escape, Action::Back),
    (Key::Backspace, Action::Back),
    (Key::Back, Action::Back),
    (Key::Home, Action::Home),
    (Key::PageUp, Action::RowPrev),
    (Key::PageDown, Action::RowNext),
];

/// Windows virtual-key codes of the keys above, for `inputMap`: a key the
/// daemon remaps (input.json) arrives as an `input` message, so the UI must
/// not also give it its own meaning.
fn virtual_key(text: &str) -> Option<u16> {
    let table: [(Key, u16); 13] = [
        (Key::UpArrow, 0x26),
        (Key::DownArrow, 0x28),
        (Key::LeftArrow, 0x25),
        (Key::RightArrow, 0x27),
        (Key::Return, 0x0d),
        (Key::Space, 0x20),
        (Key::Escape, 0x1b),
        (Key::Backspace, 0x08),
        (Key::Back, 0xa6),
        (Key::Home, 0x24),
        (Key::PageUp, 0x21),
        (Key::PageDown, 0x22),
        (Key::Menu, 0x5d),
    ];
    if let Some((_, vk)) = table.iter().find(|(k, _)| is(text, *k)) {
        return Some(*vk);
    }
    let mut chars = text.chars();
    match (chars.next(), chars.next()) {
        // Digits and letters: the VK code is the upper-case ASCII code.
        (Some(c), None) if c.is_ascii_alphanumeric() => Some(c.to_ascii_uppercase() as u16),
        _ => None,
    }
}

/// The keys `input.json` remaps (from the daemon's `inputMap` message).
#[derive(Default)]
pub struct KeyMap {
    remapped: HashSet<u16>,
}

impl KeyMap {
    pub fn set_remapped(&mut self, vks: &[u16]) {
        self.remapped = vks.iter().copied().collect();
    }

    /// The action for a key press, or `None` if the key is not one of ours.
    /// `typing`: a text field has the keyboard, so Space and Backspace type.
    pub fn action(&self, press: &KeyPress, typing: bool) -> Option<Action> {
        if press.alt || press.control || press.meta {
            return None;
        }
        if let Some(vk) = virtual_key(&press.text)
            && self.remapped.contains(&vk)
        {
            return None;
        }
        if typing && (is(&press.text, Key::Space) || is(&press.text, Key::Backspace)) {
            return None;
        }
        let mut chars = press.text.chars();
        if let (Some(c), None) = (chars.next(), chars.next())
            && c.is_ascii_digit()
        {
            return digit(c);
        }
        // On a PC the daemon reads this key.
        if cfg!(target_os = "android") && is(&press.text, Key::Menu) {
            return Some(Action::Menu);
        }
        KEYS.iter().find(|(k, _)| is(&press.text, *k)).map(|(_, a)| *a)
    }
}

/// The actions a held key repeats at the gamepad's pace: the moves.
fn paced(action: Action) -> bool {
    matches!(action, Action::Up | Action::Down | Action::Left | Action::Right | Action::RowPrev | Action::RowNext)
}

/// The actions that act once per press, however long the key is held: a
/// slow press must not flip a switch twice or step out of two screens.
fn once_per_press(action: Action) -> bool {
    matches!(action, Action::Ok | Action::Back | Action::Home | Action::Menu | Action::PlayPause)
}

/// A held key on a keyboard or a remote repeats as the gamepad's D-pad does
/// (one step at once, a pause, then a steady step; `buttons::InputFile`'s
/// `repeat_delay_ms` / `repeat_interval_ms`), not at the system's key
/// repeat (about 30 a second). Times are milliseconds since start-up.
#[derive(Clone, Debug)]
pub struct KeyPace {
    delay_ms: u64,
    interval_ms: u64,
    /// The held move and when its next step may act.
    held: Option<(Action, u64)>,
    /// The last move that acted, from any source, and when.
    last_move: Option<(Action, u64)>,
    /// The last move that acted was a key's repeat.
    repeating: bool,
}

impl Default for KeyPace {
    fn default() -> KeyPace {
        let file = launcher_core::buttons::InputFile::default();
        KeyPace::new(file.repeat_delay_ms, file.repeat_interval_ms)
    }
}

impl KeyPace {
    pub fn new(delay_ms: u64, interval_ms: u64) -> KeyPace {
        KeyPace { delay_ms, interval_ms, held: None, last_move: None, repeating: false }
    }

    /// The time between two steps of a held move.
    pub fn interval_ms(&self) -> u64 {
        self.interval_ms
    }

    /// Whether a key's action acts now. A new press always does; a repeat
    /// of a move only at the paced times; a repeat of OK, Back, Home, Menu
    /// or Play never. Other repeats (digits) act as they come.
    pub fn key(&mut self, action: Action, repeat: bool, now_ms: u64) -> bool {
        if !repeat {
            self.held = paced(action).then_some((action, now_ms + self.delay_ms));
            self.repeating = false;
            return true;
        }
        if once_per_press(action) {
            return false;
        }
        if !paced(action) {
            return true;
        }
        match self.held {
            Some((held, next)) if held == action => {
                if now_ms < next {
                    return false;
                }
                // After a long gap (a slow frame) count again rather than burst.
                let next = next + self.interval_ms;
                self.held = Some((action, if next <= now_ms { now_ms + self.interval_ms } else { next }));
            }
            // A repeat with no press seen (the window got the keyboard
            // mid-hold): it counts as the first press.
            _ => self.held = Some((action, now_ms + self.delay_ms)),
        }
        self.repeating = true;
        true
    }

    /// A move about to act, from a key, the daemon or the wheel: whether it
    /// continues a held direction (then the rows glide at a steady speed).
    /// A key's repeat is held; so is the same move arriving within one and a
    /// half steps of the last (the daemon's paced D-pad).
    pub fn held(&mut self, action: Action, now_ms: u64) -> bool {
        if !paced(action) {
            self.last_move = None;
            return false;
        }
        let soon = self
            .last_move
            .is_some_and(|(last, at)| last == action && now_ms.saturating_sub(at) <= self.interval_ms * 3 / 2);
        self.last_move = Some((action, now_ms));
        std::mem::take(&mut self.repeating) || soon
    }
}

fn digit(c: char) -> Option<Action> {
    Some(match c {
        '0' => Action::Digit0,
        '1' => Action::Digit1,
        '2' => Action::Digit2,
        '3' => Action::Digit3,
        '4' => Action::Digit4,
        '5' => Action::Digit5,
        '6' => Action::Digit6,
        '7' => Action::Digit7,
        '8' => Action::Digit8,
        '9' => Action::Digit9,
        _ => return None,
    })
}

/// The digit an action stands for (`digit3` -> 3).
pub fn digit_of(action: Action) -> Option<u8> {
    let all = [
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
    all.iter().position(|a| *a == action).map(|i| i as u8)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arrows_ok_back_home_and_rows() {
        let map = KeyMap::default();
        assert_eq!(map.action(&KeyPress::key(Key::UpArrow), false), Some(Action::Up));
        assert_eq!(map.action(&KeyPress::key(Key::Return), false), Some(Action::Ok));
        assert_eq!(map.action(&KeyPress::key(Key::Escape), false), Some(Action::Back));
        assert_eq!(map.action(&KeyPress::key(Key::Home), false), Some(Action::Home));
        assert_eq!(map.action(&KeyPress::key(Key::PageDown), false), Some(Action::RowNext));
        assert_eq!(map.action(&KeyPress::text("7"), false), Some(Action::Digit7));
        assert_eq!(map.action(&KeyPress::text("x"), false), None);
    }

    #[test]
    fn modifiers_leave_the_key_alone() {
        let map = KeyMap::default();
        let press = KeyPress { control: true, ..KeyPress::key(Key::Home) };
        assert_eq!(map.action(&press, false), None);
    }

    #[test]
    fn remapped_keys_are_left_to_the_daemon() {
        let mut map = KeyMap::default();
        map.set_remapped(&[0x24, 0x31]);
        assert_eq!(map.action(&KeyPress::key(Key::Home), false), None);
        assert_eq!(map.action(&KeyPress::text("1"), false), None);
        assert_eq!(map.action(&KeyPress::key(Key::UpArrow), false), Some(Action::Up));
    }

    #[test]
    fn typing_keeps_space_and_backspace() {
        let map = KeyMap::default();
        assert_eq!(map.action(&KeyPress::key(Key::Space), true), None);
        assert_eq!(map.action(&KeyPress::key(Key::Backspace), true), None);
        assert_eq!(map.action(&KeyPress::key(Key::Home), true), Some(Action::Home));
    }

    #[test]
    fn a_held_arrow_steps_at_the_gamepads_pace() {
        // Windows repeats about every 33 ms after its own delay.
        let mut pace = KeyPace::new(400, 120);
        assert!(pace.key(Action::Right, false, 0), "the press acts at once");
        let acted: Vec<u64> = (1..=30).map(|i| 250 + i * 33).filter(|&t| pace.key(Action::Right, true, t)).collect();
        assert_eq!(acted, vec![415, 547, 646, 778, 910, 1009, 1141, 1240], "steps 120 ms apart after 400 ms");
        assert!(!pace.key(Action::Right, true, 1260), "no burst inside an interval");
    }

    #[test]
    fn ok_back_home_menu_and_play_act_once_per_press() {
        let mut pace = KeyPace::default();
        for action in [Action::Ok, Action::Back, Action::Home, Action::Menu, Action::PlayPause] {
            assert!(pace.key(action, false, 0), "{action:?}: the press acts");
            for t in [33, 500, 2_000] {
                assert!(!pace.key(action, true, t), "{action:?}: its repeat at {t} ms does not");
            }
        }
        assert!(pace.key(Action::Digit3, true, 10), "a held digit still repeats");
    }

    #[test]
    fn a_new_direction_starts_its_own_hold() {
        let mut pace = KeyPace::new(400, 120);
        assert!(pace.key(Action::Right, false, 0));
        assert!(pace.key(Action::Down, false, 100), "a new press acts at once");
        assert!(!pace.key(Action::Down, true, 300), "its own delay");
        assert!(pace.key(Action::Down, true, 500));
        assert!(pace.key(Action::Left, true, 510), "a repeat with no press seen acts once");
        assert!(!pace.key(Action::Left, true, 600));
    }

    #[test]
    fn held_moves_are_told_apart_from_presses() {
        let mut pace = KeyPace::new(400, 120);
        assert!(pace.key(Action::Right, false, 0));
        assert!(!pace.held(Action::Right, 0), "the first press eases");
        assert!(pace.key(Action::Right, true, 400));
        assert!(pace.held(Action::Right, 400), "a key's repeat glides steadily");
        // The daemon's paced D-pad: no repeat flag, the same move every 120 ms.
        assert!(pace.held(Action::Right, 520));
        assert!(!pace.held(Action::Left, 600), "another direction is a new press");
        assert!(!pace.held(Action::Left, 1_000), "a slow second press is a press");
        assert!(!pace.held(Action::Ok, 1_050));
        assert!(!pace.held(Action::Left, 1_100), "OK in between breaks the hold");
    }

    #[test]
    fn digits_round_trip() {
        assert_eq!(digit_of(Action::Digit4), Some(4));
        assert_eq!(digit_of(Action::Ok), None);
    }
}
