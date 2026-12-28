//! Windows on Linux, through X11 and the window manager's own rules (EWMH):
//! the list and its order, who is in front, raise, minimize, close, full
//! screen, the TV's place and size, and the screen's power. Works with any
//! EWMH window manager; Tenfoot's own session uses Openbox.
//!
//! Every call is a request to the X server, which answers for it: a program
//! that hangs cannot hang the daemon. No unsafe code (`x11rb`).

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use x11rb::connection::Connection;
use x11rb::protocol::dpms::{ConnectionExt as _, DPMSMode};
use x11rb::protocol::randr::ConnectionExt as _;
use x11rb::protocol::res::{ClientIdMask, ClientIdSpec, ConnectionExt as _};
use x11rb::protocol::xproto::{
    Atom, AtomEnum, ClientMessageEvent, ConfigureWindowAux, ConnectionExt as _, EventMask, KEY_PRESS_EVENT,
    KEY_RELEASE_EVENT, Window as XWindow,
};
use x11rb::protocol::xtest::ConnectionExt as _;
use x11rb::rust_connection::RustConnection;

use crate::platform::Rect;
use crate::watchdog::{Window, WindowId};

x11rb::atom_manager! {
    Atoms: AtomsCookie {
        _NET_ACTIVE_WINDOW,
        _NET_CLIENT_LIST,
        _NET_CLIENT_LIST_STACKING,
        _NET_CLOSE_WINDOW,
        _NET_SUPPORTING_WM_CHECK,
        _NET_WM_NAME,
        _NET_WM_PID,
        _NET_WM_STATE,
        _NET_WM_STATE_FULLSCREEN,
        _NET_WM_STATE_MAXIMIZED_HORZ,
        _NET_WM_STATE_MAXIMIZED_VERT,
        _NET_WM_WINDOW_TYPE,
        _NET_WM_WINDOW_TYPE_DESKTOP,
        _NET_WM_WINDOW_TYPE_DOCK,
        _NET_WM_WINDOW_TYPE_NOTIFICATION,
        WM_CHANGE_STATE,
        UTF8_STRING,
    }
}

/// EWMH: the request comes from the person (a pager), so the window manager
/// does not hold it back as focus stealing.
const FROM_THE_PERSON: u32 = 2;
const STATE_REMOVE: u32 = 0;
const STATE_ADD: u32 = 1;
/// ICCCM's IconicState.
const ICONIC: u32 = 3;
/// How long a window manager gets to bring a window to the front.
const RAISE_WAIT: Duration = Duration::from_millis(250);
/// How long the window manager gets to make a window fill the screen.
const FULLSCREEN_WAIT: Duration = Duration::from_millis(400);
const XK_F11: u32 = 0xffc8;

pub struct X11 {
    pub(super) conn: RustConnection,
    pub(super) root: XWindow,
    atoms: Atoms,
    /// The program behind a process ID, kept while a window of it is open.
    names: RefCell<BTreeMap<u32, String>>,
}

impl X11 {
    /// Connects to `$DISPLAY`.
    pub fn connect() -> Result<X11, String> {
        let (conn, screen) = x11rb::connect(None).map_err(|e| e.to_string())?;
        let root = conn.setup().roots.get(screen).ok_or("the X server has no screen")?.root;
        let atoms = Atoms::new(&conn).map_err(|e| e.to_string())?.reply().map_err(|e| e.to_string())?;
        Ok(X11 { conn, root, atoms, names: RefCell::default() })
    }

    /// Whether a window manager that follows EWMH runs (none: no window can
    /// be raised or made full screen).
    pub fn has_window_manager(&self) -> bool {
        self.numbers(self.root, self.atoms._NET_SUPPORTING_WM_CHECK, AtomEnum::WINDOW.into())
            .first()
            .is_some_and(|w| !self.numbers(*w, self.atoms._NET_SUPPORTING_WM_CHECK, AtomEnum::WINDOW.into()).is_empty())
    }

    fn numbers(&self, window: XWindow, property: Atom, kind: Atom) -> Vec<u32> {
        let ask = self.conn.get_property(false, window, property, kind, 0, 4096);
        let reply = ask.ok().and_then(|c| c.reply().ok());
        reply.and_then(|r| r.value32().map(Iterator::collect)).unwrap_or_default()
    }

    fn text(&self, window: XWindow, property: Atom, kind: Atom) -> Option<String> {
        let reply = self.conn.get_property(false, window, property, kind, 0, 1024).ok()?.reply().ok()?;
        (!reply.value.is_empty()).then(|| String::from_utf8_lossy(&reply.value).into_owned())
    }

    fn title(&self, window: XWindow) -> String {
        self.text(window, self.atoms._NET_WM_NAME, self.atoms.UTF8_STRING)
            .or_else(|| self.text(window, AtomEnum::WM_NAME.into(), AtomEnum::ANY.into()))
            .unwrap_or_default()
    }

