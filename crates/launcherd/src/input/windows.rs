//! The Windows input readers, kept thin: they only turn what Windows reports
//! into [`RawEvent`]s; the meaning is decided by `InputRouter`.
//!
//! - Keyboards and remotes through Raw Input with `RIDEV_INPUTSINK`, so input
//!   arrives while another program is in front (plan §4.6, S25). Nothing is
//!   blocked: the app in front still gets every key.
//! - Gamepads through XInput polling, which needs no focused window. XInput is
//!   loaded at run time, so a Windows without it still starts the daemon.
//! - A low-level keyboard hook, installed while the kiosk lock is on or the
//!   Windows key is kept from Explorer at home (`kiosk.rs` decides each key;
//!   the daemon turns the latter on unless `TV_LAUNCHER_LAPTOP_TEST` is set).
//!
//! This is a Windows platform module: unsafe code is allowed here only, each
//! block with a `SAFETY` comment (CONTRIBUTING.md rule 9).
#![allow(unsafe_code)]

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Sender, channel};
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{HANDLE, HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress, LoadLibraryW};
use windows_sys::Win32::System::Threading::GetCurrentThreadId;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
use windows_sys::Win32::UI::Input::{
    GetRawInputData, GetRawInputDeviceInfoW, HRAWINPUT, RAWINPUT, RAWINPUTDEVICE, RAWINPUTHEADER, RID_DEVICE_INFO,
    RID_INPUT, RIDEV_INPUTSINK, RIDI_DEVICEINFO, RIM_TYPEHID, RIM_TYPEKEYBOARD, RegisterRawInputDevices,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, CreateWindowExW, DefWindowProcW, DispatchMessageW, GetMessageW, HC_ACTION, HHOOK, HWND_MESSAGE,
    KBDLLHOOKSTRUCT, LLKHF_ALTDOWN, LLKHF_INJECTED, MSG, PostThreadMessageW, RegisterClassW, SetWindowsHookExW,
    UnhookWindowsHookEx, WH_KEYBOARD_LL, WM_APP, WM_INPUT, WM_KEYDOWN, WM_QUIT, WM_SYSKEYDOWN, WNDCLASSW,
};

use super::gamepad::PadState;
use super::kiosk::{HookKey, HookMode, HookState, Verdict, decide};
use super::map::{PAGE_CONSUMER, PAGE_MCE, vk};
use super::{Context, InputShared, PAD_SLOTS, RawEvent, hid_report_events};

/// Posted to the reader thread: wParam bit 0 = the kiosk lock, bit 1 = the
/// Windows key kept from Explorer at home.
const WM_KIOSK: u32 = WM_APP + 1;
const HOOK_KIOSK_LOCK: usize = 1;
const HOOK_HOME_KEYS: usize = 2;
const RI_KEY_BREAK: u16 = 1;
/// Raw Input's placeholder for the extra half of an escaped key sequence.
const VK_FAKE: u16 = 0xFF;
const POLL: Duration = Duration::from_millis(16);
/// Empty XInput slots are slow to ask, so they are asked only this often.
const RESCAN: Duration = Duration::from_secs(1);
const ERROR_SUCCESS: u32 = 0;

thread_local! {
    static SINK: RefCell<Option<Sender<RawEvent>>> = const { RefCell::new(None) };
    static DEVICE_PAGES: RefCell<HashMap<usize, u16>> = RefCell::new(HashMap::new());
    /// The usages each remote's last report held, by device and page.
    static HID_HELD: RefCell<HashMap<(usize, u16), Vec<u16>>> = RefCell::new(HashMap::new());
    static HOOK: Cell<HHOOK> = const { Cell::new(std::ptr::null_mut()) };
    /// Who is in front (the run loop keeps it up to date), for the hook.
    static SHARED: RefCell<Option<InputShared>> = const { RefCell::new(None) };
    static HOOK_MODE: Cell<HookMode> = const { Cell::new(HookMode { kiosk_lock: false, home_keys: false, at_home: false }) };
    static HOOK_STATE: Cell<HookState> = Cell::new(HookState::default());
}

/// The running readers. Dropping it stops them.
pub struct InputReaders {
    raw_thread: u32,
    stop: Arc<AtomicBool>,
    gamepads: bool,
}

