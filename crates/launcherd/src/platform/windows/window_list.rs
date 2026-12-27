//! `WindowSystem` for Windows: window enumeration, the foreground rules and the
//! rungs of the plan §4.3 return ladder (spike 0.5 is the starting point).
//! Launch-and-fullscreen agent.
//!
//! Window IDs are `HWND` values. Calls on other programs' windows use the
//! asynchronous forms (`ShowWindowAsync`, `PostMessageW`), so a hung app can
//! never hang the daemon.
#![allow(unsafe_code)] // Win32 calls on window handles; each block has a SAFETY comment.

use std::cell::RefCell;
use std::collections::BTreeMap;

use windows_sys::Win32::Foundation::{CloseHandle, HWND, LPARAM, RECT};
use windows_sys::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute};
use windows_sys::Win32::System::Threading::{
    AttachThreadInput, GetCurrentThreadId, OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
    QueryFullProcessImageNameW,
};
use windows_sys::Win32::UI::HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, SendInput,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AllowSetForegroundWindow, BringWindowToTop, EnumWindows, GWL_EXSTYLE, GetClassNameW, GetForegroundWindow,
    GetWindowLongW, GetWindowRect, GetWindowTextLengthW, GetWindowTextW, GetWindowThreadProcessId, IsIconic, IsWindow,
    IsWindowVisible, PostMessageW, SW_HIDE, SW_MINIMIZE, SW_RESTORE, SW_SHOW, SetForegroundWindow, ShowWindow,
    ShowWindowAsync, WM_CLOSE, WS_EX_APPWINDOW, WS_EX_TOOLWINDOW,
};

use crate::platform::WindowSystem;
use crate::watchdog::{Window, WindowId};

/// An unassigned virtual key (0x97). Tapping it makes this process the one
/// that "received the last input event", which lets it take the foreground
/// when no window holds it; no program or remote mapping reacts to it.
const UNASSIGNED_VK: u16 = 0x97;

/// The desktop and the taskbar: never listed, so never closed or minimized.
const SHELL_CLASSES: [&str; 5] =
    ["Shell_TrayWnd", "Shell_SecondaryTrayWnd", "Progman", "WorkerW", "NotifyIconOverflowWindow"];

pub(crate) fn hwnd(id: WindowId) -> HWND {
    id as usize as HWND
}

pub(crate) fn id_of(h: HWND) -> WindowId {
    h as usize as WindowId
}

pub(crate) fn window_pid(h: HWND) -> u32 {
    let mut pid = 0;
    // SAFETY: writes the process ID into `pid`; any handle value is accepted.
    unsafe { GetWindowThreadProcessId(h, &mut pid) };
    pid
}

pub(crate) fn window_alive(h: HWND) -> bool {
    // SAFETY: IsWindow accepts any value and only reports whether it is a window.
    unsafe { IsWindow(h) != 0 }
}

fn window_title(h: HWND) -> String {
    // SAFETY: the buffer is sized from GetWindowTextLengthW plus the terminator.
    unsafe {
        let len = GetWindowTextLengthW(h);
        if len <= 0 {
            return String::new();
        }
        let mut buf = vec![0u16; len as usize + 1];
        let got = GetWindowTextW(h, buf.as_mut_ptr(), buf.len() as i32);
        String::from_utf16_lossy(&buf[..got.max(0) as usize])
    }
}

fn window_class(h: HWND) -> String {
    let mut buf = [0u16; 128];
    // SAFETY: fixed buffer with its length passed.
    let got = unsafe { GetClassNameW(h, buf.as_mut_ptr(), buf.len() as i32) };
    String::from_utf16_lossy(&buf[..got.max(0) as usize])
}

fn cloaked(h: HWND) -> bool {
    let mut value: u32 = 0;
    // SAFETY: DWMWA_CLOAKED writes one u32 into `value`, whose size is passed.
    let hr = unsafe {
        DwmGetWindowAttribute(
            h,
            DWMWA_CLOAKED as u32,
            (&mut value as *mut u32).cast(),
            std::mem::size_of::<u32>() as u32,
        )
    };
    hr == 0 && value != 0
}

