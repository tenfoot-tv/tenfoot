//! The phone remote's one Windows Firewall rule.
//!
//! The phone page listens on the home network, which Windows Firewall blocks
//! until it is allowed, and its own "allow" popup needs a mouse and may hide
//! behind Tenfoot. So the first time the remote is turned on, Tenfoot asks
//! Windows (one UAC question) to add a single rule: incoming TCP to this
//! program, on Private (home) networks only, never Public ones.

#![allow(unsafe_code)] // ShellExecuteExW only; the block has a SAFETY comment.

use std::os::windows::process::CommandExt;
use std::process::Command;

use windows_sys::Win32::Foundation::CloseHandle;
use windows_sys::Win32::System::Threading::{INFINITE, WaitForSingleObject};
use windows_sys::Win32::UI::Shell::{SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW};
use windows_sys::Win32::UI::WindowsAndMessaging::SW_HIDE;

const RULE: &str = "Tenfoot phone remote";
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

/// The words `netsh` gets to add the rule for `program`.
fn add_rule_args(program: &str) -> String {
    format!(
        "advfirewall firewall add rule name=\"{RULE}\" dir=in action=allow program=\"{program}\" protocol=TCP profile=private enable=yes"
    )
}

/// Whether the rule is there already (a read-only question to Windows).
pub fn phone_rule_present() -> bool {
    Command::new("netsh")
        .args(["advfirewall", "firewall", "show", "rule", &format!("name={RULE}")])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .is_ok_and(|out| out.status.success())
}

/// Asks Windows once (UAC) to add the rule, on a thread of its own so nothing
/// waits for the answer. Without the rule the phone simply can't connect, and
/// the Phone remote screen says how to allow it by hand.
pub fn ask_for_phone_rule() {
    let _ = std::thread::Builder::new().name("phone-firewall".into()).spawn(|| {
        if phone_rule_present() {
            return;
        }
        let Ok(program) = std::env::current_exe() else { return };
        let (verb, file, args) = (wide("runas"), wide("netsh.exe"), wide(&add_rule_args(&program.to_string_lossy())));
        // SAFETY: SHELLEXECUTEINFOW is plain data with cbSize set; the strings
        // outlive the call. The process handle it returns is waited on and closed.
        unsafe {
            let mut info: SHELLEXECUTEINFOW = std::mem::zeroed();
            info.cbSize = std::mem::size_of::<SHELLEXECUTEINFOW>() as u32;
            info.fMask = SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC;
            info.lpVerb = verb.as_ptr();
            info.lpFile = file.as_ptr();
            info.lpParameters = args.as_ptr();
            info.nShow = SW_HIDE;
            if ShellExecuteExW(&mut info) != 0 && !info.hProcess.is_null() {
                WaitForSingleObject(info.hProcess, INFINITE);
                CloseHandle(info.hProcess);
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_rule_is_for_this_program_on_home_networks_only() {
        let args = add_rule_args(r"C:\Program Files\Tenfoot\launcherd.exe");
        assert!(args.contains(r#"program="C:\Program Files\Tenfoot\launcherd.exe""#));
        assert!(args.contains("profile=private"), "never Public networks");
        assert!(args.contains("dir=in") && args.contains("protocol=TCP"));
        assert!(!args.contains("profile=public") && !args.contains("profile=any"));
    }
}
