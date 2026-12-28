//! Platform layers (plan §9.1). The traits here are the frozen contract
//! (`docs/contracts.md` §8); the Windows code implements them, and
//! `fake` implements them for tests. A Linux version can follow later.
//!
//! Each Windows file has one owner in Wave 2, so no two agents edit one file:
//! - `windows/window_list.rs`, `windows/processes.rs`, `windows/fullscreen.rs`:
//!   launch-and-fullscreen agent
//! - `windows/session.rs`: autolaunch-and-shell-mode agent
//! - `windows/network.rs`: network agent (slint-rebuild, owner's request)

use std::collections::BTreeSet;
use std::path::Path;

use std::sync::Arc;

use launcher_core::protocol::{
    AutolaunchMethod, AutolaunchStatus, InstalledApp, MediaRequest, NetworkStatus, ShellMethod, WifiNetwork,
};

use crate::watchdog::{Window, WindowId};

#[cfg(any(target_os = "android", test))]
pub mod android;
pub mod fake;
#[cfg(target_os = "linux")]
pub mod linux;
pub mod power;
#[cfg(windows)]
pub mod windows;

/// A monitor or window rectangle in screen pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    pub width: i32,
    pub height: i32,
}

/// Reading and moving other programs' windows (rule 1 of CONTRIBUTING.md: only the
/// daemon does this).
pub trait WindowSystem {
    /// Visible top-level windows, front to back.
    /// Test desktops never issue machine commands.
    fn power(&mut self, _action: launcher_core::protocol::PowerAction) -> Result<(), String> {
        Err("Power controls are unavailable.".into())
    }
    fn screen_off(&mut self) -> Result<(), String> {
        Err("Screen power is unavailable.".into())
    }
    fn woke(&self) -> bool {
        false
    }
    fn windows(&self) -> Vec<Window>;
    fn foreground(&self) -> Option<WindowId>;
    /// One rung of the plan §4.3 ladder: try to bring this window to the front.
    /// True when it is in front afterwards.
    fn raise(&mut self, id: WindowId) -> bool;
    fn minimize(&mut self, id: WindowId);
    /// Ask politely (WM_CLOSE).
    fn close(&mut self, id: WindowId);
    /// Show or hide the launcher's own window.
    fn set_visible(&mut self, id: WindowId, visible: bool);
}

/// Feature C.
pub trait FullscreenControl {
    /// The monitor the TV is on (the primary monitor unless configured).
    fn tv_monitor(&self) -> Rect;
    fn window_rect(&self, id: WindowId) -> Option<Rect>;
    /// True when the window has no frame and covers the whole monitor.
    fn is_fullscreen(&self, id: WindowId) -> bool;
    fn make_borderless_fullscreen(&mut self, id: WindowId, monitor: Rect) -> Result<(), String>;
    fn maximise(&mut self, id: WindowId) -> Result<(), String>;
    fn send_f11(&mut self, id: WindowId) -> Result<(), String>;
    /// Hidden while an app is open; shown again at home.
    fn set_taskbar_hidden(&mut self, hidden: bool);
}

/// Starting apps in their own process tree (job object on Windows).
pub trait AppProcesses {
    /// Starts `program` for `app` and returns the main process ID.
    fn spawn(&mut self, app: &str, program: &Path, args: &[String], working_dir: Option<&Path>) -> Result<u32, String>;
    /// Asks a store to start a game (`address`, like `steam://rungameid/440`).
    /// The store's own program stays out of the tree; from now on the tree is
    /// every process that runs from `folder`, until [`Self::forget_game`].
    fn start_game(&mut self, app: &str, address: &str, folder: &Path) -> Result<(), String>;
    /// The game is over: its folder is not looked at any more.
    fn forget_game(&mut self, app: &str);
    /// Every process ID currently in the app's tree.
    fn pids(&self, app: &str) -> BTreeSet<u32>;
    /// The main process's exit code once it has ended.
    fn exit_code(&self, app: &str) -> Option<i32>;
    /// Ends the whole tree at once.
    fn kill_tree(&mut self, app: &str);
    /// Apps with at least one process left.
    fn running(&self) -> Vec<String>;
}

/// What the shell-mode self-check needs to know about this computer.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SystemFacts {
    /// Another account with administrator rights exists (the way back in).
    pub admin_account_exists: bool,
    /// The TV account itself is a standard account.
    pub tv_account_is_standard: bool,
    /// Shell methods this Windows edition offers.
    pub shell_methods: Vec<ShellMethod>,
}