    /// The process behind a window. The X server knows it itself (XRes); a
    /// sandboxed program (Flatpak) writes its inside number in
    /// `_NET_WM_PID`, so that is only the second choice.
    fn pid(&self, window: XWindow) -> u32 {
        let spec = ClientIdSpec { client: window, mask: ClientIdMask::LOCAL_CLIENT_PID };
        let asked = self.conn.res_query_client_ids(&[spec]).ok().and_then(|c| c.reply().ok());
        asked
            .and_then(|r| r.ids.iter().find_map(|id| id.value.first().copied()))
            .filter(|pid| *pid != 0)
            .or_else(|| self.numbers(window, self.atoms._NET_WM_PID, AtomEnum::CARDINAL.into()).first().copied())
            .unwrap_or(0)
    }

    /// The desktop's background, panels and pop-up messages are not windows
    /// Tenfoot looks at (Windows: the taskbar and the desktop).
    fn is_app_window(&self, window: XWindow) -> bool {
        let a = &self.atoms;
        let kinds = self.numbers(window, a._NET_WM_WINDOW_TYPE, AtomEnum::ATOM.into());
        let furniture = [a._NET_WM_WINDOW_TYPE_DESKTOP, a._NET_WM_WINDOW_TYPE_DOCK, a._NET_WM_WINDOW_TYPE_NOTIFICATION];
        !kinds.iter().any(|k| furniture.contains(k))
    }

    /// Every app window, front to back, minimized ones included.
    pub fn windows(&self) -> Vec<Window> {
        let window: Atom = AtomEnum::WINDOW.into();
        let mut ids = self.numbers(self.root, self.atoms._NET_CLIENT_LIST_STACKING, window);
        if ids.is_empty() {
            ids = self.numbers(self.root, self.atoms._NET_CLIENT_LIST, window);
        }
        let list: Vec<Window> = ids
            .into_iter()
            .rev()
            .filter(|w| self.is_app_window(*w))
            .map(|w| {
                let pid = self.pid(w);
                Window { id: w.into(), pid, process: self.process(pid), title: self.title(w) }
            })
            .collect();
        self.names.borrow_mut().retain(|pid, _| list.iter().any(|w| w.pid == *pid));
        list
    }

    fn process(&self, pid: u32) -> String {
        self.names.borrow_mut().entry(pid).or_insert_with(|| super::proc::program_name(pid)).clone()
    }

    pub fn foreground(&self) -> Option<WindowId> {
        let active = self.numbers(self.root, self.atoms._NET_ACTIVE_WINDOW, AtomEnum::WINDOW.into());
        // A window manager may still name one that is gone.
        let id = WindowId::from(*active.first().filter(|w| **w != 0)?);
        self.window_rect(id).map(|_| id)
    }

    /// Asks the window manager for something about `window`.
    fn request(&self, window: XWindow, message: Atom, data: [u32; 5]) -> Result<(), String> {
        let event = ClientMessageEvent::new(32, window, message, data);
        let mask = EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY;
        self.conn.send_event(false, self.root, mask, event).map_err(|e| e.to_string())?;
        self.conn.flush().map_err(|e| e.to_string())
    }

