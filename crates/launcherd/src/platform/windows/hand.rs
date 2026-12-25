//! [`PhoneHand`] for Windows (0.3.0): the phone remote moves the real pointer
//! and presses keys in the window in front, as a mouse or a remote would.
//! Nothing is sent in laptop test mode. Windows itself refuses input to
//! programs that run as administrator. Needs a device test.
#![allow(unsafe_code)] // Win32 calls; each block has a SAFETY comment.

use windows_sys::Win32::Foundation::POINT;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBDINPUT, KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, KEYEVENTF_UNICODE,
    MOUSEEVENTF_ABSOLUTE, MOUSEEVENTF_HWHEEL, MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, MOUSEEVENTF_MOVE,
    MOUSEEVENTF_WHEEL, MOUSEINPUT, SendInput,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{GetCursorPos, GetSystemMetrics, SM_CXSCREEN, SM_CYSCREEN};

use crate::platform::{HandInput, PhoneHand};
use launcher_core::buttons::vk;

/// One wheel notch (120) scrolls about this many pixels of a page.
const NOTCH_PIXELS: i32 = 100;

pub struct WinHand;

/// Where the pointer goes on a TV `size` pixels wide and high: `from`, moved by
/// `by` in pixels of a screen 1920 wide, never off the TV.
fn moved(from: (i32, i32), by: (i32, i32), size: (i32, i32)) -> (i32, i32) {
    let along = |at: i32, by: i32, end: i32| {
        // Rounded away from zero, so the slowest move still moves on a small TV.
        let part = by.saturating_mul(size.0);
        let step = (part.abs().saturating_add(1919) / 1920) * part.signum();
        at.saturating_add(step).clamp(0, (end - 1).max(0))
    };
    (along(from.0, by.0, size.0), along(from.1, by.1, size.1))
}

/// A pixel as `SendInput` counts across the TV: 0 to 65535, the pixel's middle.
fn absolute(at: i32, size: i32) -> i32 {
    let size = i64::from(size.max(1));
    i32::try_from((i64::from(at) * 65_536 + 32_768) / size).unwrap_or(0)
}

/// The arrows share their scan codes with the number pad, so they are marked.
fn extended(key: u16) -> bool {
    !matches!(key, vk::ENTER | vk::ESCAPE | vk::BACKSPACE)
}

fn mouse(flags: u32, dx: i32, dy: i32, data: i32) -> INPUT {
    let mi = MOUSEINPUT { dx, dy, mouseData: data.cast_unsigned(), dwFlags: flags, time: 0, dwExtraInfo: 0 };
    INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi } }
}

fn key(key: u16, up: bool) -> INPUT {
    let flags = if extended(key) { KEYEVENTF_EXTENDEDKEY } else { 0 } | if up { KEYEVENTF_KEYUP } else { 0 };
    let ki = KEYBDINPUT { wVk: key, wScan: 0, dwFlags: flags, time: 0, dwExtraInfo: 0 };
    INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki } }
}

/// Letters go as themselves, not as keys: each half of an emoji is its own event.
fn letters(text: &str) -> Vec<INPUT> {
    let unit = |unit: u16, up: u32| {
        let ki = KEYBDINPUT { wVk: 0, wScan: unit, dwFlags: KEYEVENTF_UNICODE | up, time: 0, dwExtraInfo: 0 };
        INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki } }
    };
    text.encode_utf16().flat_map(|u| [unit(u, 0), unit(u, KEYEVENTF_KEYUP)]).collect()
}

fn events(input: HandInput) -> Vec<INPUT> {
    match input {
        HandInput::Move { dx, dy } => {
            let mut at = POINT { x: 0, y: 0 };
            // SAFETY: `at` is a live POINT for the whole call; the metrics take no pointers.
            let (ok, size) =
                unsafe { (GetCursorPos(&mut at) != 0, (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN))) };
            if !ok {
                return Vec::new();
            }
            let (x, y) = moved((at.x, at.y), (dx, dy), size);
            let flags = MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE;
            vec![mouse(flags, absolute(x, size.0), absolute(y, size.1), 0)]
        }
        HandInput::Click => vec![mouse(MOUSEEVENTF_LEFTDOWN, 0, 0, 0), mouse(MOUSEEVENTF_LEFTUP, 0, 0, 0)],
        HandInput::Scroll { dx, dy } => {
            let turn = |pixels: i32| pixels.saturating_mul(120) / NOTCH_PIXELS;
            let mut turns = Vec::new();
            if dy != 0 {
                // The wheel counts away from the person: down the page is negative.
                turns.push(mouse(MOUSEEVENTF_WHEEL, 0, 0, -turn(dy)));
            }
            if dx != 0 {
                turns.push(mouse(MOUSEEVENTF_HWHEEL, 0, 0, turn(dx)));
            }
            turns
        }
        HandInput::Key(k) => vec![key(k, false), key(k, true)],
        HandInput::Text(text) => letters(&text),
    }
}

impl PhoneHand for WinHand {
    fn send(&self, input: HandInput) {
        if cfg!(test) || std::env::var_os("TV_LAUNCHER_LAPTOP_TEST").is_some() {
            return;
        }
        let events = events(input);
        if events.is_empty() {
            return;
        }
        // SAFETY: a live array of INPUT structs with their count and size passed.
        unsafe { SendInput(events.len() as u32, events.as_ptr(), std::mem::size_of::<INPUT>() as i32) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pointer_moves_by_the_tvs_own_size_and_stays_on_it() {
        assert_eq!(moved((100, 100), (10, -5), (1920, 1080)), (110, 95));
        assert_eq!(moved((100, 100), (10, -5), (3840, 2160)), (120, 90), "twice as many pixels on 4K");
        assert_eq!(moved((100, 100), (1, -1), (1280, 720)), (101, 99), "the slowest move still moves");
        assert_eq!(moved((5, 5), (-900, -900), (1920, 1080)), (0, 0));
        assert_eq!(moved((1900, 1000), (i32::MAX, i32::MAX), (1920, 1080)), (1919, 1079));
    }

    #[test]
    fn letters_are_typed_as_themselves() {
        let typed = letters("é😀");
        // SAFETY: `letters` makes keyboard events only.
        let units: Vec<(u16, u16, u32)> =
            typed.iter().map(|i| unsafe { i.Anonymous.ki }).map(|k| (k.wVk, k.wScan, k.dwFlags)).collect();
        let both = |u| [(0, u, KEYEVENTF_UNICODE), (0, u, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP)];
        assert_eq!(units, [both(0x00E9), both(0xD83D), both(0xDE00)].concat());
    }

    #[test]
    fn every_pixel_lands_on_itself() {
        for size in [720, 1080, 1366, 1920, 3840] {
            for at in 0..size {
                assert_eq!(absolute(at, size) * size / 65_536, at, "{at} of {size}");
            }
        }
    }
}