impl InputReaders {
    /// Starts the readers. No hook is installed until [`InputReaders::set_hook`].
    pub fn start(tx: Sender<RawEvent>, shared: InputShared) -> Result<InputReaders, String> {
        let (ready_tx, ready_rx) = channel();
        let raw_tx = tx.clone();
        std::thread::Builder::new()
            .name("input-raw".into())
            .spawn(move || {
                SHARED.with(|s| *s.borrow_mut() = Some(shared));
                let result = setup_raw_input(raw_tx);
                let ok = result.is_ok();
                // SAFETY: no arguments; returns this thread's ID.
                let _ = ready_tx.send(result.map(|()| unsafe { GetCurrentThreadId() }));
                if ok {
                    message_loop();
                }
            })
            .map_err(|e| format!("could not start the input thread: {e}"))?;
        let raw_thread = ready_rx.recv().map_err(|_| "the input thread ended".to_string())??;

        let stop = Arc::new(AtomicBool::new(false));
        let gamepads = match XInput::load() {
            Some(xinput) => {
                let stop = stop.clone();
                std::thread::Builder::new()
                    .name("input-pads".into())
                    .spawn(move || poll_pads(xinput, tx, stop))
                    .map_err(|e| format!("could not start the gamepad thread: {e}"))?;
                true
            }
            None => false,
        };
        Ok(InputReaders { raw_thread, stop, gamepads })
    }

    /// False when this Windows has no XInput (`MISSING: XInput`).
    pub fn gamepads_readable(&self) -> bool {
        self.gamepads
    }

    /// `config.kioskLock`, and whether the Windows key is kept from Explorer
    /// while the launcher is in front. The hook is installed while either is
    /// on. May change at any time.
    pub fn set_hook(&self, kiosk_lock: bool, home_keys: bool) {
        let flags = (if kiosk_lock { HOOK_KIOSK_LOCK } else { 0 }) | (if home_keys { HOOK_HOME_KEYS } else { 0 });
        // SAFETY: posts a plain message to our own reader thread, which handles it.
        unsafe { PostThreadMessageW(self.raw_thread, WM_KIOSK, flags, 0) };
    }
}

impl Drop for InputReaders {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        // SAFETY: as above; WM_QUIT ends the reader thread's message loop.
        unsafe { PostThreadMessageW(self.raw_thread, WM_QUIT, 0, 0) };
    }
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn setup_raw_input(tx: Sender<RawEvent>) -> Result<(), String> {
    SINK.with(|s| *s.borrow_mut() = Some(tx));
    let class = wide("TvLauncherInputSink");
    // SAFETY: the class name buffer outlives both calls; the window procedure
    // is a plain `extern "system"` function; a message-only window has no parent.
    let hwnd = unsafe {
        let instance = GetModuleHandleW(std::ptr::null());
        let wc = WNDCLASSW {
            style: 0,
            lpfnWndProc: Some(sink_proc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: instance,
            hIcon: std::ptr::null_mut(),
            hCursor: std::ptr::null_mut(),
            hbrBackground: std::ptr::null_mut(),
            lpszMenuName: std::ptr::null(),
            lpszClassName: class.as_ptr(),
        };
        RegisterClassW(&wc);
        CreateWindowExW(
            0,
            class.as_ptr(),
            class.as_ptr(),
            0,
            0,
            0,
            0,
            0,
            HWND_MESSAGE,
            std::ptr::null_mut(),
            instance,
            std::ptr::null(),
        )
    };
    if hwnd.is_null() {
        return Err("could not create the hidden input window".into());
    }
    // Keyboards; consumer control (remotes); the Media Center remote's vendor page.
    let devices: Vec<RAWINPUTDEVICE> = [(0x01, 0x06), (PAGE_CONSUMER, 0x01), (PAGE_MCE, 0x88)]
        .into_iter()
        .map(|(page, usage)| RAWINPUTDEVICE {
            usUsagePage: page,
            usUsage: usage,
            dwFlags: RIDEV_INPUTSINK,
            hwndTarget: hwnd,
        })
        .collect();
    // SAFETY: a slice of plain structs with its exact length and element size.
    let ok =
        unsafe { RegisterRawInputDevices(devices.as_ptr(), devices.len() as u32, size_of::<RAWINPUTDEVICE>() as u32) };
    if ok == 0 {
        return Err("could not register for keyboard and remote input".into());
    }
    Ok(())
}

fn message_loop() {
    // SAFETY: MSG is plain data filled by GetMessageW; this thread owns its queue.
    unsafe {
        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
            if msg.hwnd.is_null() && msg.message == WM_KIOSK {
                let mode = HookMode {
                    kiosk_lock: msg.wParam & HOOK_KIOSK_LOCK != 0,
                    home_keys: msg.wParam & HOOK_HOME_KEYS != 0,
                    at_home: false,
                };
                HOOK_MODE.with(|m| m.set(mode));
                set_hook(mode.needs_hook());
            } else {
                DispatchMessageW(&msg);
            }
        }
    }
    set_hook(false);
}

