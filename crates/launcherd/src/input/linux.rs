//! The Linux input readers, kept thin: they only turn what the system reports
//! into [`RawEvent`]s; the meaning is decided by `InputRouter`.
//!
//! - Keyboards and remotes through X11's raw events (XInput 2.1), which arrive
//!   while another program is in front, and also when that program holds the
//!   keyboard. Nothing is blocked: the app in front still gets every key,
//!   except a remote's Home button, which is Tenfoot's alone.
//! - Gamepads through the kernel's joystick devices (`/dev/input/js*`), which
//!   the person signed in at the screen may read. No membership of the
//!   `input` group: that would let every program read every key.
//!
//! X11 carries key numbers up to 247 only, so a remote's rarer buttons (above
//! that) are not seen. The kiosk lock's other keys belong to the desktop on
//! Linux: Tenfoot's own session has no shortcuts to swallow.
//!
//! Needs device test: no real remote or gamepad has been tried yet.

use std::collections::{BTreeMap, BTreeSet};
use std::fs::File;
use std::io::Read;
use std::os::fd::{AsFd, BorrowedFd};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::time::{Duration, Instant};

use rustix::event::{PollFd, PollFlags, Timespec, poll};
use x11rb::connection::Connection;
use x11rb::protocol::Event;
use x11rb::protocol::xinput::{ConnectionExt as _, Device, EventMask, XIEventMask};
use x11rb::protocol::xproto::{ConnectionExt as _, GrabMode, KeyButMask, ModMask};
use x11rb::rust_connection::RustConnection;

use super::gamepad::{PadState, bits};
use super::map::{self, vk};
use super::{InputShared, PAD_SLOTS, RawEvent};

/// X11 counts keys from 8.
const X_OFFSET: u32 = 8;
/// The kernel's `KEY_HOMEPAGE`, a remote's Home button.
const KEY_HOMEPAGE: u32 = 172;
/// A held key is said again like Windows does: hold-for-home counts on it.
const REPEAT_FIRST: Duration = Duration::from_millis(400);
const REPEAT_NEXT: Duration = Duration::from_millis(50);
const POLL: Duration = Duration::from_millis(16);
/// How often the readers look for new gamepads, and whether they should end.
const RESCAN: Duration = Duration::from_secs(1);

/// The running readers. Dropping it stops them.
pub struct InputReaders {
    stop: Arc<AtomicBool>,
    x11: Arc<RustConnection>,
    root: u32,
}

impl InputReaders {
    pub fn start(tx: Sender<RawEvent>, _shared: InputShared) -> Result<InputReaders, String> {
        let (x11, screen) = x11rb::connect(None).map_err(|e| format!("no X11 screen ({e})"))?;
        let root = x11.setup().roots.get(screen).ok_or("the X server has no screen")?.root;
        listen(&x11, root).map_err(|e| format!("the X server gives no raw keys ({e})"))?;
        let letters = letters(&x11);
        let x11 = Arc::new(x11);
        let stop = Arc::new(AtomicBool::new(false));
        let (keys_x11, keys_stop, keys_tx) = (x11.clone(), stop.clone(), tx.clone());
        std::thread::Builder::new()
            .name("input-keys".into())
            .spawn(move || read_keys(&keys_x11, &letters, &keys_tx, &keys_stop))
            .map_err(|e| format!("could not start the input thread: {e}"))?;
        let pads_stop = stop.clone();
        std::thread::Builder::new()
            .name("input-pads".into())
            .spawn(move || read_pads(Path::new("/dev/input"), &tx, &pads_stop))
            .map_err(|e| format!("could not start the gamepad thread: {e}"))?;
        Ok(InputReaders { stop, x11, root })
    }

    pub fn gamepads_readable(&self) -> bool {
        true
    }

    /// `home_keys`: a remote's Home button goes to Tenfoot alone (off in the
    /// laptop test). Another program may have it already; the raw event still
    /// arrives then.
    pub fn set_hook(&self, _kiosk_lock: bool, home_keys: bool) {
        let key = (KEY_HOMEPAGE + X_OFFSET) as u8;
        if home_keys {
            let mode = GrabMode::ASYNC;
            if let Ok(asked) = self.x11.grab_key(false, self.root, ModMask::ANY, key, mode, mode) {
                asked.ignore_error();
            }
        } else if let Ok(asked) = self.x11.ungrab_key(key, self.root, ModMask::ANY) {
            asked.ignore_error();
        }
        let _ = self.x11.flush();
    }
}