fn has_area(h: HWND) -> bool {
    let mut r = RECT { left: 0, top: 0, right: 0, bottom: 0 };
    // SAFETY: writes the rectangle into `r`.
    let ok = unsafe { GetWindowRect(h, &mut r) };
    ok != 0 && r.right > r.left && r.bottom > r.top
}

/// Lower-case executable name of a process, e.g. `msedge.exe`.
pub(crate) fn process_name(pid: u32) -> Option<String> {
    process_path(pid)?.rsplit('\\').next().map(str::to_string)
}

/// The whole path of a process's program, lower case.
pub(crate) fn process_path(pid: u32) -> Option<String> {
    // SAFETY: the process handle is opened, used for one query and closed here;
    // the buffer's length is passed and updated by Windows.
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if process.is_null() {
            return None;
        }
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, buf.as_mut_ptr(), &mut len);
        CloseHandle(process);
        if ok == 0 {
            return None;
        }
        Some(String::from_utf16_lossy(&buf[..len as usize]).to_lowercase())
    }
}

/// Every visible top-level window handle, front to back.
fn top_level() -> Vec<HWND> {
    unsafe extern "system" fn collect(h: HWND, lparam: LPARAM) -> windows_sys::core::BOOL {
        // SAFETY: lparam is the &mut Vec passed to EnumWindows below, alive for the whole call.
        unsafe {
            let list = &mut *(lparam as *mut Vec<HWND>);
            if IsWindowVisible(h) != 0 {
                list.push(h);
            }
        }
        1
    }
    let mut list: Vec<HWND> = Vec::new();
    // SAFETY: the callback only touches `list`, which outlives the call.
    unsafe { EnumWindows(Some(collect), &mut list as *mut Vec<HWND> as LPARAM) };
    list
}

/// Makes window rectangles physical pixels (call once at start-up).
pub fn init_dpi_awareness() {
    // SAFETY: no pointers; fails harmlessly when already set (for example by a manifest).
    unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
}

#[derive(Default)]
pub struct WinWindows {
    /// Process names by PID; refreshed when a PID disappears.
    names: RefCell<BTreeMap<u32, String>>,
    /// Laptop test mode: never send the key tap that takes the front (CONTRIBUTING.md: no synthetic input).
    pub no_synthetic_input: bool,
}

impl WinWindows {
    pub fn new() -> WinWindows {
        init_dpi_awareness();
        WinWindows::default()
    }

    fn name_of(&self, pid: u32) -> String {
        if let Some(n) = self.names.borrow().get(&pid) {
            return n.clone();
        }
        let name = process_name(pid).unwrap_or_default();
        self.names.borrow_mut().insert(pid, name.clone());
        name
    }

    /// Visible, uncloaked windows that are not tool windows, the desktop or the taskbar.
    fn listed(&self, h: HWND) -> bool {
        // SAFETY: reads the extended style of a handle from EnumWindows.
        let ex = unsafe { GetWindowLongW(h, GWL_EXSTYLE) } as u32;
        let tool = ex & WS_EX_TOOLWINDOW != 0 && ex & WS_EX_APPWINDOW == 0;
        !tool && !cloaked(h) && has_area(h) && !SHELL_CLASSES.contains(&window_class(h).as_str())
    }
}

impl WindowSystem for WinWindows {
    fn windows(&self) -> Vec<Window> {
        let handles: Vec<HWND> = top_level().into_iter().filter(|&h| self.listed(h)).collect();
        let list: Vec<Window> = handles
            .into_iter()
            .map(|h| {
                let pid = window_pid(h);
                Window { id: id_of(h), pid, process: self.name_of(pid), title: window_title(h) }
            })
            .collect();
        // PIDs are reused: forget names of processes that have no window now.
        let alive: std::collections::BTreeSet<u32> = list.iter().map(|w| w.pid).collect();
        self.names.borrow_mut().retain(|pid, _| alive.contains(pid));
        list
    }