fn set_hook(on: bool) {
    HOOK.with(|hook| {
        let current = hook.get();
        if on && current.is_null() {
            // SAFETY: a global low-level hook needs our module handle and a
            // plain `extern "system"` procedure; this thread runs a message loop.
            let h =
                unsafe { SetWindowsHookExW(WH_KEYBOARD_LL, Some(kiosk_proc), GetModuleHandleW(std::ptr::null()), 0) };
            hook.set(h);
        } else if !on && !current.is_null() {
            // SAFETY: the handle came from SetWindowsHookExW on this thread.
            unsafe { UnhookWindowsHookEx(current) };
            hook.set(std::ptr::null_mut());
        }
    });
}

/// The modifiers Windows reports down now (`map::CTRL` and the others), read
/// only: the router checks its own after a quiet keyboard, when a release may
/// have gone to the secure desktop (review of 11 December).
pub fn modifiers_down() -> u8 {
    let down = |code: u16| {
        // SAFETY: a plain call reading the asynchronous key state; no pointers.
        unsafe { GetAsyncKeyState(i32::from(code)) < 0 }
    };
    let mut mods = 0;
    for (code, bit) in [
        (vk::CONTROL, super::map::CTRL),
        (vk::ALT, super::map::ALT),
        (vk::SHIFT, super::map::SHIFT),
        (vk::LWIN, super::map::WIN),
        (vk::RWIN, super::map::WIN),
    ] {
        if down(code) {
            mods |= bit;
        }
    }
    mods
}

unsafe extern "system" fn kiosk_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        // SAFETY: for WH_KEYBOARD_LL with HC_ACTION, lParam points to a KBDLLHOOKSTRUCT.
        let kb = unsafe { &*(lparam as *const KBDLLHOOKSTRUCT) };
        // SAFETY: plain calls reading the asynchronous key state.
        let (ctrl, shift) =
            unsafe { (GetAsyncKeyState(i32::from(vk::CONTROL)) < 0, GetAsyncKeyState(i32::from(vk::SHIFT)) < 0) };
        let key = HookKey {
            vk: kb.vkCode as u16,
            alt: kb.flags & LLKHF_ALTDOWN != 0,
            ctrl,
            shift,
            injected: kb.flags & LLKHF_INJECTED != 0,
        };
        let down = matches!(wparam as u32, WM_KEYDOWN | WM_SYSKEYDOWN);
        let at_home = SHARED.with(|s| s.borrow().as_ref().is_some_and(|s| s.context() == Context::Home));
        let mode = HookMode { at_home, ..HOOK_MODE.with(Cell::get) };
        let mut state = HOOK_STATE.with(Cell::get);
        let verdict = decide(key, down, mode, &mut state);
        HOOK_STATE.with(|s| s.set(state));
        match verdict {
            Verdict::Pass => {}
            Verdict::Swallow => return 1,
            Verdict::Forward => {
                // Raw Input never sees a key the hook swallowed: the router gets it from here.
                SINK.with(|s| {
                    if let Some(tx) = s.borrow().as_ref() {
                        let _ = tx.send(RawEvent::Key { vk: key.vk, down });
                    }
                });
                return 1;
            }
        }
    }
    // SAFETY: passes on what Windows gave us.
    unsafe { CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam) }
}

unsafe extern "system" fn sink_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if msg == WM_INPUT {
        for event in read_raw_input(lparam as HRAWINPUT) {
            SINK.with(|s| {
                if let Some(tx) = s.borrow().as_ref() {
                    let _ = tx.send(event);
                }
            });
        }
    }
    // SAFETY: forwards the arguments Windows gave us (DefWindowProc must see WM_INPUT to clean up).
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

fn read_raw_input(handle: HRAWINPUT) -> Vec<RawEvent> {
    let header_size = size_of::<RAWINPUTHEADER>() as u32;
    let mut size = 0u32;
    // SAFETY: the first call asks for the size only; the second fills a buffer of
    // exactly that size, aligned for RAWINPUT by using u64 elements. The HID
    // bytes are read within dwSizeHid * dwCount, which Windows sized the data for.
    unsafe {
        GetRawInputData(handle, RID_INPUT, std::ptr::null_mut(), &mut size, header_size);
        if size == 0 {
            return Vec::new();
        }
        let mut buffer = vec![0u64; (size as usize).div_ceil(8)];
        let got = GetRawInputData(handle, RID_INPUT, buffer.as_mut_ptr().cast(), &mut size, header_size);
        if got == u32::MAX || got == 0 {
            return Vec::new();
        }
        let raw = &*(buffer.as_ptr() as *const RAWINPUT);
        if raw.header.dwType == RIM_TYPEKEYBOARD {
            let kb = raw.data.keyboard;
            if kb.VKey == VK_FAKE {
                return Vec::new();
            }
            return vec![RawEvent::Key { vk: kb.VKey, down: kb.Flags & RI_KEY_BREAK == 0 }];
        }
        if raw.header.dwType != RIM_TYPEHID {
            return Vec::new();
        }
        let hid = &raw.data.hid;
        let report_size = hid.dwSizeHid as usize;
        let total = report_size * hid.dwCount as usize;
        let available = (size as usize).saturating_sub(std::mem::offset_of!(RAWINPUT, data) + 8);
        if report_size == 0 || total > available {
            return Vec::new();
        }
        let bytes = std::slice::from_raw_parts(hid.bRawData.as_ptr(), total);
        let page = device_page(raw.header.hDevice);
        let device = raw.header.hDevice as usize;
        HID_HELD.with(|held| {
            let mut held = held.borrow_mut();
            let held = held.entry((device, page)).or_default();
            bytes.chunks_exact(report_size).flat_map(|report| hid_report_events(page, report, held)).collect()
        })
    }
}

