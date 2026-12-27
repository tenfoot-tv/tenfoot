//! The three Windows platform parts (window list, fullscreen, processes) as
//! one `Desktop`, with the laptop-test gate (CONTRIBUTING.md, safety on the build
//! laptop). Moved out of `supervisor.rs` unchanged (code-quality review,
//! 12 December 2026).

use std::collections::BTreeSet;
use std::path::Path;

use crate::platform::{AppProcesses, FullscreenControl, WindowSystem};
use crate::supervisor::{NO_SYNTHETIC_INPUT, touch_allowed};
use crate::watchdog::{self, WindowId};

/// The three Windows platform parts as one `Desktop`.
pub struct WinDesktop {
    pub windows: crate::platform::windows::window_list::WinWindows,
    pub fullscreen: crate::platform::windows::fullscreen::WinFullscreen,
    pub processes: crate::platform::windows::processes::WinProcesses,
    /// `TV_LAUNCHER_LAPTOP_TEST`: for running the real daemon on a working PC. Windows of programs the
    /// daemon did not start are never raised, resized, shown, hidden, minimized or closed, no key press
    /// is ever sent (no F11, no key tap to take the front), and the taskbar is never hidden.
    pub laptop_test: bool,
}

impl WinDesktop {
    /// In laptop test mode, whether `id` belongs to a process tree the daemon started (apps or the UI).
    fn may_touch(&self, id: WindowId, action: &str) -> bool {
        if !self.laptop_test {
            return true;
        }
        let pid = self.windows.windows().iter().find(|w| w.id == id).map(|w| w.pid);
        let ours: BTreeSet<u32> = self.processes.running().iter().flat_map(|app| self.processes.pids(app)).collect();
        let ours = touch_allowed(true, pid, &ours);
        if !ours {
            let pid = pid.map_or_else(|| "unknown".to_owned(), |p| p.to_string());
            eprintln!(
                "launcherd: laptop test mode: did NOT {action} window {id:?} (process {pid}); the next line only says what would happen"
            );
        }
        ours
    }
}

impl WindowSystem for WinDesktop {
    fn power(&mut self, action: launcher_core::protocol::PowerAction) -> Result<(), String> {
        crate::platform::power::request(action, self.laptop_test)
    }

    #[allow(unsafe_code)] // Monitor power broadcast only.
    fn screen_off(&mut self) -> Result<(), String> {
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            HWND_BROADCAST, PostMessageW, SC_MONITORPOWER, WM_SYSCOMMAND,
        };
        if self.laptop_test || std::env::var_os("TV_LAUNCHER_LAPTOP_TEST").is_some() {
            eprintln!("Laptop test: screen off");
            return Ok(());
        }
        // SAFETY: a documented broadcast handle and integer-only monitor power request.
        if unsafe { PostMessageW(HWND_BROADCAST, WM_SYSCOMMAND, SC_MONITORPOWER as usize, 2) } == 0 {
            return Err(std::io::Error::last_os_error().to_string());
        }
        Ok(())
    }

    fn woke(&self) -> bool {
        !self.laptop_test && super::wake::take()
    }
    fn windows(&self) -> Vec<watchdog::Window> {
        self.windows.windows()
    }
    fn foreground(&self) -> Option<WindowId> {
        self.windows.foreground()
    }
    fn raise(&mut self, id: WindowId) -> bool {
        self.may_touch(id, "raise") && self.windows.raise(id)
    }
    fn minimize(&mut self, id: WindowId) {
        if self.may_touch(id, "minimize") {
            self.windows.minimize(id)
        }
    }
    fn close(&mut self, id: WindowId) {
        if self.may_touch(id, "close") {
            self.windows.close(id)
        }
    }
    fn set_visible(&mut self, id: WindowId, visible: bool) {
        if self.may_touch(id, if visible { "show" } else { "hide" }) {
            self.windows.set_visible(id, visible)
        }
    }
}

impl FullscreenControl for WinDesktop {
    fn tv_monitor(&self) -> crate::platform::Rect {
        self.fullscreen.tv_monitor()
    }
    fn window_rect(&self, id: WindowId) -> Option<crate::platform::Rect> {
        self.fullscreen.window_rect(id)
    }
    fn is_fullscreen(&self, id: WindowId) -> bool {
        self.fullscreen.is_fullscreen(id)
    }
    fn make_borderless_fullscreen(&mut self, id: WindowId, monitor: crate::platform::Rect) -> Result<(), String> {
        if !self.may_touch(id, "resize") {
            return Err("laptop test: not a window Tenfoot started".into());
        }
        self.fullscreen.make_borderless_fullscreen(id, monitor)
    }
    fn maximise(&mut self, id: WindowId) -> Result<(), String> {
        if !self.may_touch(id, "maximise") {
            return Err("laptop test: not a window Tenfoot started".into());
        }
        self.fullscreen.maximise(id)
    }
    fn send_f11(&mut self, id: WindowId) -> Result<(), String> {
        if self.laptop_test {
            return Err(NO_SYNTHETIC_INPUT.into());
        }
        // F11 goes to the foreground window: bring it there first.
        self.windows.raise(id);
        self.fullscreen.send_f11(id)
    }
    fn set_taskbar_hidden(&mut self, hidden: bool) {
        if !self.laptop_test {
            self.fullscreen.set_taskbar_hidden(hidden)
        }
    }
}

impl AppProcesses for WinDesktop {
    fn spawn(&mut self, app: &str, program: &Path, args: &[String], working_dir: Option<&Path>) -> Result<u32, String> {
        self.processes.spawn(app, program, args, working_dir)
    }
    fn start_game(&mut self, app: &str, address: &str, folder: &Path) -> Result<(), String> {
        self.processes.start_game(app, address, folder)
    }
    fn forget_game(&mut self, app: &str) {
        self.processes.forget_game(app)
    }
    fn pids(&self, app: &str) -> BTreeSet<u32> {
        self.processes.pids(app)
    }
    fn exit_code(&self, app: &str) -> Option<i32> {
        self.processes.exit_code(app)
    }
    fn kill_tree(&mut self, app: &str) {
        self.processes.kill_tree(app)
    }
    fn running(&self) -> Vec<String> {
        self.processes.running()
    }
}