/// Features B and D.
pub trait SessionControl {
    fn autolaunch(&self) -> AutolaunchStatus;
    /// Installs the "at log on" task (falls back to the Run key) for `daemon`.
    fn enable_autolaunch(&mut self, daemon: &Path) -> Result<AutolaunchMethod, String>;
    fn disable_autolaunch(&mut self) -> Result<(), String>;
    /// Opens the Windows screen where automatic sign-in is set up.
    fn open_sign_in_settings(&mut self) -> Result<(), String>;
    fn facts(&self) -> SystemFacts;
    /// The current per-user shell command, `None` for Explorer.
    fn shell(&self, method: ShellMethod) -> Result<Option<String>, String>;
    /// Sets the shell for the TV account; `None` puts Explorer back.
    fn set_shell(&mut self, method: ShellMethod, command: Option<&str>) -> Result<(), String>;
}

/// Why a Wi-Fi request did not work. `network::result_message` turns each
/// into a plain sentence for the TV.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WifiError {
    /// No Wi-Fi adapter (a wired-only PC).
    NoAdapter,
    /// The Windows WLAN service (WlanSvc) is missing or stopped.
    ServiceMissing,
    /// The Wi-Fi radio is switched off (airplane mode, a switch, Windows' Wi-Fi button).
    RadioOff,
    /// The network is not in reach.
    NotFound,
    /// A secured network the TV does not know, and no password was given.
    NeedsPassword,
    WrongPassword,
    /// The network did not answer in time.
    TimedOut,
    /// A kind of security Tenfoot cannot join (WEP, a company sign-in).
    Unsupported(String),
    /// Anything else, with the details.
    Failed(String),
}

/// Network status and Wi-Fi (added on slint-rebuild, owner's request). The
/// daemon calls it only from background threads (a scan takes seconds), so it
/// is `Send + Sync` and takes `&self`. A PC without Wi-Fi reports `None` or
/// `Wired` with `wifi_adapter: false` and answers `WifiError::NoAdapter`.
pub trait NetworkControl: Send + Sync {
    /// How the PC is connected now (cheap: polled every few seconds).
    fn status(&self) -> NetworkStatus;
    /// Asks the adapter to look again, waits for it (a few seconds), and lists the networks.
    fn scan(&self) -> Result<Vec<WifiNetwork>, WifiError>;
    /// The networks Windows knows of now, without a new scan.
    fn networks(&self) -> Result<Vec<WifiNetwork>, WifiError>;
    /// Joins a network and waits until it is joined or refused.
    fn connect(&self, ssid: &str, password: Option<&str>) -> Result<(), WifiError>;
    /// Removes a network's saved profile (and password).
    fn forget(&self, ssid: &str) -> Result<(), WifiError>;
    /// Leaves the Wi-Fi network.
    fn disconnect(&self) -> Result<(), WifiError>;
    /// A `MISSING: ...` line when something Windows should provide is absent.
    fn missing(&self) -> Option<String> {
        None
    }
}

/// The system's on-screen keyboard (added on slint-rebuild, owner's request:
/// `onScreenKeyboard: system`). Windows: the touch keyboard (TabTip), else
/// On-Screen Keyboard (osk.exe); later on Linux, a command from the config.
/// Called only off the run loop (starting a program may take a moment).
pub trait SystemKeyboard: Send + Sync {
    /// Shows it; `Err` is a plain sentence for the TV.
    fn show(&self) -> Result<(), String>;
    /// Hides it where the system allows (Windows' touch keyboard hides itself).
    fn hide(&self) -> Result<(), String>;
}

/// Stands in where there is no system keyboard code (other platforms, tests).
pub struct NoSystemKeyboard;

impl SystemKeyboard for NoSystemKeyboard {
    fn show(&self) -> Result<(), String> {
        Err("This computer has no on-screen keyboard Tenfoot can open. Choose Tenfoot's keyboard in Settings.".into())
    }
    fn hide(&self) -> Result<(), String> {
        Ok(())
    }
}

/// What the phone remote does in the window in front (0.4.0): what a mouse or
/// a TV remote plugged into the PC would do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HandInput {
    /// Move the pointer, in pixels of a screen 1920 wide.
    Move {
        dx: i32,
        dy: i32,
    },
    Click,
    /// Turn the wheel, in pixels of page; positive `dy` goes down the page.
    Scroll {
        dx: i32,
        dy: i32,
    },
    /// Press and release a key (a `vk` code).
    Key(u16),
    /// Type these letters, whatever the keyboard's language.
    Text(String),
}

