//! Starting the daemon: the options from the environment, the command line
//! (`--check`, `--setup`, `--version`), the platform's `Desktop`, and the
//! channels and hooks around [`run_loop`]. Moved out of `supervisor.rs`
//! unchanged (code-quality review, 12 December 2026).

use super::*;
use crate::platform::NoHiddenProcess;

/// Options from the environment, with a `MISSING:` line for each gap.
pub fn options_from_env() -> Result<(Options, Vec<String>), String> {
    let mut missing = Vec::new();
    let paths = ConfigPaths::from_env().ok_or_else(|| {
        missing_line(
            if cfg!(windows) {
                "the config folder (%APPDATA% is not set)"
            } else {
                "the config folder (HOME is not set)"
            },
            "set TV_LAUNCHER_CONFIG to a folder the TV account can write",
        )
    })?;
    let profiles_root = std::env::var_os("LOCALAPPDATA")
        .map(|d| Path::new(&d).join("tv-launcher").join("profiles"))
        .unwrap_or_else(|| paths.root.join("profiles"));
    let ui_program = std::env::var_os("TV_LAUNCHER_UI").map(PathBuf::from).unwrap_or_else(|| {
        std::env::current_exe().ok().and_then(|e| e.parent().map(|d| d.join(UI_EXE))).unwrap_or_else(|| UI_EXE.into())
    });
    if !ui_program.exists() {
        missing.push(missing_line(
            &format!("the launcher screen ({})", ui_program.display()),
            "reinstall the launcher, or set TV_LAUNCHER_UI to the launcher's program",
        ));
    }
    let (browsers, too_old) = find_browsers();
    if browsers.is_empty() && !too_old.is_empty() {
        missing.push(missing_line(&too_old_what(&too_old), TOO_OLD_HOW));
    } else if browsers.is_empty() {
        missing.push(missing_line(
            if cfg!(windows) {
                "a web browser (Edge, Brave or Chrome)"
            } else {
                "a web browser (Helium, Brave, Chrome or Firefox)"
            },
            if cfg!(windows) {
                "install Brave or Chrome; website tiles need one"
            } else {
                "install Helium or Brave; website tiles need one"
            },
        ));
    }
    let opts = Options {
        paths,
        profiles_root,
        ui: UiCommand { program: ui_program, args: Vec::new() },
        browsers,
        too_old,
        echo_log: true,
    };
    Ok((opts, missing))
}