    /// Brings a window to the front (a minimized one comes back first) and
    /// says whether it got there.
    pub fn raise(&self, id: WindowId) -> bool {
        let Ok(window) = XWindow::try_from(id) else { return false };
        if self.foreground() == Some(id) {
            return true;
        }
        if self.request(window, self.atoms._NET_ACTIVE_WINDOW, [FROM_THE_PERSON, 0, 0, 0, 0]).is_err() {
            return false;
        }
        let started = Instant::now();
        while started.elapsed() < RAISE_WAIT {
            if self.foreground() == Some(id) {
                return true;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        false
    }

    pub fn minimize(&self, id: WindowId) {
        if let Ok(window) = XWindow::try_from(id) {
            let _ = self.request(window, self.atoms.WM_CHANGE_STATE, [ICONIC, 0, 0, 0, 0]);
        }
    }

    pub fn close(&self, id: WindowId) {
        if let Ok(window) = XWindow::try_from(id) {
            let _ = self.request(window, self.atoms._NET_CLOSE_WINDOW, [0, FROM_THE_PERSON, 0, 0, 0]);
        }
    }

    /// The primary monitor, or the whole screen when none is named.
    pub fn tv_monitor(&self) -> Rect {
        let monitors = self.conn.randr_get_monitors(self.root, true).ok().and_then(|c| c.reply().ok());
        let monitors = monitors.map(|r| r.monitors).unwrap_or_default();
        if let Some(m) = monitors.iter().find(|m| m.primary).or(monitors.first()) {
            return Rect { left: m.x.into(), top: m.y.into(), width: m.width.into(), height: m.height.into() };
        }
        self.window_rect(self.root.into()).unwrap_or(Rect { left: 0, top: 0, width: 1920, height: 1080 })
    }

    /// Where a window is on the screen, without the window manager's frame.
    pub fn window_rect(&self, id: WindowId) -> Option<Rect> {
        let window = XWindow::try_from(id).ok()?;
        let size = self.conn.get_geometry(window).ok()?.reply().ok()?;
        let place = self.conn.translate_coordinates(window, self.root, 0, 0).ok()?.reply().ok()?;
        Some(Rect {
            left: place.dst_x.into(),
            top: place.dst_y.into(),
            width: size.width.into(),
            height: size.height.into(),
        })
    }

    pub fn is_fullscreen(&self, id: WindowId) -> bool {
        let Ok(window) = XWindow::try_from(id) else { return false };
        let states = self.numbers(window, self.atoms._NET_WM_STATE, AtomEnum::ATOM.into());
        if !states.contains(&self.atoms._NET_WM_STATE_FULLSCREEN) {
            return false;
        }
        let (Some(r), m) = (self.window_rect(id), self.tv_monitor()) else { return false };
        r.left <= m.left
            && r.top <= m.top
            && r.left + r.width >= m.left + m.width
            && r.top + r.height >= m.top + m.height
    }

    pub fn make_fullscreen(&self, id: WindowId, monitor: Rect) -> Result<(), String> {
        let window = XWindow::try_from(id).map_err(|_| "not a window")?;
        let now = self.window_rect(id).ok_or("the window is gone")?;
        let a = &self.atoms;
        self.set_state(window, STATE_REMOVE, [a._NET_WM_STATE_MAXIMIZED_HORZ, a._NET_WM_STATE_MAXIMIZED_VERT])?;
        // Full screen covers the monitor the window is on: bring it to the TV first.
        let centre = (now.left + now.width / 2, now.top + now.height / 2);
        let on_tv = (monitor.left..monitor.left + monitor.width).contains(&centre.0)
            && (monitor.top..monitor.top + monitor.height).contains(&centre.1);
        if !on_tv {
            self.set_state(window, STATE_REMOVE, [a._NET_WM_STATE_FULLSCREEN, 0])?;
            let place = ConfigureWindowAux::new().x(monitor.left).y(monitor.top);
            self.conn.configure_window(window, &place).map_err(|e| e.to_string())?;
        }
        self.set_state(window, STATE_ADD, [a._NET_WM_STATE_FULLSCREEN, 0])?;
        // The window manager does it in its own time. Looking too early would
        // press F11 as well, which takes some programs out of full screen.
        let started = Instant::now();
        while !self.is_fullscreen(id) && started.elapsed() < FULLSCREEN_WAIT {
            std::thread::sleep(Duration::from_millis(10));
        }
        Ok(())
    }

    pub fn maximise(&self, id: WindowId) -> Result<(), String> {
        let window = XWindow::try_from(id).map_err(|_| "not a window")?;
        self.window_rect(id).ok_or("the window is gone")?;
        let a = &self.atoms;
        self.set_state(window, STATE_ADD, [a._NET_WM_STATE_MAXIMIZED_HORZ, a._NET_WM_STATE_MAXIMIZED_VERT])
    }

    fn set_state(&self, window: XWindow, change: u32, states: [Atom; 2]) -> Result<(), String> {
        self.request(window, self.atoms._NET_WM_STATE, [change, states[0], states[1], FROM_THE_PERSON, 0])
    }

    /// Presses F11 in the window in front, only when that is `id`.
    pub fn send_f11(&self, id: WindowId) -> Result<(), String> {
        if self.foreground() != Some(id) {
            return Err("the window is not in front, so F11 would go elsewhere".into());
        }
        let key = self.keycode(XK_F11).ok_or("this keyboard layout has no F11")?;
        for event in [KEY_PRESS_EVENT, KEY_RELEASE_EVENT] {
            self.conn.xtest_fake_input(event, key, 0, x11rb::NONE, 0, 0, 0).map_err(|e| e.to_string())?;
        }
        self.conn.flush().map_err(|e| e.to_string())
    }

    pub(super) fn keycode(&self, keysym: u32) -> Option<u8> {
        let (first, last) = (self.conn.setup().min_keycode, self.conn.setup().max_keycode);
        let map = self.conn.get_keyboard_mapping(first, last - first + 1).ok()?.reply().ok()?;
        let per_key = usize::from(map.keysyms_per_keycode).max(1);
        let at = map.keysyms.chunks(per_key).position(|key| key.contains(&keysym))?;
        first.checked_add(u8::try_from(at).ok()?)
    }

    /// Turns the TV's picture off; the next key brings it back.
    pub fn screen_off(&self) -> Result<(), String> {
        self.conn.dpms_enable().map_err(|e| e.to_string())?;
        let ask = self.conn.dpms_force_level(DPMSMode::OFF).map_err(|e| e.to_string())?;
        ask.check().map_err(|e| format!("this screen cannot be turned off ({e})"))
    }
}