/// Where the pointer goes on a TV `size` pixels wide and high: `from`, moved by
/// `by` in pixels of a screen 1920 wide, never off the TV.
pub fn moved(from: (i32, i32), by: (i32, i32), size: (i32, i32)) -> (i32, i32) {
    let along = |at: i32, by: i32, end: i32| {
        // Rounded away from zero, so the slowest move still moves on a small TV.
        let part = by.saturating_mul(size.0);
        let step = (part.abs().saturating_add(1919) / 1920) * part.signum();
        at.saturating_add(step).clamp(0, (end - 1).max(0))
    };
    (along(from.0, by.0, size.0), along(from.1, by.1, size.1))
}

/// This PC's address on the network its phones are on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HomeAddress {
    pub ip: std::net::Ipv4Addr,
    pub prefix: u8,
    /// Whether the system marks the network private; nothing when it cannot say.
    /// Linux and Android have no such mark.
    pub private: Option<bool>,
}

/// The phone remote's hand on the PC. Used only while the phone remote is on.
pub trait PhoneHand: Send + Sync {
    fn send(&self, input: HandInput);
}

/// Stands in where there is none (other platforms, tests).
pub struct NoPhoneHand;

impl PhoneHand for NoPhoneHand {
    fn send(&self, _: HandInput) {}
}

/// The apps already on this PC, read only (the app library, added on
/// slint-rebuild): nothing is written, installed or started. Windows: the
/// Start menu's and the desktop's shortcuts and the Store apps; later on
/// Linux, the `.desktop` files.
pub trait AppScan: Send + Sync {
    /// Every shortcut and Store app, unsorted; the sentence says what could
    /// not be read. May take a few seconds: called only off the run loop.
    fn installed(&self) -> (Vec<InstalledApp>, Option<String>);
    /// The first of these paths (with `%VARIABLES%`) that is a file here.
    /// Quick (a few file checks): may run on the loop.
    fn find_program(&self, paths: &[String]) -> Option<String>;
    /// Whether this Store app was there at the last `installed` (`None`
    /// before the first). Quick.
    fn known_store_app(&self, app_user_model_id: &str) -> Option<bool>;
}

/// Stands in where there is no scanner (other platforms, tests).
pub struct NoAppScan;

impl AppScan for NoAppScan {
    fn installed(&self) -> (Vec<InstalledApp>, Option<String>) {
        (Vec::new(), Some("Tenfoot cannot list the apps on this PC yet.".into()))
    }
    fn find_program(&self, _: &[String]) -> Option<String> {
        None
    }
    fn known_store_app(&self, _: &str) -> Option<bool> {
        Some(false)
    }
}

/// Stands in where there is no network code (other platforms, tests): no
/// Wi-Fi adapter, not connected.
pub struct NoNetworkControl;

impl NetworkControl for NoNetworkControl {
    fn status(&self) -> NetworkStatus {
        NetworkStatus::default()
    }
    fn scan(&self) -> Result<Vec<WifiNetwork>, WifiError> {
        Err(WifiError::NoAdapter)
    }
    fn networks(&self) -> Result<Vec<WifiNetwork>, WifiError> {
        Err(WifiError::NoAdapter)
    }
    fn connect(&self, _: &str, _: Option<&str>) -> Result<(), WifiError> {
        Err(WifiError::NoAdapter)
    }
    fn forget(&self, _: &str) -> Result<(), WifiError> {
        Err(WifiError::NoAdapter)
    }
    fn disconnect(&self) -> Result<(), WifiError> {
        Err(WifiError::NoAdapter)
    }
}

/// Whether the current media session plays (basic now playing, 9 December 2026).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PlaybackState {
    Playing,
    Paused,
    /// Stopped, closed, opening or changing: nothing to show.
    #[default]
    Stopped,
}

/// The system's current media session, as read (basic now playing). Empty
/// strings where the player gives nothing.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MediaSnapshot {
    /// The player: its app id (`Spotify.exe`, `Chrome`, a Store app's id).
    pub source: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub state: PlaybackState,
    pub can_play_pause: bool,
    pub can_next: bool,
    pub can_previous: bool,
    pub can_stop: bool,
    pub can_seek: bool,
    /// Where the track is, when the player says (added 11 December 2026).
    pub timeline: Option<Timeline>,
}

