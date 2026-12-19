//! The supervisor is the only caller. Never force apps with unsaved work to close.
use launcher_core::protocol::PowerAction;

pub fn request(action: PowerAction, laptop: bool) -> Result<(), String> {
    if laptop || std::env::var_os("TV_LAUNCHER_LAPTOP_TEST").is_some() {
        eprintln!("Laptop test: would request {action:?}");
        return Ok(());
    }
    match action {
        PowerAction::Sleep => sleep(),
        PowerAction::Restart => restart(),
        PowerAction::ShutDown => shut_down(),
        PowerAction::Close => Err("Closing Tenfoot is a session action.".into()),
    }
}

#[cfg(windows)]
#[allow(unsafe_code)] // PowrProf, documented below.
fn sleep() -> Result<(), String> {
    #[link(name = "PowrProf")]
    unsafe extern "system" {
        fn SetSuspendState(hibernate: u8, force: u8, disable_wake: u8) -> u8;
    }
    // SAFETY: three BOOLEAN values, no pointers, normal sleep with wake events enabled.
    if unsafe { SetSuspendState(0, 0, 0) } == 0 {
        return Err(std::io::Error::last_os_error().to_string());
    }
    Ok(())
}

#[cfg(not(windows))]
fn sleep() -> Result<(), String> {
    Err("Sleep needs Windows.".into())
}

fn restart() -> Result<(), String> {
    shutdown_command("/r")
}

fn shut_down() -> Result<(), String> {
    shutdown_command("/s")
}

fn shutdown_command(mode: &str) -> Result<(), String> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let root = std::env::var_os("SystemRoot").ok_or("Missing Windows folder")?;
        let status = std::process::Command::new(std::path::PathBuf::from(root).join("System32/shutdown.exe"))
            .args([mode, "/t", "0"])
            .creation_flags(0x08000000)
            .status()
            .map_err(|e| e.to_string())?;
        if status.success() {
            return Ok(());
        }
    }
    Err(format!("Windows refused shutdown {mode}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn laptop_mode_intercepts_every_request_even_close() {
        for action in [PowerAction::Sleep, PowerAction::Restart, PowerAction::ShutDown, PowerAction::Close] {
            assert_eq!(request(action, true), Ok(()));
        }
    }
}