    fn foreground(&self) -> Option<WindowId> {
        // SAFETY: no arguments.
        let h = unsafe { GetForegroundWindow() };
        (!h.is_null()).then(|| id_of(h))
    }

    fn raise(&mut self, id: WindowId) -> bool {
        let h = hwnd(id);
        if !window_alive(h) {
            return false;
        }
        // SAFETY: plain calls on a live window handle and thread IDs from Windows.
        // The input queues are attached only for the duration of the raise and
        // detached again before returning.
        unsafe {
            if IsIconic(h) != 0 {
                ShowWindow(h, SW_RESTORE);
            }
            AllowSetForegroundWindow(window_pid(h));
            if SetForegroundWindow(h) != 0 && GetForegroundWindow() == h {
                return true;
            }
            // The foreground rules refused (S28): attach to the foreground
            // window's input queue for a moment, which Windows allows.
            let front = GetForegroundWindow();
            let front_thread = if front.is_null() { 0 } else { GetWindowThreadProcessId(front, std::ptr::null_mut()) };
            let me = GetCurrentThreadId();
            let attached =
                may_attach(self.no_synthetic_input, front_thread, me) && AttachThreadInput(me, front_thread, 1) != 0;
            BringWindowToTop(h);
            SetForegroundWindow(h);
            if attached {
                AttachThreadInput(me, front_thread, 0);
            }
            if GetForegroundWindow() == h {
                return true;
            }
            // Only when no window holds the front (an app just closed): a key
            // press of our own earns the right to set it. Never while another
            // window is in front, which would receive the key (a Windows
            // Terminal crashed on it in the laptop test).
            if self.no_synthetic_input || !front.is_null() || !GetForegroundWindow().is_null() {
                return false;
            }
            tap_unassigned_key();
            SetForegroundWindow(h);
            GetForegroundWindow() == h
        }
    }

    fn minimize(&mut self, id: WindowId) {
        // SAFETY: asynchronous; harmless on a handle that is gone.
        unsafe { ShowWindowAsync(hwnd(id), SW_MINIMIZE) };
    }

    fn close(&mut self, id: WindowId) {
        // SAFETY: posting WM_CLOSE never blocks; fails harmlessly on a dead handle.
        unsafe { PostMessageW(hwnd(id), WM_CLOSE, 0, 0) };
    }

    fn set_visible(&mut self, id: WindowId, visible: bool) {
        // SAFETY: asynchronous; harmless on a handle that is gone.
        unsafe { ShowWindowAsync(hwnd(id), if visible { SW_SHOW } else { SW_HIDE }) };
    }
}

/// Whether `raise` may attach to the front window's input queue for a moment:
/// never in the laptop test (review 12 December, #8), where the front window
/// is a program Tenfoot did not start (and a hung one would hang the daemon),
/// and never to no thread or to our own.
fn may_attach(no_synthetic_input: bool, front_thread: u32, me: u32) -> bool {
    !no_synthetic_input && front_thread != 0 && front_thread != me
}

/// Sends one press and release of [`UNASSIGNED_VK`].
fn tap_unassigned_key() {
    let key = |flags| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: UNASSIGNED_VK, wScan: 0, dwFlags: flags, time: 0, dwExtraInfo: 0 } },
    };
    let inputs = [key(0), key(KEYEVENTF_KEYUP)];
    // SAFETY: a live array of two INPUT structs with their size passed.
    unsafe { SendInput(inputs.len() as u32, inputs.as_ptr(), std::mem::size_of::<INPUT>() as i32) };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_laptop_test_never_attaches_to_another_programs_input() {
        assert!(may_attach(false, 7, 3), "another thread in front: attach");
        assert!(!may_attach(true, 7, 3), "laptop test: never");
        assert!(!may_attach(false, 0, 3), "no window in front");
        assert!(!may_attach(false, 3, 3), "our own thread");
    }
}
