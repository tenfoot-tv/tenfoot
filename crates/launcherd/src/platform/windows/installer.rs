//! Runs Tenfoot's installer silently for the updater (`update::RunInstaller`;
//! owner, 7 December 2026). Needs a device test on the Wyse.
//!
//! `Tenfoot-Setup-x.y.z.exe /S /UPDATE /D=<install folder>`: silent, update
//! mode (stop Tenfoot, keep the previous installer, start Tenfoot again at
//! the end, also when the install fails). It is started detached and outside
//! the daemon's job, so it lives on when the daemon leaves.
//!
//! With `TV_LAUNCHER_LAPTOP_TEST` set nothing runs: a build or test PC never
//! installs anything (CONTRIBUTING.md). No unsafe code.

use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::{Command, Stdio};

use crate::update::{RunInstaller, is_install_folder};

const DETACHED_PROCESS: u32 = 0x0000_0008;
const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
const CREATE_BREAKAWAY_FROM_JOB: u32 = 0x0100_0000;

#[derive(Default)]
pub struct WinInstaller;

impl RunInstaller for WinInstaller {
    fn run(&self, installer: &Path, install_dir: &Path) -> Result<(), String> {
        if std::env::var_os("TV_LAUNCHER_LAPTOP_TEST").is_some() {
            eprintln!(
                "launcherd: laptop test mode: would run {} /S /UPDATE /D={} (not on a test PC)",
                installer.display(),
                install_dir.display()
            );
            return Err("Tenfoot does not install updates in laptop test mode.".into());
        }
        if !is_install_folder(install_dir) {
            return Err("Tenfoot is not in its own install folder, so it cannot update itself.".into());
        }
        let command = |flags: u32| {
            let mut c = Command::new(installer);
            // NSIS wants /D= last and unquoted, even with spaces in the path.
            c.args(["/S", "/UPDATE"])
                .raw_arg(format!("/D={}", install_dir.display()))
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .creation_flags(flags);
            c
        };
        let flags = DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP;
        // Breaking away fails when the daemon's job does not allow it; then
        // the installer still runs, as part of the job.
        command(flags | CREATE_BREAKAWAY_FROM_JOB)
            .spawn()
            .or_else(|_| command(flags).spawn())
            .map(|_| ())
            .map_err(|e| format!("The installer did not start ({e})."))
    }
}
