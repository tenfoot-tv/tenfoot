//! `launcherd` entry point. The run loop (snapshot every 500 ms, state machine,
//! watchdog, feature C, IPC) is in `supervisor.rs`; `launcherd --check` prints
//! what is missing on this computer and exits.
//!
//! A release build is a GUI-subsystem program, so no console window flashes
//! at sign-in; when started from a console (`launcherd --check`), it attaches
//! to that console to print. `launcherctl` stays a console program.
//! Only one launcherd runs per session: in shell mode both the scheduled task
//! and the shell value start it, and the second copy leaves quietly.
//! The Windows calls behind both are in `platform/windows/process.rs` (rule 9).
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    #[cfg(windows)]
    if !launcherd::platform::windows::process::attach_parent_console()
        && let Some(paths) = launcher_core::config::ConfigPaths::from_env()
    {
        launcherd::platform::windows::process::log_to_file_without_console(&paths.logs_dir());
    }
    let started = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    eprintln!("launcherd {} starting (Unix time {started})", env!("CARGO_PKG_VERSION"));
    #[cfg(windows)]
    if !launcherd::platform::windows::process::first_instance() {
        println!("launcherd is already running; this copy exits.");
        std::process::exit(0);
    }

    #[cfg(windows)]
    let hooks = launcherd::supervisor::Hooks {
        start_input: Some(launcherd::input::daemon_hook()),
        session: Some(launcherd::session::daemon_handler()),
        start_pipes: Some(Box::new(|incoming, outbox| {
            if let Err(e) = launcherd::ipc::pipe::start(incoming, outbox) {
                eprintln!("launcherd: could not open the launcher pipes ({e}); the TV screen cannot reach the daemon");
                std::process::exit(1);
            }
        })),
        scripts: Some(std::sync::Arc::new(launcherd::platform::windows::scripts::HiddenPowerShell)),
        network: Some(std::sync::Arc::new(launcherd::platform::windows::network::WinNetwork::new())),
        keyboard: Some(std::sync::Arc::new(launcherd::platform::windows::keyboard::WinSystemKeyboard)),
        hand: Some(std::sync::Arc::new(launcherd::platform::windows::hand::WinHand)),
        apps: Some(std::sync::Arc::new(launcherd::platform::windows::apps::WinAppScan::default())),
        microphones: Some(std::sync::Arc::new(launcherd::voice::microphone::CpalMicrophones)),
        installer: Some(std::sync::Arc::new(launcherd::platform::windows::installer::WinInstaller)),
        media: Some(std::sync::Arc::new(launcherd::platform::windows::media::WinMediaSessions::new())),
        played: Some(std::sync::Arc::new(launcherd::voice::microphone::CpalPlayedSound)),
        sounds: Some(std::sync::Arc::new(launcherd::platform::windows::sounds::WinSounds)),
        hidden_process: Some(std::sync::Arc::new(
            launcherd::platform::windows::hidden_process::WinHiddenProcess::default(),
        )),
    };
    #[cfg(target_os = "linux")]
    launcherd::platform::linux::installer::finish_a_cut_off_install();

    #[cfg(target_os = "linux")]
    let hooks = launcherd::supervisor::Hooks {
        start_pipes: Some(Box::new(|incoming, outbox| {
            if let Err(e) = launcherd::ipc::pipe::start(incoming, outbox) {
                eprintln!(
                    "launcherd: could not open the launcher sockets ({e}); the TV screen cannot reach the daemon"
                );
                std::process::exit(1);
            }
        })),
        start_input: Some(launcherd::input::daemon_hook()),
        session: Some(launcherd::session::daemon_handler()),
        network: Some(std::sync::Arc::new(launcherd::platform::linux::network::LinuxNetwork)),
        media: Some(std::sync::Arc::new(launcherd::platform::linux::media::LinuxMediaSessions::default())),
        sounds: Some(std::sync::Arc::new(launcherd::platform::linux::media::LinuxSounds)),
        apps: Some(std::sync::Arc::new(launcherd::platform::linux::apps::LinuxAppScan::from_env())),
        hidden_process: Some(std::sync::Arc::new(
            launcherd::platform::linux::hidden_process::LinuxHiddenProcess::default(),
        )),
        scripts: Some(std::sync::Arc::new(launcherd::platform::linux::scripts::LinuxScripts)),
        keyboard: Some(std::sync::Arc::new(launcherd::platform::linux::keyboard::LinuxSystemKeyboard::default())),
        hand: Some(std::sync::Arc::new(launcherd::platform::linux::hand::LinuxHand::default())),
        microphones: Some(std::sync::Arc::new(launcherd::platform::linux::sound::LinuxMicrophones)),
        played: Some(std::sync::Arc::new(launcherd::platform::linux::sound::LinuxPlayedSound)),
        installer: Some(std::sync::Arc::new(launcherd::platform::linux::installer::DebInstaller)),
    };
    #[cfg(not(any(windows, target_os = "linux")))]
    let hooks = launcherd::supervisor::Hooks::default();
    let code = launcherd::supervisor::run_daemon_with(std::env::args().skip(1).collect(), hooks);
    #[cfg(target_os = "linux")]
    if launcherd::platform::linux::installer::start_the_new_version() {
        // An error, so the Tenfoot session tries again instead of signing out.
        std::process::exit(1);
    }
    std::process::exit(code);
}
