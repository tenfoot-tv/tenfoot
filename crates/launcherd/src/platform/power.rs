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
    use windows_sys::Win32::Foundation::{CloseHandle, ERROR_NOT_ALL_ASSIGNED, GetLastError};
    use windows_sys::Win32::Security::{
        AdjustTokenPrivileges, LookupPrivilegeValueW, SE_PRIVILEGE_ENABLED, SE_SHUTDOWN_NAME, TOKEN_ADJUST_PRIVILEGES,
        TOKEN_PRIVILEGES, TOKEN_QUERY,
    };
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
    let mut token = std::ptr::null_mut();
    // SAFETY: the pseudo-handle refers to this process and token is an output slot.
    if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_ADJUST_PRIVILEGES | TOKEN_QUERY, &mut token) } == 0 {
        return Err(std::io::Error::last_os_error().to_string());
    }
    let result = (|| {
        let mut requested = TOKEN_PRIVILEGES { PrivilegeCount: 1, ..Default::default() };
        requested.Privileges[0].Attributes = SE_PRIVILEGE_ENABLED;
        // SAFETY: Windows supplies the terminated privilege name. The output LUID lives in the one-entry buffer.
        if unsafe { LookupPrivilegeValueW(std::ptr::null(), SE_SHUTDOWN_NAME, &mut requested.Privileges[0].Luid) } == 0
        {
            return Err(std::io::Error::last_os_error().to_string());
        }
        let mut previous = TOKEN_PRIVILEGES::default();
        let mut size = 0;
        // SAFETY: both buffers hold one privilege. This only enables an existing account right.
        let enabled = unsafe {
            AdjustTokenPrivileges(
                token,
                0,
                &requested,
                std::mem::size_of_val(&previous) as u32,
                &mut previous,
                &mut size,
            )
        };
        // SAFETY: read the calling thread's last error immediately after the adjustment.
        if enabled == 0 || unsafe { GetLastError() } == ERROR_NOT_ALL_ASSIGNED {
            return Err(std::io::Error::last_os_error().to_string());
        }
        // SAFETY: three BOOLEAN values, no pointers, normal sleep with wake events enabled.
        let slept = unsafe { SetSuspendState(0, 0, 0) };
        let error = (slept == 0).then(std::io::Error::last_os_error);
        // SAFETY: restore exactly the previous state returned for this open token, even after a failed sleep.
        if unsafe { AdjustTokenPrivileges(token, 0, &previous, 0, std::ptr::null_mut(), std::ptr::null_mut()) } == 0 {
            return Err(std::io::Error::last_os_error().to_string());
        }
        match error {
            Some(e) => Err(e.to_string()),
            None => Ok(()),
        }
    })();
    // SAFETY: OpenProcessToken succeeded and the handle is no longer used.
    unsafe { CloseHandle(token) };
    result
}

#[cfg(not(windows))]
fn sleep() -> Result<(), String> {
    system_command("suspend")
}

/// The system's own service manager: it lets the person at the screen do
/// this without a password, and asks programs with unsaved work first.
#[cfg(not(windows))]
fn system_command(verb: &str) -> Result<(), String> {
    let out = std::process::Command::new("systemctl")
        .args(["--no-ask-password", verb])
        .stdin(std::process::Stdio::null())
        .output()
        .map_err(|e| format!("systemctl could not start ({e})"))?;
    let said = String::from_utf8_lossy(&out.stderr);
    if out.status.success() { Ok(()) } else { Err(format!("Linux refused to {verb}: {}", said.trim())) }
}

fn restart() -> Result<(), String> {
    #[cfg(windows)]
    return shutdown_command("/r");
    #[cfg(not(windows))]
    system_command("reboot")
}

fn shut_down() -> Result<(), String> {
    #[cfg(windows)]
    return shutdown_command("/s");
    #[cfg(not(windows))]
    system_command("poweroff")
}

#[cfg(windows)]
fn shutdown_command(mode: &str) -> Result<(), String> {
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
