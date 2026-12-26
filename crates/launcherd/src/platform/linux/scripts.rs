//! The setup checks on Linux. Windows runs `scripts/setup/*.ps1`; here the
//! daemon looks for itself and prints the same lines (`setup.rs`: the output
//! contract). It installs nothing yet: a missing program is answered with the
//! system's own command for it, which the person runs.

use std::path::{Path, PathBuf};

use launcher_core::protocol::{ComponentId, ComponentStatus};

use crate::setup::Scripts;

pub struct LinuxScripts;

/// The families of systems Tenfoot is made for, by their package program.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Family {
    /// Debian, Ubuntu and what is built on them.
    Apt,
    Fedora,
    /// Arch and CachyOS.
    Pacman,
    Other,
}

impl Family {
    /// From `/etc/os-release`.
    fn of(release: &str) -> Family {
        let value = |key: &str| {
            let line = release.lines().find_map(|l| l.strip_prefix(key)?.strip_prefix('='))?;
            Some(line.trim_matches('"').to_string())
        };
        let ids = [value("ID"), value("ID_LIKE")].into_iter().flatten().collect::<Vec<_>>().join(" ");
        let is = |names: &[&str]| ids.split_whitespace().any(|id| names.contains(&id));
        if is(&["debian", "ubuntu"]) {
            Family::Apt
        } else if is(&["fedora"]) {
            Family::Fedora
        } else if is(&["arch", "cachyos"]) {
            Family::Pacman
        } else {
            Family::Other
        }
    }

    fn here() -> Family {
        Family::of(&std::fs::read_to_string("/etc/os-release").unwrap_or_default())
    }

    /// How to install `package` (the same name on all of them).
    fn how(self, package: &str) -> String {
        match self {
            Family::Apt => format!("Install it with: sudo apt install {package}"),
            Family::Fedora => format!("Install it with: sudo dnf install {package}"),
            Family::Pacman => format!("Install it with: sudo pacman -S {package}"),
            Family::Other => format!("Install {package} with this computer’s own package program."),
        }
    }
}

const NO_INSTALLS: &str = "Tenfoot cannot install programs on Linux yet. Install them with this computer’s own app \
store, then add them under Apps on this PC.";

fn status(id: ComponentId, found: bool, detail: String) -> ComponentStatus {
    let detail = Some(detail).filter(|d| !d.is_empty());
    ComponentStatus { id, present: found, detail, path: None, download_mb: None, installers: Vec::new() }
}

/// The kernel's graphics driver behind a screen (`i915`, `amdgpu`).
fn graphics_driver(drm: &Path) -> Option<String> {
    let cards = std::fs::read_dir(drm).ok()?.flatten();
    let mut drivers: Vec<String> = cards
        .filter_map(|card| std::fs::canonicalize(card.path().join("device").join("driver")).ok())
        .filter_map(|driver| Some(driver.file_name()?.to_str()?.to_string()))
        // The picture the firmware left on: no real driver.
        .filter(|name| !["simple-framebuffer", "simpledrm", "efi-framebuffer"].contains(&name.as_str()))
        .collect();
    drivers.sort();
    drivers.into_iter().next()
}

fn check() -> Vec<ComponentStatus> {
    let family = Family::here();
    let (browsers, too_old) = crate::supervisor::find_browsers();
    let mut names: Vec<&str> = browsers.keys().map(|kind| launcher_core::browsers::kind_name(*kind)).collect();
    names.sort_unstable();
    let browser = match (names.is_empty(), too_old.is_empty()) {
        (false, _) => names.join(", "),
        (true, true) => family.how("firefox"),
        (true, false) => "The one here is too old for streaming sites. Update this computer.".into(),
    };
    let mpv = crate::player::find_mpv().is_some();
    let driver = graphics_driver(Path::new("/sys/class/drm"));
    vec![
        status(ComponentId::Browser, !names.is_empty(), browser),
        status(ComponentId::Mpv, mpv, if mpv { String::new() } else { family.how("mpv") }),
        status(ComponentId::GraphicsDriver, driver.is_some(), driver.unwrap_or_default()),
    ]
}

impl Scripts for LinuxScripts {
    fn run(&self, script: &Path, _: &[String], line: &mut dyn FnMut(&str)) -> Result<i32, String> {
        let name = script.file_name().and_then(|n| n.to_str()).unwrap_or_default();
        if name == "Test-Components.ps1" {
            line(&serde_json::to_string(&check()).map_err(|e| e.to_string())?);
            return Ok(0);
        }
        line(&format!("RESULT: {}", serde_json::json!({ "ok": false, "message": NO_INSTALLS })));
        Ok(1)
    }

    fn open(&self, target: &str) -> Result<(), String> {
        if !target.starts_with("https://") {
            return Err("Linux keeps this in its own settings.".into());
        }
        let ran = std::process::Command::new("xdg-open").arg(target).spawn();
        let mut child = ran.map_err(|e| format!("the browser could not be opened ({e})"))?;
        // It ends at once; waiting for it leaves no dead process behind.
        let _ = std::thread::Builder::new().name("open".into()).spawn(move || child.wait());
        Ok(())
    }
}

/// Stands for the scripts' folder, which Linux has not: the checks above are
/// part of the daemon.
pub fn dir() -> Option<PathBuf> {
    Some(PathBuf::from("setup"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_command_fits_the_system() {
        let how = |release: &str| Family::of(release).how("mpv");
        assert_eq!(how("NAME=Debian\nID=debian\n"), "Install it with: sudo apt install mpv");
        assert_eq!(how("ID=linuxmint\nID_LIKE=\"ubuntu debian\"\n"), "Install it with: sudo apt install mpv");
        assert_eq!(how("ID=fedora\n"), "Install it with: sudo dnf install mpv");
        assert_eq!(how("ID=cachyos\nID_LIKE=arch\n"), "Install it with: sudo pacman -S mpv");
        assert!(how("ID=void\n").contains("own package program"));
        assert!(how("").contains("own package program"));
    }

    #[test]
    fn the_check_reads_like_the_scripts_and_an_install_says_why_not() {
        let list = crate::setup::system_check(&LinuxScripts, dir().as_deref()).unwrap();
        let ids: Vec<ComponentId> = list.iter().map(|c| c.id).collect();
        assert_eq!(ids, [ComponentId::Browser, ComponentId::Mpv, ComponentId::GraphicsDriver]);
        assert!(list.iter().all(|c| c.installers.is_empty()));
        let choice = launcher_core::protocol::InstallChoice::Mpv;
        let answer = crate::setup::install(&LinuxScripts, dir().as_deref(), choice, &mut |_| {});
        assert!(!answer.ok && answer.message.contains("own app store"), "{answer:?}");
    }
}
