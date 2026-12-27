//! The "desktop" of Android TV: Tenfoot's window, and the one app it opened.

use std::collections::BTreeSet;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use crate::platform::{AppProcesses, FullscreenControl, Rect, WindowSystem};
use crate::state::Millis;
use crate::supervisor::{Clock, STORE_APP_PREFIX, UI_KEY};
use crate::watchdog::{Window, WindowId};

/// Stand-ins: Android tells no app about another's process.
const UI_PID: u32 = 1;
const APP_PID: u32 = 2;
const UI_WINDOW: WindowId = 1;
/// Android scales what it is given, so the size only has to be a TV's.
const TV: Rect = Rect { left: 0, top: 0, width: 1920, height: 1080 };

/// Whether Tenfoot is in front; the app's activity says so (Android's
/// "resume" and "pause").
#[derive(Debug, Default)]
pub struct Front {
    in_front: AtomicBool,
    /// How often Tenfoot came to the front.
    arrivals: AtomicU64,
}

impl Front {
    pub fn resumed(&self) {
        self.arrivals.fetch_add(1, Ordering::AcqRel);
        self.in_front.store(true, Ordering::Release);
    }
    pub fn paused(&self) {
        self.in_front.store(false, Ordering::Release);
    }
    fn is_in_front(&self) -> bool {
        self.in_front.load(Ordering::Acquire)
    }
    fn arrivals(&self) -> u64 {
        self.arrivals.load(Ordering::Acquire)
    }
}

/// The app Tenfoot opened last.
struct Opened {
    app: String,
    window: WindowId,
    /// [`Front::arrivals`] when it was opened: one more, and the person is back.
    arrivals: u64,
}

pub struct AndroidDesktop {
    front: Arc<Front>,
    /// Starts `package!activity`.
    start: fn(&str) -> Result<(), String>,
    opened: Option<Opened>,
    next_window: WindowId,
}

impl AndroidDesktop {
    pub fn new(front: Arc<Front>, start: fn(&str) -> Result<(), String>) -> AndroidDesktop {
        AndroidDesktop { front, start, opened: None, next_window: UI_WINDOW + 1 }
    }

    /// The app, until the person comes back to Tenfoot. Android may keep it
    /// ready in the background; for Tenfoot it is over then.
    fn open_app(&self) -> Option<&Opened> {
        self.opened.as_ref().filter(|o| self.front.arrivals() == o.arrivals)
    }
}

impl WindowSystem for AndroidDesktop {
    fn windows(&self) -> Vec<Window> {
        let window = |id, pid, title: &str| Window { id, pid, process: String::new(), title: title.into() };
        let app = self.open_app().filter(|_| !self.front.is_in_front());
        let app = app.map(|o| window(o.window, APP_PID, &o.app));
        app.into_iter().chain([window(UI_WINDOW, UI_PID, "Tenfoot")]).collect()
    }
    fn foreground(&self) -> Option<WindowId> {
        if self.front.is_in_front() { Some(UI_WINDOW) } else { self.open_app().map(|o| o.window) }
    }
    /// Only the person can bring an app to the front.
    fn raise(&mut self, id: WindowId) -> bool {
        self.foreground() == Some(id)
    }
    fn minimize(&mut self, _: WindowId) {}
    fn close(&mut self, _: WindowId) {}
    fn set_visible(&mut self, _: WindowId, _: bool) {}
}

/// Every TV app fills the screen by itself.
impl FullscreenControl for AndroidDesktop {
    fn tv_monitor(&self) -> Rect {
        TV
    }
    fn window_rect(&self, id: WindowId) -> Option<Rect> {
        self.windows().iter().any(|w| w.id == id).then_some(TV)
    }
    fn is_fullscreen(&self, id: WindowId) -> bool {
        self.window_rect(id).is_some()
    }
    fn make_borderless_fullscreen(&mut self, _: WindowId, _: Rect) -> Result<(), String> {
        Ok(())
    }
    fn maximise(&mut self, _: WindowId) -> Result<(), String> {
        Ok(())
    }
    fn send_f11(&mut self, _: WindowId) -> Result<(), String> {
        Err("Android sends no keys to other apps".into())
    }
    fn set_taskbar_hidden(&mut self, _: bool) {}
}

impl AppProcesses for AndroidDesktop {
    fn spawn(&mut self, app: &str, program: &Path, _: &[String], _: Option<&Path>) -> Result<u32, String> {
        // The window is this very app: it is there already.
        if app == UI_KEY {
            return Ok(UI_PID);
        }
        let program = program.to_string_lossy();
        let Some(id) = program.strip_prefix(STORE_APP_PREFIX) else {
            return Err("this tile was made on a computer and has no app on this TV".into());
        };
        let arrivals = self.front.arrivals();
        (self.start)(id)?;
        self.opened = Some(Opened { app: app.into(), window: self.next_window, arrivals });
        self.next_window += 1;
        Ok(APP_PID)
    }
    fn start_game(&mut self, _: &str, _: &str, _: &Path) -> Result<(), String> {
        Err("Steam games need a computer".into())
    }
    fn forget_game(&mut self, _: &str) {}
    fn pids(&self, app: &str) -> BTreeSet<u32> {
        let app_pid = self.open_app().filter(|o| o.app == app).map(|_| APP_PID);
        app_pid.or((app == UI_KEY).then_some(UI_PID)).into_iter().collect()
    }
    fn exit_code(&self, app: &str) -> Option<i32> {
        let ended = self.opened.as_ref().is_some_and(|o| o.app == app) && self.open_app().is_none();
        ended.then_some(0)
    }
    /// Android lets no app end another; Tenfoot only stops counting it as open.
    fn kill_tree(&mut self, app: &str) {
        self.opened.take_if(|o| o.app == app);
    }
    fn running(&self) -> Vec<String> {
        [UI_KEY.to_string()].into_iter().chain(self.open_app().map(|o| o.app.clone())).collect()
    }
}