/// The usage page of a HID device, asked once per device.
fn device_page(device: HANDLE) -> u16 {
    DEVICE_PAGES.with(|pages| {
        *pages.borrow_mut().entry(device as usize).or_insert_with(|| {
            // SAFETY: RID_DEVICE_INFO is plain data with cbSize set, as the call requires.
            unsafe {
                let mut info: RID_DEVICE_INFO = std::mem::zeroed();
                info.cbSize = size_of::<RID_DEVICE_INFO>() as u32;
                let mut size = info.cbSize;
                let got = GetRawInputDeviceInfoW(
                    device,
                    RIDI_DEVICEINFO,
                    (&mut info as *mut RID_DEVICE_INFO).cast(),
                    &mut size,
                );
                if got == u32::MAX || info.dwType != RIM_TYPEHID { 0 } else { info.Anonymous.hid.usUsagePage }
            }
        })
    })
}

/// `XINPUT_STATE`, declared here so the daemon has no load-time XInput import.
#[repr(C)]
#[derive(Default)]
struct XInputState {
    packet: u32,
    buttons: u16,
    left_trigger: u8,
    right_trigger: u8,
    lx: i16,
    ly: i16,
    rx: i16,
    ry: i16,
}

type GetState = unsafe extern "system" fn(u32, *mut XInputState) -> u32;

struct XInput {
    get_state: GetState,
}

impl XInput {
    /// `XInputGetStateEx` (ordinal 100, also reports Guide) where it exists,
    /// `XInputGetState` otherwise.
    fn load() -> Option<XInput> {
        for dll in ["xinput1_4.dll", "xinput1_3.dll", "xinput9_1_0.dll"] {
            let name = wide(dll);
            // SAFETY: loads a system DLL by name; the handle is kept for the
            // process's lifetime. Ordinal 100 and XInputGetState both have the
            // XInputGetState signature, so the transmute matches the export.
            unsafe {
                let module = LoadLibraryW(name.as_ptr());
                if module.is_null() {
                    continue;
                }
                let ex = GetProcAddress(module, 100usize as *const u8);
                let proc = ex.or_else(|| GetProcAddress(module, c"XInputGetState".as_ptr().cast()));
                if let Some(proc) = proc {
                    return Some(XInput {
                        get_state: std::mem::transmute::<unsafe extern "system" fn() -> isize, GetState>(proc),
                    });
                }
            }
        }
        None
    }

    fn state(&self, slot: u32) -> Option<PadState> {
        let mut s = XInputState::default();
        // SAFETY: the function pointer came from XInput and fills a struct of the documented layout.
        let status = unsafe { (self.get_state)(slot, &mut s) };
        (status == ERROR_SUCCESS).then_some(PadState { buttons: s.buttons, lx: s.lx, ly: s.ly })
    }
}

fn poll_pads(xinput: XInput, tx: Sender<RawEvent>, stop: Arc<AtomicBool>) {
    let mut last: [Option<PadState>; PAD_SLOTS] = [None; PAD_SLOTS];
    let mut last_scan: Option<Instant> = None;
    while !stop.load(Ordering::Relaxed) {
        let rescan = last_scan.is_none_or(|t| t.elapsed() >= RESCAN);
        if rescan {
            last_scan = Some(Instant::now());
        }
        for (slot, previous) in last.iter_mut().enumerate() {
            if previous.is_none() && !rescan {
                continue;
            }
            let now = xinput.state(slot as u32);
            let event = match (now, *previous) {
                (Some(s), p) if p != Some(s) || !s.is_idle() => Some(RawEvent::Pad { slot: slot as u8, state: s }),
                (None, Some(_)) => Some(RawEvent::PadGone { slot: slot as u8 }),
                _ => None,
            };
            *previous = now;
            if let Some(event) = event
                && tx.send(event).is_err()
            {
                return;
            }
        }
        std::thread::sleep(POLL);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Starts and stops the real readers on this computer (no kiosk hook).
    #[test]
    fn readers_start_and_stop() {
        let (tx, _rx) = channel();
        let readers = InputReaders::start(tx, InputShared::default()).expect("raw input registers");
        drop(readers);
    }
}
