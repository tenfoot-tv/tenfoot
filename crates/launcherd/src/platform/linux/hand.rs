//! [`PhoneHand`] for Linux (0.4.0): the phone remote moves the real pointer
//! and presses keys in the window in front, through X11's test extension, as a
//! mouse or a remote would. The volume goes to the sound system itself, since
//! Tenfoot's own session has no desktop that listens to volume keys. Nothing
//! is sent in laptop test mode. Under Wayland it reaches X11 programs only.
//!
//! Needs device test: only run on an invisible test screen so far.

use std::collections::BTreeMap;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use launcher_core::buttons::vk;
use x11rb::connection::Connection;
use x11rb::protocol::xproto::{
    BUTTON_PRESS_EVENT, BUTTON_RELEASE_EVENT, ConnectionExt as _, KEY_PRESS_EVENT, KEY_RELEASE_EVENT,
    MOTION_NOTIFY_EVENT,
};
use x11rb::protocol::xtest::ConnectionExt as _;

use super::{sound, x11::X11};
use crate::platform::{HandInput, PhoneHand, moved};

/// One turn of the wheel scrolls about this many pixels of a page.
const NOTCH_PIXELS: i32 = 100;
/// X11's names for the wheel: buttons 4 to 7.
const WHEEL_UP: u8 = 4;
const WHEEL_DOWN: u8 = 5;
const WHEEL_LEFT: u8 = 6;
const WHEEL_RIGHT: u8 = 7;
/// How long programs get to read the letters put on spare keys, before those
/// keys are pressed and before they change again.
const LETTERS_WAIT: Duration = Duration::from_millis(80);
/// Spare keys are empty again this long after the last letter.
const LETTERS_KEPT: Duration = Duration::from_secs(1);

/// Sends from a thread of its own: typing waits for the program in front, and
/// the daemon must not.
#[derive(Default)]
pub struct LinuxHand(Mutex<Option<Sender<HandInput>>>);

impl PhoneHand for LinuxHand {
    fn send(&self, input: HandInput) {
        if cfg!(test) || std::env::var_os("TV_LAUNCHER_LAPTOP_TEST").is_some() {
            return;
        }
        let mut to = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let Some(input) = (match to.as_ref() {
            Some(running) => running.send(input).err().map(|gone| gone.0),
            None => Some(input),
        }) else {
            return;
        };
        let (tx, rx) = channel();
        let started = std::thread::Builder::new().name("phone-hand".into()).spawn(move || work(&rx));
        *to = started.is_ok().then_some(tx);
        if let Some(running) = to.as_ref() {
            let _ = running.send(input);
        }
    }
}

fn work(from: &Receiver<HandInput>) {
    let mut hand: Option<Hand> = None;
    loop {
        let input = match from.recv_timeout(LETTERS_KEPT) {
            Ok(input) => input,
            Err(RecvTimeoutError::Timeout) => {
                if hand.as_mut().is_some_and(|h| h.empty_spare_keys().is_err()) {
                    hand = None;
                }
                continue;
            }
            Err(RecvTimeoutError::Disconnected) => return,
        };
        if hand.is_none() {
            hand = X11::connect().map(Hand::new).ok();
        }
        // An X server that went away: the next press connects again.
        if hand.as_mut().is_some_and(|h| h.act(input).is_err()) {
            hand = None;
        }
    }
}

struct Hand {
    x: X11,
    /// Pixels not yet worth a turn of the wheel.
    left_over: (i32, i32),
    /// Keys the keyboard has no use for, holding letters now.
    spare: Vec<u8>,
}

/// X11's name for a letter: Latin-1 as it is, the rest by its Unicode number.
fn letter_symbol(letter: char) -> Option<u32> {
    let number = u32::from(letter);
    match number {
        0x20..=0x7e | 0xa0..=0xff => Some(number),
        0x100.. => Some(0x0100_0000 | number),
        _ => None,
    }
}

/// X11's name for a key the phone remote presses.
fn key_symbol(key: u16) -> Option<u32> {
    Some(match key {
        vk::UP => 0xff52,
        vk::DOWN => 0xff54,
        vk::LEFT => 0xff51,
        vk::RIGHT => 0xff53,
        vk::ENTER => 0xff0d,
        vk::ESCAPE => 0xff1b,
        vk::BACKSPACE => 0xff08,
        vk::BROWSER_BACK => 0x1008_ff26,
        vk::VOLUME_UP => 0x1008_ff13,
        vk::VOLUME_DOWN => 0x1008_ff11,
        vk::VOLUME_MUTE => 0x1008_ff12,
        _ => return None,
    })
}

/// Whole turns of the wheel in `pixels` and what came before, and the rest.
fn turns(before: i32, pixels: i32) -> (i32, i32) {
    let all = before.saturating_add(pixels);
    (all / NOTCH_PIXELS, all % NOTCH_PIXELS)
}

impl Hand {
    fn new(x: X11) -> Self {
        Self { x, left_over: (0, 0), spare: Vec::new() }
    }

