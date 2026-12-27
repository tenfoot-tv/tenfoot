//! The Linux parts (windows through X11, processes) as one `Desktop`, with the
//! same laptop-test gate as on Windows (CONTRIBUTING.md, safety on a shared PC).

use std::collections::BTreeSet;
use std::path::Path;

use super::processes::LinuxProcesses;
use super::x11::X11;
use crate::platform::{AppProcesses, FullscreenControl, Rect, WindowSystem};
use crate::supervisor::{NO_SYNTHETIC_INPUT, touch_allowed};
use crate::watchdog::{Window, WindowId};

const NOT_OURS: &str = "laptop test: not a window Tenfoot started";

pub struct LinuxDesktop {
    pub x11: X11,
    pub processes: LinuxProcesses,
    /// `TV_LAUNCHER_LAPTOP_TEST`: only windows of programs the daemon started
    /// are changed, and no key press is ever sent.
    pub laptop_test: bool,
}

impl LinuxDesktop {
    fn may_touch(&self, id: WindowId, action: &str) -> bool {
        if !self.laptop_test {
            return true;
        }
        let pid = self.x11.windows().iter().find(|w| w.id == id).map(|w| w.pid);
        let ours: BTreeSet<u32> = self.processes.running().iter().flat_map(|app| self.processes.pids(app)).collect();
        let allowed = touch_allowed(true, pid, &ours);
        if !allowed {
            eprintln!("launcherd: laptop test mode: did NOT {action} window {id:#x} (process {pid:?})");
        }
        allowed
    }
}

impl WindowSystem for LinuxDesktop {
    fn power(&mut self, action: launcher_core::protocol::PowerAction) -> Result<(), String> {
        crate::platform::power::request(action, self.laptop_test)
    }
    fn screen_off(&mut self) -> Result<(), String> {
        if self.laptop_test {
            eprintln!("Laptop test: screen off");
            return Ok(());
        }
        self.x11.screen_off()
    }
    fn woke(&self) -> bool {
        super::wake::take()
    }
    fn windows(&self) -> Vec<Window> {
        self.x11.windows()
    }
    fn foreground(&self) -> Option<WindowId> {
        self.x11.foreground()
    }
    fn raise(&mut self, id: WindowId) -> bool {
        self.may_touch(id, "raise") && self.x11.raise(id)
    }
    fn minimize(&mut self, id: WindowId) {
        if self.may_touch(id, "minimize") {
            self.x11.minimize(id);
        }
    }
    fn close(&mut self, id: WindowId) {
        if self.may_touch(id, "close") {
            self.x11.close(id);
        }
    }
    /// A window hidden outright would leave the window manager's list, and
    /// with it the daemon's: minimized is what "hidden" means here.
    fn set_visible(&mut self, id: WindowId, visible: bool) {
        if visible {
            self.raise(id);
        } else {
            self.minimize(id);
        }
    }
}

impl FullscreenControl for LinuxDesktop {
    fn tv_monitor(&self) -> Rect {
        self.x11.tv_monitor()
    }
    fn window_rect(&self, id: WindowId) -> Option<Rect> {
        self.x11.window_rect(id)
    }
    fn is_fullscreen(&self, id: WindowId) -> bool {
        self.x11.is_fullscreen(id)
    }
    fn make_borderless_fullscreen(&mut self, id: WindowId, monitor: Rect) -> Result<(), String> {
        if !self.may_touch(id, "resize") {
            return Err(NOT_OURS.into());
        }
        self.x11.make_fullscreen(id, monitor)
    }
    fn maximise(&mut self, id: WindowId) -> Result<(), String> {
        if !self.may_touch(id, "maximise") {
            return Err(NOT_OURS.into());
        }
        self.x11.maximise(id)
    }
    fn send_f11(&mut self, id: WindowId) -> Result<(), String> {
        if self.laptop_test {
            return Err(NO_SYNTHETIC_INPUT.into());
        }
        self.x11.raise(id);
        self.x11.send_f11(id)
    }
    /// Tenfoot's own session has no taskbar, and a full-screen window covers
    /// the panels of any other desktop by itself.
    fn set_taskbar_hidden(&mut self, _hidden: bool) {}
}

impl AppProcesses for LinuxDesktop {
    fn spawn(&mut self, app: &str, program: &Path, args: &[String], working_dir: Option<&Path>) -> Result<u32, String> {
        self.processes.spawn(app, program, args, working_dir)
    }
    fn start_game(&mut self, app: &str, address: &str, folder: &Path) -> Result<(), String> {
        self.processes.start_game(app, address, folder)
    }
    fn forget_game(&mut self, app: &str) {
        self.processes.forget_game(app);
    }
    fn pids(&self, app: &str) -> BTreeSet<u32> {
        self.processes.pids(app)
    }
    fn exit_code(&self, app: &str) -> Option<i32> {
        self.processes.exit_code(app)
    }
    fn kill_tree(&mut self, app: &str) {
        self.processes.kill_tree(app);
    }
    fn running(&self) -> Vec<String> {
        self.processes.running()
    }
}
