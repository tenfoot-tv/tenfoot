//! Manual test of feature C on real windows (Windows only, never in `check`).
//! It takes over the screen for about a minute, so it runs only when asked:
//!
//! ```text
//! cargo test -p launcherd --test real_fullscreen -- --ignored --nocapture --test-threads=1
//! ```
//!
//! For each target it starts the program, runs the real `fullscreen.rs` rules
//! on the real Windows platform layer, prints one line (PASS/FAIL, the window
//! rectangle against the monitor, foreground, time taken), then closes what it
//! started and checks that nothing is left. A missing target prints
//! `MISSING: <what>  How to fix: <how>` and is skipped. Results on this laptop
//! are a baseline only; the Wyse decides (CONTRIBUTING.md rule 6).
//!
//! It changes no registry value, shell or autolaunch setting. Browser profiles
//! go to a temporary folder that is deleted afterwards. The taskbar is shown
//! again after every target, also when the test fails.
#![cfg(windows)]

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use launcher_core::apps::{FullscreenMode, ProfileMode, UserAgent, WindowMode};
use launcher_core::browsers::{BrowserKind, WebLaunch, backend};
use launcherd::fullscreen::{AppKind, Event, Scene, Takeover};
use launcherd::platform::windows::{fullscreen::WinFullscreen, processes::WinProcesses, window_list::WinWindows};
use launcherd::platform::{AppProcesses, FullscreenControl, Rect, WindowSystem};
use launcherd::state::State;
use launcherd::supervisor::{WinDesktop, find_browsers, missing_line};

/// Longest wait for a target to end up fullscreen and in front.
const LIMIT: Duration = Duration::from_secs(20);

struct Target {
    name: String,
    program: PathBuf,
    args: Vec<String>,
    kind: AppKind,
    /// Only a window of this process may be adopted and closed (for targets
    /// whose window lives outside the tree, such as Windows 11 Notepad).
    process: Option<&'static str>,
    /// The main window's title contains this (the splash test).
    main_title: Option<&'static str>,
    /// T23: must be done within this time.
    deadline: Option<Duration>,
}

/// Shows the taskbar again however the test ends.
struct TaskbarGuard;

impl Drop for TaskbarGuard {
    fn drop(&mut self) {
        WinFullscreen::new().set_taskbar_hidden(false);
    }
}

fn show(r: Option<Rect>) -> String {
    r.map_or("none".into(), |r| format!("({},{} {}x{})", r.left, r.top, r.width, r.height))
}