pub const USAGE: &str = "Usage: launcherd [--check | --setup | --version]

  (no options)  run the TV launcher session
  --setup       run it and open the setup wizard (the installer's last page)
  --check       print what is missing and exit
  --version     print the version (x.y.z) and exit";

/// Runs the daemon until the session ends. Returns the process exit code.
pub fn run_daemon(args: Vec<String>) -> i32 {
    run_daemon_with(args, Hooks::default())
}

/// [`run_daemon`] with the other parts plugged in (see [`Hooks`]).
pub fn run_daemon_with(args: Vec<String>, hooks: Hooks) -> i32 {
    let mut setup = false;
    let check_only = match args.first().map(String::as_str) {
        None => false,
        Some("--check") => true,
        Some(SETUP_FLAG) => {
            setup = true;
            false
        }
        Some("--version") => {
            println!("{}", crate::update::Version::this_build());
            return 0;
        }
        Some("--help" | "-h") => {
            println!("{USAGE}");
            return 0;
        }
        Some(other) => {
            eprintln!("launcherd: unknown option {other}\n\n{USAGE}");
            return 2;
        }
    };
    let (mut opts, missing) = match options_from_env() {
        Ok(x) => x,
        Err(line) => {
            println!("{line}");
            return 1;
        }
    };
    for line in &missing {
        println!("{line}");
    }
    if cfg!(windows) && crate::setup::find_scripts_dir().is_none() {
        let line = missing_line("the setup scripts (setup\\ next to launcherd.exe)", "reinstall Tenfoot");
        println!("{line}");
        if check_only {
            return 1;
        }
    }
    // Only the radio needs it, so the check passes without it.
    if crate::player::find_mpv().is_none() {
        println!("{}", missing_line("mpv, which plays the radio", crate::player::MPV_HOW));
    }
    if check_only {
        return i32::from(!missing.is_empty());
    }
    if setup {
        opts.ui.args.push(SETUP_FLAG.into());
    }
    platform_main(opts, hooks)
}

#[cfg(windows)]
fn platform_main(opts: Options, hooks: Hooks) -> i32 {
    use crate::platform::windows::{fullscreen::WinFullscreen, processes::WinProcesses, window_list::WinWindows};
    let windows = WinWindows::new();
    let laptop_test = std::env::var_os("TV_LAUNCHER_LAPTOP_TEST").is_some();
    if laptop_test {
        eprintln!(
            "launcherd: laptop test mode: only windows of programs it started are changed, no key press is ever sent, and the taskbar is never hidden"
        );
    }
    if !laptop_test {
        crate::platform::windows::wake::listen();
    }
    let mut windows = windows;
    windows.no_synthetic_input = laptop_test;
    let desk = WinDesktop { windows, fullscreen: WinFullscreen::new(), processes: WinProcesses::new(), laptop_test };
    run_with_desktop(desk, opts, hooks)
}

/// How long a window manager may take to start before it counts as missing.
#[cfg(target_os = "linux")]
const WINDOW_MANAGER_WAIT: Duration = Duration::from_secs(3);

#[cfg(target_os = "linux")]
fn platform_main(opts: Options, hooks: Hooks) -> i32 {
    use crate::platform::linux::{desktop::LinuxDesktop, processes::LinuxProcesses, x11::X11};
    let laptop_test = std::env::var_os("TV_LAUNCHER_LAPTOP_TEST").is_some();
    if laptop_test {
        eprintln!(
            "launcherd: laptop test mode: only windows of programs it started are changed, and no key press is ever sent"
        );
    }
    let x11 = match X11::connect() {
        Ok(x11) => x11,
        Err(e) => {
            println!(
                "{}",
                missing_line(&format!("an X11 screen ({e})"), "sign in to the Tenfoot session, or another X11 desktop")
            );
            return 1;
        }
    };
    // The Tenfoot session starts the window manager at the same moment.
    let waited = Instant::now();
    while !x11.has_window_manager() && waited.elapsed() < WINDOW_MANAGER_WAIT {
        std::thread::sleep(Duration::from_millis(100));
    }
    if !x11.has_window_manager() {
        println!("{}", missing_line("a window manager", "sign in to the Tenfoot session, or start openbox"));
    }
    let processes = LinuxProcesses::new();
    processes.end_leftovers();
    crate::platform::linux::wake::listen();
    run_with_desktop(LinuxDesktop { x11, processes, laptop_test }, opts, hooks)
}

#[cfg(not(any(windows, target_os = "linux")))]
fn platform_main(_opts: Options, _hooks: Hooks) -> i32 {
    eprintln!("launcherd runs by itself on Windows and Linux only.");
    1
}

/// Sets up the channels, starts the hooks and runs the loop on `desk`.
pub fn run_with_desktop<D: Desktop>(desk: D, opts: Options, hooks: Hooks) -> i32 {
    let (incoming_tx, incoming_rx) = channel();
    let (outbox, outbox_rx) = channel();
    if let Some(start) = hooks.start_pipes {
        start(incoming_tx.clone(), outbox_rx);
    } else {
        eprintln!("launcherd: no pipe servers in this build; the launcher screen cannot talk to the daemon yet");
    }
    let input = InputShared::default();
    if let Some(start) = hooks.start_input {
        start(incoming_tx.clone(), input.clone());
    }
    let handler = hooks.session.unwrap_or_else(|| Box::new(NoSession));
    // The worker waits idle until "Show what's playing" is turned on.
    let media = hooks
        .media
        .map(|sessions| crate::media::start(sessions, opts.paths.now_playing_dir(), incoming_tx.clone()))
        .unwrap_or_default();
    #[cfg(not(target_os = "android"))]
    let clock = RealClock::new();
    #[cfg(target_os = "android")]
    let clock = crate::platform::android::desktop::AwakeClock::new();
    let mut daemon = Daemon::new(desk, opts, outbox, handler, clock.now());
    let wifi: Arc<dyn NetworkControl> = hooks.network.unwrap_or_else(|| Arc::new(NoNetworkControl));
    crate::network::watch(wifi.clone(), incoming_tx.clone());
    daemon.set_services(Services {
        wifi,
        scripts: hooks.scripts.unwrap_or_else(|| Arc::new(NoScripts)),
        #[cfg(target_os = "linux")]
        scripts_dir: crate::platform::linux::scripts::dir(),
        #[cfg(not(target_os = "linux"))]
        scripts_dir: crate::setup::find_scripts_dir(),
        input,
        jobs: Some(incoming_tx.clone()),
        network: Arc::new(crate::jellyfin::RealNetwork),
        http_get: launcher_core::weather::http_get,
        keyboard: hooks.keyboard.unwrap_or_else(|| Arc::new(NoSystemKeyboard)),
        hand: hooks.hand.unwrap_or_else(|| Arc::new(crate::platform::NoPhoneHand)),
        apps: hooks.apps.unwrap_or_else(|| Arc::new(NoAppScan)),
        microphones: hooks.microphones.unwrap_or_else(|| Arc::new(crate::voice::NoMicrophones)),
        recognizer: crate::voice::default_recognizer(),
        download: Arc::new(voice::download_model),
        update: crate::update::UpdateServices::real(
            hooks.installer.unwrap_or_else(|| Arc::new(crate::update::NoInstaller)),
        ),
        media,
        radio: Arc::new(crate::radio::Directory::new(Box::new(crate::radio::RealNetwork))),
        player: crate::player::Player::new(
            hooks.hidden_process.unwrap_or_else(|| Arc::new(NoHiddenProcess)),
            Arc::new(crate::player::find_mpv),
            // Laptop test mode makes no sound.
            std::env::var_os("TV_LAUNCHER_LAPTOP_TEST").is_some(),
        ),
        sounds: hooks.sounds.unwrap_or_else(|| Arc::new(NoSounds)),
        steam: Arc::new(super::games::find_steam),
        played: hooks.played.unwrap_or_else(|| Arc::new(crate::visualiser::NoPlayedSound)),
    });
    // `incoming_tx` stays alive here, so the loop ends only on `exitToDesktop`.
    run_loop(&mut daemon, &incoming_rx, &clock);
    drop(incoming_tx);
    0
}
