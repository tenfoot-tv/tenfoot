//! Installs an update through the package's own `install-update`, which runs as root and checks everything
//! again (`update/apply.rs`). Other than on Windows, the files can be replaced while Tenfoot runs: the daemon waits
//! for the install, then leaves and becomes the new version, so the Tenfoot session goes on.
//!
//! With `TV_LAUNCHER_LAPTOP_TEST` set nothing runs. Needs device test.

use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};

use crate::update::{RunInstaller, apply};

/// Where the package puts Tenfoot.
const INSTALLED: &str = "/usr/lib/tenfoot";

/// The files were replaced: this process is the old version.
static REPLACED: AtomicBool = AtomicBool::new(false);

pub struct DebInstaller;

impl RunInstaller for DebInstaller {
    fn waits(&self) -> bool {
        true
    }

    fn run(&self, installer: &Path, install_dir: &Path) -> Result<(), String> {
        if std::env::var_os("TV_LAUNCHER_LAPTOP_TEST").is_some() {
            return Err("Tenfoot does not install updates in laptop test mode.".into());
        }
        if install_dir != Path::new(INSTALLED) {
            return Err("This Tenfoot was not installed from its package, so it cannot update itself.".into());
        }
        let mut command = Command::new("pkexec");
        // It never asks for a password: the package allows the person at the screen, or the update does not run.
        command.arg("--disable-internal-agent").arg(install_dir.join("install-update"));
        if installer.starts_with(apply::KEPT) {
            command.arg("--back");
        } else {
            command.arg(installer.parent().ok_or("The update has no folder.")?);
        }
        let out = command.stdin(Stdio::null()).output().map_err(|e| {
            eprintln!("MISSING: pkexec ({e})  How to fix: sudo apt install pkexec");
            "Tenfoot needs the pkexec package to update itself.".to_string()
        })?;
        if out.status.success() {
            REPLACED.store(true, Ordering::Relaxed);
            return Ok(());
        }
        let said = String::from_utf8_lossy(&out.stderr);
        eprintln!("launcherd: install-update: {}", said.trim());
        Err(match out.status.code() {
            // pkexec's own answers: not allowed, and could not ask.
            Some(126 | 127) => {
                "Linux did not let Tenfoot install the update. Sign in at this screen, not from another computer, and try again."
                    .into()
            }
            _ => said.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("The update did not install.").trim().into(),
        })
    }
}

/// After an install: this process becomes the new version. Returns false when nothing was replaced, and true when
/// the new version could not start.
pub fn start_the_new_version() -> bool {
    if REPLACED.load(Ordering::Relaxed) {
        let e = Command::new(Path::new(INSTALLED).join("launcherd")).exec();
        eprintln!("launcherd: the new version could not start ({e})");
        return true;
    }
    false
}