fn run(desk: &mut WinDesktop, t: &Target) -> bool {
    let app = format!("real-{}", t.name.replace(' ', "-"));
    let before = desk.windows();
    let start = Instant::now();
    if let Err(e) = desk.spawn(&app, &t.program, &t.args, None) {
        println!("FAIL {:<22} could not start: {e}", t.name);
        return false;
    }
    let mut fs = Takeover::new();
    fs.start(&app, FullscreenMode::Auto, t.kind, &before, 0);
    let mut state = State::Launching { app: app.clone(), since: 0 };
    let none = Default::default();
    let mut done_at: Option<Duration> = None;
    let mut good_in_a_row = 0;
    let mut wrong_process = false;
    while start.elapsed() < LIMIT {
        std::thread::sleep(Duration::from_millis(500));
        let now = start.elapsed().as_millis() as u64;
        let windows = desk.windows();
        let tree = desk.pids(&app);
        let scene = Scene { now, windows: &windows, foreground: desk.foreground(), tree: &tree, ui_pids: &none };
        for e in fs.tick(desk, &scene, &state) {
            match e {
                Event::Found { .. } => state = State::App { apps: vec![app.clone()] },
                Event::Log(line) => println!("     {:<22} {line}", t.name),
            }
        }
        let Some((_, id)) = fs.target() else { continue };
        let w = desk.windows().into_iter().find(|w| w.id == id);
        if let (Some(p), Some(w)) = (t.process, &w)
            && w.process != p
        {
            wrong_process = true;
            break;
        }
        let title_ok = t.main_title.is_none_or(|m| w.as_ref().is_some_and(|w| w.title.contains(m)));
        let good = title_ok && desk.is_fullscreen(id) && desk.foreground() == Some(id);
        good_in_a_row = if good { good_in_a_row + 1 } else { 0 };
        if good && done_at.is_none() {
            done_at = Some(start.elapsed());
        }
        if !good {
            done_at = None;
        }
        if good_in_a_row >= 3 {
            break;
        }
    }
    let target = fs.target().map(|(_, id)| id);
    let rect = target.and_then(|id| desk.window_rect(id));
    let monitor = desk.tv_monitor();
    let front = target.is_some() && desk.foreground() == target;
    let mut pass = good_in_a_row >= 3 && !wrong_process;
    if let (Some(limit), Some(took)) = (t.deadline, done_at) {
        pass &= took <= limit;
    }

    // Close what was started: politely, then the whole tree.
    if let Some(id) = target
        && !wrong_process
    {
        desk.close(id);
    }
    std::thread::sleep(Duration::from_secs(3));
    desk.kill_tree(&app);
    std::thread::sleep(Duration::from_secs(1));
    let left_pids = desk.pids(&app);
    let window_left = target.is_some_and(|id| !wrong_process && desk.window_rect(id).is_some());
    fs.home(desk);
    let clean = left_pids.is_empty() && !window_left;
    pass &= clean;

    println!(
        "{} {:<22} rect={} monitor={} foreground={} took={} cleanup={}{}",
        if pass { "PASS" } else { "FAIL" },
        t.name,
        show(rect),
        show(Some(monitor)),
        if front { "yes" } else { "no" },
        done_at.map_or("never".into(), |d| format!("{:.1}s", d.as_secs_f32())),
        if clean { "ok".to_string() } else { format!("LEFT pids={left_pids:?} window={window_left}") },
        if wrong_process { " (a window of another program appeared; not touched)" } else { "" },
    );
    pass
}

fn browser_target(kind: BrowserKind, exe: &Path, mode: WindowMode, profiles: &Path, label: &str) -> Target {
    let ua = UserAgent::Default;
    let profile = ProfileMode::Separate;
    let id = format!("{}-{label}", launcher_core::browsers::kind_name(kind));
    let launch = WebLaunch {
        app_id: &id,
        url: "https://example.com/",
        window_mode: mode,
        fullscreen: FullscreenMode::Auto,
        user_agent: &ua,
        profile: &profile,
        installed_app_id: None,
        profiles_root: profiles,
        screen: (1920, 1080),
    };
    let b = backend(kind);
    if let Some(dir) = b.profile_dir(&launch) {
        let _ = std::fs::create_dir_all(dir);
    }
    Target {
        name: id.clone(),
        program: exe.to_path_buf(),
        args: b.args(&launch),
        kind: AppKind::Browser,
        process: None,
        main_title: None,
        deadline: None,
    }
}

/// Two windows from PowerShell: a splash at once, the main window after 3 s.
fn splash_target() -> Option<Target> {
    let windir = std::env::var_os("SystemRoot").map(PathBuf::from)?;
    let ps = windir.join(r"System32\WindowsPowerShell\v1.0\powershell.exe");
    if !ps.exists() {
        println!("{}", missing_line("Windows PowerShell 5.1 (for the splash test)", "enable Windows PowerShell"));
        return None;
    }
    let script = "Add-Type -AssemblyName System.Windows.Forms; \
        $s = New-Object System.Windows.Forms.Form; $s.Text = 'TVL splash'; $s.Width = 480; $s.Height = 270; \
        $s.StartPosition = 'CenterScreen'; $s.Show(); $t = Get-Date; \
        while (((Get-Date) - $t).TotalSeconds -lt 3) { [System.Windows.Forms.Application]::DoEvents(); Start-Sleep -Milliseconds 30 }; \
        $m = New-Object System.Windows.Forms.Form; $m.Text = 'TVL main'; $m.Width = 1280; $m.Height = 720; \
        $m.Add_Shown({ $s.Close() }); [System.Windows.Forms.Application]::Run($m)";
    Some(Target {
        name: "splash-then-main (T23)".into(),
        program: ps,
        args: vec!["-NoProfile".into(), "-WindowStyle".into(), "Hidden".into(), "-Command".into(), script.into()],
        kind: AppKind::Program,
        process: None,
        main_title: Some("TVL main"),
        deadline: Some(Duration::from_secs(15)),
    })
}