/// Time that stands still while Android has Tenfoot frozen in the background:
/// a silence it could not help must not count as a hung window.
pub struct AwakeClock {
    /// When it was last asked, and what it answered.
    last: std::cell::Cell<(Instant, Duration)>,
}

/// The run loop asks at least every half second, so a longer gap is a freeze.
const LONGEST_STEP: Duration = Duration::from_secs(2);

impl AwakeClock {
    pub fn new() -> AwakeClock {
        AwakeClock { last: std::cell::Cell::new((Instant::now(), Duration::ZERO)) }
    }

    fn at(&self, instant: Instant) -> Millis {
        let (before, awake) = self.last.get();
        let awake = awake + instant.saturating_duration_since(before).min(LONGEST_STEP);
        self.last.set((instant, awake));
        Millis::try_from(awake.as_millis()).unwrap_or(Millis::MAX)
    }
}

impl Default for AwakeClock {
    fn default() -> Self {
        AwakeClock::new()
    }
}

impl Clock for AwakeClock {
    fn now(&self) -> Millis {
        self.at(Instant::now())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ipc::Incoming;
    use crate::state::State;
    use crate::supervisor::{Daemon, NoSession, Options, UiCommand};
    use launcher_core::catalog::store_app;
    use launcher_core::config::ConfigPaths;
    use launcher_core::protocol::{DaemonMessage, PROTOCOL_VERSION, UiMessage};
    use std::sync::mpsc::{Receiver, channel};

    struct Tv {
        d: Daemon<AndroidDesktop>,
        out: Receiver<DaemonMessage>,
        front: Arc<Front>,
        now: Millis,
        app: String,
        root: std::path::PathBuf,
    }

    impl Drop for Tv {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.root);
        }
    }

    impl Tv {
        fn new(name: &str, start: fn(&str) -> Result<(), String>) -> Tv {
            let root = std::env::temp_dir().join(format!("tenfoot-android-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&root);
            let paths = ConfigPaths::new(&root);
            let app = store_app("Films", "tv.films!tv.films.Main");
            paths.save_app(&app).unwrap();
            let opts = Options {
                paths,
                profiles_root: root.join("profiles"),
                ui: UiCommand { program: "tenfoot".into(), args: Vec::new() },
                browsers: Default::default(),
                too_old: Vec::new(),
                echo_log: false,
            };
            let front = Arc::new(Front::default());
            front.resumed();
            let (tx, out) = channel();
            let desk = AndroidDesktop::new(front.clone(), start);
            let d = Daemon::new(desk, opts, tx, Box::new(NoSession), 0);
            let mut tv = Tv { d, out, front, now: 0, app: app.id, root };
            tv.d.tick(0);
            tv.d.handle(Incoming::Ui(UiMessage::Ready { protocol: PROTOCOL_VERSION, shell: "living-room".into() }), 0);
            tv.wait(4_000);
            assert_eq!(*tv.d.state(), State::Home);
            tv
        }

        fn wait(&mut self, ms: Millis) {
            let end = self.now + ms;
            while self.now < end {
                self.now += 500;
                self.d.handle(Incoming::Ui(UiMessage::Heartbeat { frame_ms: 0.0 }), self.now);
                self.d.tick(self.now);
            }
        }

        fn open(&mut self) {
            let app = self.app.clone();
            self.d.launch(&app, self.now).unwrap();
        }
    }

    #[test]
    fn an_app_is_open_until_the_person_comes_back() {
        let mut tv = Tv::new("open", |id| if id == "tv.films!tv.films.Main" { Ok(()) } else { Err(id.into()) });
        tv.open();
        tv.front.paused();
        tv.wait(1_000);
        assert_eq!(*tv.d.state(), State::App { apps: vec![tv.app.clone()] });
        tv.wait(60_000);
        assert_eq!(*tv.d.state(), State::App { apps: vec![tv.app.clone()] });
        tv.front.resumed();
        tv.wait(1_000);
        assert_eq!(*tv.d.state(), State::Home);
        // And again: the second time is no different.
        tv.open();
        tv.front.paused();
        tv.wait(1_000);
        assert_eq!(*tv.d.state(), State::App { apps: vec![tv.app.clone()] });
    }

    #[test]
    fn an_app_that_is_gone_says_so_and_home_stays() {
        let mut tv = Tv::new("gone", |_| Err("it is no longer on this TV".into()));
        tv.out.try_iter().count();
        tv.open();
        tv.wait(1_000);
        assert_eq!(*tv.d.state(), State::Home);
        let said: Vec<_> = tv.out.try_iter().collect();
        assert!(
            said.iter()
                .any(|m| matches!(m, DaemonMessage::LaunchFailed { message, .. } if message.contains("no longer"))),
            "{said:?}"
        );
    }

    #[test]
    fn leaving_tenfoot_without_an_app_changes_nothing() {
        let mut tv = Tv::new("left", |_| Ok(()));
        tv.front.paused();
        tv.wait(30_000);
        assert_eq!(*tv.d.state(), State::Home);
        tv.front.resumed();
        tv.wait(1_000);
        assert_eq!(*tv.d.state(), State::Home);
    }

    #[test]
    fn a_freeze_does_not_count_as_time() {
        let clock = AwakeClock::new();
        let start = clock.last.get().0;
        assert_eq!(clock.at(start + Duration::from_millis(500)), 500);
        assert_eq!(clock.at(start + Duration::from_secs(3_600)), 2_500);
        assert_eq!(clock.at(start + Duration::from_millis(3_600_500)), 3_000);
    }
}