impl Drop for InputReaders {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

fn listen(x11: &RustConnection, root: u32) -> Result<(), String> {
    let version = x11.xinput_xi_query_version(2, 2).map_err(|e| e.to_string())?.reply().map_err(|e| e.to_string())?;
    // Raw events pass another program's grab only from 2.1 on.
    if (version.major_version, version.minor_version) < (2, 1) {
        return Err(format!("XInput {}.{}", version.major_version, version.minor_version));
    }
    let keys = XIEventMask::RAW_KEY_PRESS | XIEventMask::RAW_KEY_RELEASE;
    let mask = EventMask { deviceid: Device::ALL_MASTER.into(), mask: vec![keys] };
    x11.xinput_xi_select_events(root, &[mask]).map_err(|e| e.to_string())?.check().map_err(|e| e.to_string())
}

/// Letters and digits by the person's keyboard layout, as Windows names them.
fn letters(x11: &RustConnection) -> BTreeMap<u32, u16> {
    let (first, last) = (x11.setup().min_keycode, x11.setup().max_keycode);
    let Some(map) = x11.get_keyboard_mapping(first, last - first + 1).ok().and_then(|c| c.reply().ok()) else {
        return BTreeMap::new();
    };
    let per_key = usize::from(map.keysyms_per_keycode).max(1);
    let named = map.keysyms.chunks(per_key).zip(u32::from(first)..).filter_map(|(symbols, code)| {
        let letter = u8::try_from(*symbols.first()?).ok().filter(u8::is_ascii_alphanumeric)?;
        Some((code - X_OFFSET, u16::from(letter.to_ascii_uppercase())))
    });
    named.collect()
}

/// The kernel's key number as Windows' virtual key.
fn virtual_key(code: u32, letters: &BTreeMap<u32, u16>) -> Option<u16> {
    let key = match code {
        1 => vk::ESCAPE,
        14 => vk::BACKSPACE,
        15 => vk::TAB,
        // Enter, the number pad's, and a remote's OK and Select.
        28 | 96 | 0x160 | 0x161 => vk::ENTER,
        29 => vk::LCONTROL,
        97 => vk::RCONTROL,
        42 => vk::LSHIFT,
        54 => vk::RSHIFT,
        56 => vk::LALT,
        100 => vk::RALT,
        57 => vk::SPACE,
        59..=68 => vk::F1 + (code - 59) as u16,
        87 => vk::F11,
        88 => vk::F11 + 1,
        183..=194 => vk::F1 + 12 + (code - 183) as u16,
        71..=73 => vk::NUMPAD_0 + 7 + (code - 71) as u16,
        75..=77 => vk::NUMPAD_0 + 4 + (code - 75) as u16,
        79..=81 => vk::NUMPAD_0 + 1 + (code - 79) as u16,
        82 => vk::NUMPAD_0,
        102 => vk::HOME,
        103 => vk::UP,
        104 => vk::PAGE_UP,
        105 => vk::LEFT,
        106 => vk::RIGHT,
        108 => vk::DOWN,
        109 => vk::PAGE_DOWN,
        113 => vk::VOLUME_MUTE,
        114 => vk::VOLUME_DOWN,
        115 => vk::VOLUME_UP,
        125 => vk::LWIN,
        126 => vk::RWIN,
        // The menu key, and a remote's Menu.
        127 | 139 => vk::APPS,
        158 => vk::BROWSER_BACK,
        163 => vk::NEXT_TRACK,
        164 => vk::PLAY_PAUSE,
        165 => vk::PREV_TRACK,
        166 => vk::MEDIA_STOP,
        KEY_HOMEPAGE => vk::BROWSER_HOME,
        200 | 207 => vk::PLAY,
        217 => vk::BROWSER_SEARCH,
        _ => return letters.get(&code).copied(),
    };
    Some(key)
}

/// Whether a key, as X11 counts them, is a button to Tenfoot.
pub(crate) fn means_something(code: u8) -> bool {
    virtual_key(u32::from(code).saturating_sub(X_OFFSET), &BTreeMap::new()).is_some()
}

fn wait(fds: &[BorrowedFd<'_>], time: Duration) {
    let mut fds: Vec<PollFd<'_>> = fds.iter().map(|fd| PollFd::new(fd, PollFlags::IN)).collect();
    let time = Timespec { tv_sec: time.as_secs() as i64, tv_nsec: time.subsec_nanos().into() };
    // An interrupted wait only looks a little earlier.
    let _ = poll(&mut fds, Some(&time));
}

/// Whether the X server's list of keys down (one bit each) has this one.
fn is_down(keys: &[u8; 32], code: u32) -> bool {
    keys.get(code as usize / 8).is_some_and(|byte| byte >> (code % 8) & 1 == 1)
}

fn read_keys(x11: &RustConnection, letters: &BTreeMap<u32, u16>, tx: &Sender<RawEvent>, stop: &AtomicBool) {
    // The key pressed last, and when it is said again.
    let mut held: Option<(u16, Instant)> = None;
    // A held key is said again by the X server too: ours alone counts.
    let mut down_now = BTreeSet::new();
    while !stop.load(Ordering::Relaxed) {
        // A release can be lost (another program had the keyboard to itself,
        // the remote went away): without this the key would repeat forever.
        if !down_now.is_empty()
            && let Some(keys) = x11.query_keymap().ok().and_then(|asked| asked.reply().ok()).map(|reply| reply.keys)
        {
            for code in down_now.extract_if(.., |code| !is_down(&keys, *code)) {
                let Some(vk) = code.checked_sub(X_OFFSET).and_then(|c| virtual_key(c, letters)) else { continue };
                held = held.filter(|(h, _)| *h != vk);
                if tx.send(RawEvent::Key { vk, down: false }).is_err() {
                    return;
                }
            }
        }
        loop {
            let event = match x11.poll_for_event() {
                Ok(Some(event)) => event,
                Ok(None) => break,
                Err(e) => {
                    eprintln!("launcherd: no more remote or keyboard input: {e}");
                    return;
                }
            };
            let (code, down) = match event {
                Event::XinputRawKeyPress(e) => (e.detail, true),
                Event::XinputRawKeyRelease(e) => (e.detail, false),
                // Home went to us alone, so nobody else saw it. While that
                // lasts the X server gives us no raw events: end it at once,
                // or the button's release would never arrive.
                Event::KeyPress(_) => {
                    if let Ok(asked) = x11.ungrab_keyboard(x11rb::CURRENT_TIME) {
                        asked.ignore_error();
                    }
                    let _ = x11.flush();
                    continue;
                }
                _ => continue,
            };
            if !(if down { down_now.insert(code) } else { down_now.remove(&code) }) {
                continue;
            }
            let Some(vk) = code.checked_sub(X_OFFSET).and_then(|c| virtual_key(c, letters)) else { continue };
            if down {
                held = Some((vk, Instant::now() + REPEAT_FIRST));
            } else if held.is_some_and(|(h, _)| h == vk) {
                held = None;
            }
            if tx.send(RawEvent::Key { vk, down }).is_err() {
                return;
            }
        }
        if let Some((vk, at)) = held
            && Instant::now() >= at
        {
            held = Some((vk, Instant::now() + REPEAT_NEXT));
            if tx.send(RawEvent::Key { vk, down: true }).is_err() {
                return;
            }
        }
        let time = held.map_or(RESCAN, |(_, at)| at.saturating_duration_since(Instant::now()));
        wait(&[x11.stream().as_fd()], time);
    }
}

/// The modifiers down now, asked from the X server: a release may have gone
/// to the lock screen.
pub fn modifiers_down() -> u8 {
    let ask = || {
        let (x11, screen) = x11rb::connect(None).ok()?;
        let root = x11.setup().roots.get(screen)?.root;
        Some(x11.query_pointer(root).ok()?.reply().ok()?.mask)
    };
    let Some(mask) = ask() else { return 0 };
    let names = [
        (KeyButMask::CONTROL, map::CTRL),
        (KeyButMask::MOD1, map::ALT),
        (KeyButMask::SHIFT, map::SHIFT),
        (KeyButMask::MOD4, map::WIN),
    ];
    names.iter().filter(|(x, _)| mask.contains(*x)).fold(0, |all, (_, ours)| all | ours)
}

// ----- gamepads ----------------------------------------------------------------------

/// What each button and axis number of a joystick device means.
#[derive(Debug, Default, PartialEq, Eq)]
struct Layout {
    buttons: Vec<u16>,
    axes: Vec<u16>,
}

/// The set bits of a `capabilities` file: hexadecimal words, highest first.
fn set_bits(text: &str) -> Vec<u16> {
    let words = text.split_whitespace().rev().map(|w| usize::from_str_radix(w, 16).unwrap_or(0));
    let numbered = (0u16..).step_by(usize::BITS as usize).zip(words);
    numbered.flat_map(|(at, w)| (0..usize::BITS as u16).filter(move |b| w >> b & 1 == 1).map(move |b| at + b)).collect()
}

impl Layout {
    /// As the kernel numbers them: joystick and gamepad buttons first, then
    /// the others from `BTN_MISC`, and the axes in order. `None` for what is
    /// not a gamepad (no A button).
    fn new(keys: &str, axes: &str) -> Option<Layout> {
        const MISC: u16 = 0x100;
        const JOYSTICK: u16 = 0x120;
        const SOUTH: u16 = 0x130;
        let keys = set_bits(keys);
        let first = keys.iter().filter(|k| **k >= JOYSTICK);
        let buttons = first.chain(keys.iter().filter(|k| (MISC..JOYSTICK).contains(*k))).copied().collect();
        keys.contains(&SOUTH).then(|| Layout { buttons, axes: set_bits(axes) })
    }
}

/// `x_first`: Microsoft's controllers call their X button what the kernel
/// calls "north", all others mean the upper one by it.
fn pad_bit(code: u16, x_first: bool) -> u16 {
    match code {
        0x130 => bits::A,
        0x131 => bits::B,
        0x133 if x_first => bits::X,
        0x134 if x_first => bits::Y,
        0x133 => bits::Y,
        0x134 => bits::X,
        0x136 => bits::LB,
        0x137 => bits::RB,
        0x13a => bits::BACK,
        0x13b => bits::START,
        0x13c => bits::GUIDE,
        0x13d => bits::LS,
        0x13e => bits::RS,
        0x220 => bits::DPAD_UP,
        0x221 => bits::DPAD_DOWN,
        0x222 => bits::DPAD_LEFT,
        0x223 => bits::DPAD_RIGHT,
        _ => 0,
    }
}

struct Pad {
    file: File,
    path: PathBuf,
    layout: Layout,
    x_first: bool,
    state: PadState,
}

impl Pad {
    fn open(path: &Path) -> Option<Pad> {
        let about = Path::new("/sys/class/input").join(path.file_name()?).join("device");
        let read = |name: &str| std::fs::read_to_string(about.join(name)).unwrap_or_default();
        let layout = Layout::new(&read("capabilities/key"), &read("capabilities/abs"))?;
        let driver = std::fs::read_link(about.join("device/driver")).unwrap_or_default();
        let x_first = driver.ends_with("xpad") || read("id/vendor").trim() == "045e";
        use std::os::unix::fs::OpenOptionsExt;
        let flags = rustix::fs::OFlags::NONBLOCK.bits() as i32;
        let file = File::options().read(true).custom_flags(flags).open(path).ok()?;
        Some(Pad { file, path: path.to_path_buf(), layout, x_first, state: PadState::default() })
    }

    /// Reads what is waiting; false when the gamepad is gone.
    fn read(&mut self) -> bool {
        let mut event = [0u8; 8];
        loop {
            match self.file.read(&mut event) {
                Ok(8) => self.take(event),
                Ok(_) => return false,
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
                Err(e) => return e.kind() == std::io::ErrorKind::WouldBlock,
            }
        }
    }

    /// One `js_event`: time (4 bytes), value (2), type, number.
    fn take(&mut self, event: [u8; 8]) {
        const BUTTON: u8 = 1;
        const AXIS: u8 = 2;
        /// The state at the start is said the same way, with this on top.
        const INIT: u8 = 0x80;
        let value = i16::from_ne_bytes([event[4], event[5]]);
        let number = usize::from(event[7]);
        let mut hold = |bit: u16, down: bool| {
            if down {
                self.state.buttons |= bit;
            } else {
                self.state.buttons &= !bit;
            }
        };
        match event[6] & !INIT {
            BUTTON => {
                if let Some(code) = self.layout.buttons.get(number) {
                    hold(pad_bit(*code, self.x_first), value != 0);
                }
            }
            AXIS => match self.layout.axes.get(number) {
                Some(0x00) => self.state.lx = value,
                // Down is positive here, up in `PadState`.
                Some(0x01) => self.state.ly = value.saturating_neg(),
                Some(0x10) => {
                    hold(bits::DPAD_LEFT, value < 0);
                    hold(bits::DPAD_RIGHT, value > 0);
                }
                Some(0x11) => {
                    hold(bits::DPAD_UP, value < 0);
                    hold(bits::DPAD_DOWN, value > 0);
                }
                _ => {}
            },
            _ => {}
        }
    }
}

fn read_pads(folder: &Path, tx: &Sender<RawEvent>, stop: &AtomicBool) {
    let mut pads: [Option<Pad>; PAD_SLOTS] = std::array::from_fn(|_| None);
    let mut last_scan: Option<Instant> = None;
    while !stop.load(Ordering::Relaxed) {
        if last_scan.is_none_or(|t| t.elapsed() >= RESCAN) {
            last_scan = Some(Instant::now());
            for path in joysticks(folder) {
                if pads.iter().flatten().any(|p| p.path == path) {
                    continue;
                }
                if let Some(free) = pads.iter_mut().find(|p| p.is_none()) {
                    *free = Pad::open(&path);
                }
            }
        }
        for (slot, place) in (0u8..).zip(pads.iter_mut()) {
            let Some(pad) = place else { continue };
            let before = pad.state;
            let event = if !pad.read() {
                *place = None;
                RawEvent::PadGone { slot }
            } else if pad.state != before || !pad.state.is_idle() {
                RawEvent::Pad { slot, state: pad.state }
            } else {
                continue;
            };
            if tx.send(event).is_err() {
                return;
            }
        }
        let held = pads.iter().flatten().any(|p| !p.state.is_idle());
        if held {
            std::thread::sleep(POLL);
        } else {
            let fds: Vec<BorrowedFd<'_>> = pads.iter().flatten().map(|p| p.file.as_fd()).collect();
            wait(&fds, RESCAN);
        }
    }
}

fn joysticks(folder: &Path) -> Vec<PathBuf> {
    let Ok(files) = std::fs::read_dir(folder) else { return Vec::new() };
    let is_one = |p: &PathBuf| {
        let number = p.file_name().and_then(|n| n.to_str()).and_then(|n| n.strip_prefix("js"));
        number.is_some_and(|n| n.parse::<u8>().is_ok())
    };
    let mut found: Vec<PathBuf> = files.filter_map(Result::ok).map(|f| f.path()).filter(is_one).collect();
    found.sort();
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An Xbox 360 controller's capabilities, as the kernel writes them.
    const KEYS: &str = "7cdb000000000000 0 0 0 0";
    const AXES: &str = "3003f";

    fn pad(x_first: bool) -> Pad {
        Pad {
            file: File::open("/dev/null").unwrap(),
            path: PathBuf::new(),
            layout: Layout::new(KEYS, AXES).unwrap(),
            x_first,
            state: PadState::default(),
        }
    }

    fn event(kind: u8, number: u8, value: i16) -> [u8; 8] {
        let v = value.to_ne_bytes();
        [0, 0, 0, 0, v[0], v[1], kind, number]
    }

    #[test]
    fn numbers_follow_the_kernels_order() {
        let layout = Layout::new(KEYS, AXES).unwrap();
        assert_eq!(layout.buttons, [0x130, 0x131, 0x133, 0x134, 0x136, 0x137, 0x13a, 0x13b, 0x13c, 0x13d, 0x13e]);
        assert_eq!(layout.axes, [0, 1, 2, 3, 4, 5, 0x10, 0x11]);
        assert_eq!(Layout::new("", AXES), None, "not a gamepad");
    }

    #[test]
    fn buttons_sticks_and_the_cross() {
        let mut p = pad(true);
        p.take(event(0x81, 0, 0));
        assert_eq!(p.state, PadState::default());
        p.take(event(1, 0, 1));
        p.take(event(1, 2, 1));
        assert_eq!(p.state.buttons, bits::A | bits::X);
        p.take(event(1, 0, 0));
        p.take(event(2, 6, -32767));
        assert_eq!(p.state.buttons, bits::X | bits::DPAD_LEFT);
        p.take(event(2, 6, 0));
        p.take(event(2, 1, 32767));
        assert_eq!((p.state.buttons, p.state.ly), (bits::X, -32767));
        p.take(event(1, 99, 1));
        p.take(event(2, 99, 1));
        let mut other = pad(false);
        other.take(event(1, 2, 1));
        assert_eq!(other.state.buttons, bits::Y);
    }

    #[test]
    fn keys_by_number_and_letters_by_layout() {
        let letters = BTreeMap::from([(16, u16::from(b'A'))]);
        assert_eq!(virtual_key(KEY_HOMEPAGE, &letters), Some(vk::BROWSER_HOME));
        assert_eq!(virtual_key(59, &letters), Some(vk::F1));
        assert_eq!(virtual_key(16, &letters), Some(u16::from(b'A')));
        assert_eq!(virtual_key(500, &letters), None);
    }

    #[test]
    fn keys_down_are_read_from_the_servers_bits() {
        let mut keys = [0u8; 32];
        keys[14] = 0b0000_0100;
        assert!(is_down(&keys, 114));
        assert!(!is_down(&keys, 113));
        assert!(!is_down(&keys, 700), "beyond the list");
    }

    /// Starts and stops the real readers where there is a screen (the
    /// invisible test screen on a build PC).
    #[test]
    fn readers_start_and_stop() {
        if std::env::var_os("DISPLAY").is_none() {
            return;
        }
        let (tx, _rx) = std::sync::mpsc::channel();
        drop(InputReaders::start(tx, InputShared::default()).expect("raw keys"));
    }
}