#[test]
#[ignore = "takes over this computer's screen; run by hand (see the file's comment)"]
fn real_windows_fullscreen() {
    let _taskbar = TaskbarGuard;
    let mut desk = WinDesktop {
        windows: WinWindows::new(),
        fullscreen: WinFullscreen::new(),
        processes: WinProcesses::new(),
        laptop_test: false,
    };
    let profiles = std::env::temp_dir().join(format!("tvl-real-fullscreen-{}", std::process::id()));
    let mut targets = Vec::new();

    let windir = std::env::var_os("SystemRoot").map(PathBuf::from).unwrap_or_else(|| r"C:\Windows".into());
    let notepad = windir.join(r"System32\notepad.exe");
    if notepad.exists() {
        // On Windows 11 this starts the Store Notepad, whose window is outside the tree.
        targets.push(Target {
            name: "notepad".into(),
            program: notepad,
            args: vec![],
            kind: AppKind::OutsideTree,
            process: Some("notepad.exe"),
            main_title: None,
            deadline: None,
        });
    } else {
        println!("{}", missing_line("notepad.exe", "add the Notepad optional feature, or ignore this line"));
    }

    let (browsers, _) = find_browsers();
    match [BrowserKind::Edge, BrowserKind::Brave, BrowserKind::Chrome].into_iter().find(|k| browsers.contains_key(k)) {
        Some(kind) => {
            let exe = &browsers[&kind];
            targets.push(browser_target(kind, exe, WindowMode::App, &profiles, "app"));
            targets.push(browser_target(kind, exe, WindowMode::Kiosk, &profiles, "kiosk"));
        }
        None => println!("{}", missing_line("a Chromium browser (Edge, Brave or Chrome)", "install Brave or Chrome")),
    }
    match browsers.get(&BrowserKind::Firefox) {
        Some(exe) => {
            targets.push(browser_target(BrowserKind::Firefox, exe, WindowMode::Fullscreen, &profiles, "kiosk"))
        }
        None => println!("{}", missing_line("Firefox", "install Firefox to include it, or ignore this line")),
    }

    let vacuumtube = std::env::var_os("LOCALAPPDATA")
        .map(|d| PathBuf::from(d).join(r"Programs\VacuumTube\VacuumTube.exe"))
        .filter(|p| p.exists());
    match vacuumtube {
        Some(exe) => targets.push(Target {
            name: "vacuumtube".into(),
            program: exe,
            args: vec![],
            kind: AppKind::Program,
            process: None,
            main_title: None,
            deadline: None,
        }),
        None => println!(
            "{}",
            missing_line(
                r"VacuumTube (%LOCALAPPDATA%\Programs\VacuumTube\VacuumTube.exe)",
                "install it from https://github.com/shy1132/VacuumTube, and close any VacuumTube already open"
            )
        ),
    }

    targets.extend(splash_target());

    let mut failed = Vec::new();
    for t in &targets {
        if !run(&mut desk, t) {
            failed.push(t.name.clone());
        }
    }
    drop(desk); // closes every job object: nothing it started survives
    std::thread::sleep(Duration::from_secs(1));
    let removed = (0..5).any(|_| {
        let gone = !profiles.exists() || std::fs::remove_dir_all(&profiles).is_ok();
        if !gone {
            std::thread::sleep(Duration::from_secs(1));
        }
        gone
    });
    println!(
        "profiles folder {} {}",
        profiles.display(),
        if removed { "deleted" } else { "could NOT be deleted (delete it by hand)" }
    );
    assert!(failed.is_empty(), "failed: {failed:?}");
}