/// A track's position and length (Windows: the session's timeline
/// properties). Only made when the track has a length.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Timeline {
    pub position_ms: u64,
    pub duration_ms: u64,
    /// When the player last set the position (unix ms); `None` when it gives
    /// no time.
    pub at_unix_ms: Option<u64>,
}

/// Called by the platform, on any thread, when the session, its track or its
/// playback changed.
pub type MediaChanged = Arc<dyn Fn() + Send + Sync>;

/// The system's media sessions (basic now playing, added 9 December 2026).
/// Windows: `GlobalSystemMediaTransportControlsSessionManager`; later on
/// Linux, MPRIS. Called only from the now-playing worker thread
/// (`crate::media`), never from the run loop: a call may take a moment.
pub trait MediaSessions: Send + Sync {
    /// Starts telling `changed` about changes; `Err` when the system gives no
    /// events (the worker then looks every few seconds at home).
    fn watch(&self, changed: MediaChanged) -> Result<(), String>;
    /// Stops the events (the setting was turned off).
    fn unwatch(&self);
    /// The current session, `None` when nothing has one.
    fn current(&self) -> Result<Option<MediaSnapshot>, String>;
    /// The current track's picture as the player gave it (any format).
    fn thumbnail(&self) -> Option<Vec<u8>>;
    /// A player button; `Err` is a sentence for the log.
    fn control(&self, request: MediaRequest) -> Result<(), String>;
}

/// Stands in where there are no media sessions (other platforms, tests):
/// nothing ever plays.
pub struct NoMediaSessions;

impl MediaSessions for NoMediaSessions {
    fn watch(&self, _: MediaChanged) -> Result<(), String> {
        Ok(())
    }
    fn unwatch(&self) {}
    fn current(&self) -> Result<Option<MediaSnapshot>, String> {
        Ok(None)
    }
    fn thumbnail(&self) -> Option<Vec<u8>> {
        None
    }
    fn control(&self, _: MediaRequest) -> Result<(), String> {
        Err("no media sessions on this computer".into())
    }
}

/// Every program's sound, for "one sound at a time" (added 16 December 2026).
/// [`MediaSessions`] follows the one session the home screen shows; this
/// looks at all of them. Called only off the run loop.
pub trait Sounds: Send + Sync {
    /// The program behind each session that plays now (`Spotify.exe`,
    /// `mpv.exe`), once per session.
    fn playing(&self) -> Result<Vec<String>, String>;
    /// Asks every session that plays now to pause.
    fn pause_all(&self) -> Result<(), String>;
}

/// Stands in where there are no media sessions: nothing else ever plays.
pub struct NoSounds;

impl Sounds for NoSounds {
    fn playing(&self) -> Result<Vec<String>, String> {
        Ok(Vec::new())
    }
    fn pause_all(&self) -> Result<(), String> {
        Ok(())
    }
}

/// One background program without a window that ends with the daemon (the
/// music player's mpv; added 16 December 2026). Not an app: it is no part of
/// [`AppProcesses`], so it is never "running", raised or closed as one.
pub trait HiddenProcess: Send + Sync {
    /// Starts it, ending the one before. `Err` when the system will not tie
    /// it to the daemon: it must never be left running alone.
    fn start(&self, program: &Path, args: &[String]) -> Result<(), String>;
    /// Ends it, if it runs.
    fn stop(&self);
    /// Its exit code, said once, when it ended by itself.
    fn ended(&self) -> Option<i32>;
}

/// Stands in on other platforms and in tests: nothing starts.
pub struct NoHiddenProcess;

impl HiddenProcess for NoHiddenProcess {
    fn start(&self, _: &Path, _: &[String]) -> Result<(), String> {
        Err("music cannot play in this build".into())
    }
    fn stop(&self) {}
    fn ended(&self) -> Option<i32> {
        None
    }
}

/// Four random digits from the system's generator, for the phone remote.
#[cfg(unix)]
pub fn pairing_code() -> Option<String> {
    use std::io::Read;
    let mut random = std::fs::File::open("/dev/urandom").ok()?;
    let mut bytes = [0; 4];
    random.read_exact(&mut bytes).ok()?;
    Some(format!("{:04}", u32::from_ne_bytes(bytes) % 10_000))
}

/// The name behind an address (reverse DNS), `None` when it has none.
pub fn host_name_of(ip: std::net::IpAddr) -> Option<String> {
    #[cfg(windows)]
    return windows::dns::host_name_of(ip);
    #[cfg(not(windows))]
    {
        let _ = ip;
        None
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
}