    fn act(&mut self, input: HandInput) -> Result<(), String> {
        match input {
            HandInput::Move { dx, dy } => {
                let tv = self.x.tv_monitor();
                let at = self.x.conn.query_pointer(self.x.root).map_err(failed)?.reply().map_err(failed)?;
                let from = (i32::from(at.root_x) - tv.left, i32::from(at.root_y) - tv.top);
                let (x, y) = moved(from, (dx, dy), (tv.width, tv.height));
                let short = |n: i32| i16::try_from(n).map_err(failed);
                let (x, y) = (short(x + tv.left)?, short(y + tv.top)?);
                self.x.conn.xtest_fake_input(MOTION_NOTIFY_EVENT, 0, 0, self.x.root, x, y, 0).map_err(failed)?;
            }
            HandInput::Click => self.button(1)?,
            HandInput::Scroll { dx, dy } => {
                let ((across, x), (down, y)) = (turns(self.left_over.0, dx), turns(self.left_over.1, dy));
                self.left_over = (x, y);
                for _ in 0..down.unsigned_abs().min(50) {
                    self.button(if down > 0 { WHEEL_DOWN } else { WHEEL_UP })?;
                }
                for _ in 0..across.unsigned_abs().min(50) {
                    self.button(if across > 0 { WHEEL_RIGHT } else { WHEEL_LEFT })?;
                }
            }
            HandInput::Key(vk::VOLUME_UP) if sound::volume_by(5) => {}
            HandInput::Key(vk::VOLUME_DOWN) if sound::volume_by(-5) => {}
            HandInput::Key(vk::VOLUME_MUTE) if sound::mute_or_not() => {}
            HandInput::Key(key) => {
                let Some(symbol) = key_symbol(key) else { return Ok(()) };
                match self.x.keycode(symbol) {
                    Some(code) => self.key(code)?,
                    None => self.on_spare_keys(&[symbol])?,
                }
            }
            HandInput::Text(text) => {
                self.on_spare_keys(&text.chars().filter_map(letter_symbol).collect::<Vec<_>>())?;
            }
        }
        self.x.conn.flush().map_err(failed)
    }

    fn button(&self, button: u8) -> Result<(), String> {
        self.both([BUTTON_PRESS_EVENT, BUTTON_RELEASE_EVENT], button)
    }

    fn key(&self, code: u8) -> Result<(), String> {
        self.both([KEY_PRESS_EVENT, KEY_RELEASE_EVENT], code)
    }

    fn both(&self, events: [u8; 2], which: u8) -> Result<(), String> {
        for event in events {
            self.x.conn.xtest_fake_input(event, which, 0, x11rb::NONE, 0, 0, 0).map_err(failed)?;
        }
        Ok(())
    }

    /// Types any letters, whatever the keyboard's language: they are put on
    /// keys the keyboard has no use for, and those are pressed.
    fn on_spare_keys(&mut self, symbols: &[u32]) -> Result<(), String> {
        if symbols.is_empty() {
            return Ok(());
        }
        // The letters of a moment ago may still be on their way.
        self.empty_spare_keys()?;
        let first = self.x.conn.setup().min_keycode;
        let count = self.x.conn.setup().max_keycode - first + 1;
        let map = self.x.conn.get_keyboard_mapping(first, count).map_err(failed)?.reply().map_err(failed)?;
        let per_key = usize::from(map.keysyms_per_keycode).max(1);
        let free = map.keysyms.chunks(per_key).zip(first..=u8::MAX).filter(|(symbols, code)| {
            // Never a key that is a button to Tenfoot, such as a remote's Home.
            symbols.iter().all(|s| *s == 0) && !crate::input::linux::means_something(*code)
        });
        let free: Vec<u8> = free.map(|(_, code)| code).collect();
        if free.is_empty() {
            return Err("the keyboard has no spare key".into());
        }
        let mut rest = symbols;
        while !rest.is_empty() {
            let mut on: BTreeMap<u32, u8> = BTreeMap::new();
            let fits = rest.iter().take_while(|symbol| {
                let next = free.get(on.len()).copied();
                on.contains_key(symbol) || next.is_some_and(|code| on.insert(**symbol, code).is_none())
            });
            let (now, later) = rest.split_at(fits.count());
            if !self.spare.is_empty() {
                std::thread::sleep(LETTERS_WAIT);
            }
            self.spare = on.values().copied().collect();
            for (symbol, code) in &on {
                // The same with and without Shift.
                self.x.conn.change_keyboard_mapping(1, *code, 2, &[*symbol, *symbol]).map_err(failed)?;
            }
            self.x.conn.get_input_focus().map_err(failed)?.reply().map_err(failed)?;
            std::thread::sleep(LETTERS_WAIT);
            for symbol in now {
                self.key(on[symbol])?;
            }
            self.x.conn.flush().map_err(failed)?;
            rest = later;
        }
        Ok(())
    }

    fn empty_spare_keys(&mut self) -> Result<(), String> {
        if self.spare.is_empty() {
            return Ok(());
        }
        std::thread::sleep(LETTERS_WAIT);
        for code in std::mem::take(&mut self.spare) {
            self.x.conn.change_keyboard_mapping(1, code, 1, &[0]).map_err(failed)?;
        }
        self.x.conn.flush().map_err(failed)
    }
}

fn failed(e: impl std::fmt::Display) -> String {
    e.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn letters_have_x11_names() {
        assert_eq!(letter_symbol('a'), Some(0x61));
        assert_eq!(letter_symbol('é'), Some(0xe9));
        assert_eq!(letter_symbol('ž'), Some(0x0100_017e));
        assert_eq!(letter_symbol('😀'), Some(0x0101_f600));
        assert_eq!(letter_symbol('\n'), None, "Enter is a key of its own");
    }

    #[test]
    fn small_scrolls_add_up_to_a_turn_of_the_wheel() {
        assert_eq!(turns(0, 60), (0, 60));
        assert_eq!(turns(60, 60), (1, 20));
        assert_eq!(turns(20, -250), (-2, -30));
    }
}
