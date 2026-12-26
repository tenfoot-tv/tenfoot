//! `SessionControl` for Linux: starting with the computer. On a computer that
//! is also used for other things, an autostart entry in the person's own
//! folder (`~/.config/autostart`), which every desktop reads. A TV box starts
//! the Tenfoot session itself instead: that comes with the package, not from
//! here, because it needs the administrator.
//!
//! The status says `RunKey` for the autostart entry: it is the same idea (a
//! line in the person's own settings), and the protocol stays as it is.

use std::path::{Path, PathBuf};

use launcher_core::desktop_entry::DesktopEntry;
use launcher_core::protocol::{AutolaunchMethod, AutolaunchStatus, ShellMethod};

use crate::platform::{SessionControl, SystemFacts};

const FILE: &str = "tenfoot.desktop";
const NO_SHELL: &str =
    "On Linux, choose the Tenfoot session on the sign-in screen to start Tenfoot instead of the desktop.";

pub struct LinuxSession {
    /// `~/.config/autostart`; `None` without a home folder.
    pub folder: Option<PathBuf>,
}

impl LinuxSession {
    pub fn from_env() -> LinuxSession {
        let set = |name: &str| std::env::var_os(name).filter(|v| !v.is_empty()).map(PathBuf::from);
        let config = set("XDG_CONFIG_HOME").filter(|p| p.is_absolute()).or_else(|| Some(set("HOME")?.join(".config")));
        LinuxSession { folder: config.map(|c| c.join("autostart")) }
    }

    fn file(&self) -> Result<PathBuf, String> {
        self.folder.as_ref().map(|f| f.join(FILE)).ok_or_else(|| "HOME is not set".to_string())
    }
}

/// One word of an `Exec` line, quoted as the specification asks: a backslash
/// is written twice for the file's own escapes, a percent sign twice for its codes.
fn quoted(word: &str) -> String {
    let mut out = String::from("\"");
    for c in word.chars() {
        match c {
            '\\' => out.push_str(r"\\\\"),
            '"' | '`' | '$' => {
                out.push_str(r"\\");
                out.push(c);
            }
            '%' => out.push_str("%%"),
            _ => out.push(c),
        }
    }
    out.push('"');
    out
}

fn entry(daemon: &Path) -> Result<String, String> {
    let path = daemon.to_str().filter(|p| !p.contains(['\n', '\r'])).ok_or("Tenfoot's folder has an unusual name")?;
    Ok(format!(
        "[Desktop Entry]\nType=Application\nName=Tenfoot\nComment=Start Tenfoot when you sign in\nExec={}\nTerminal=false\n",
        quoted(path)
    ))
}

impl SessionControl for LinuxSession {
    fn autolaunch(&self) -> AutolaunchStatus {
        let text = self.file().ok().and_then(|f| std::fs::read_to_string(f).ok()).unwrap_or_default();
        // A desktop's own settings switch an entry off without removing it.
        let off = text.lines().any(|l| matches!(l.trim(), "Hidden=true" | "X-GNOME-Autostart-enabled=false"));
        let enabled = !off && DesktopEntry::parse(&text, &[]).is_some();
        let method = if enabled { AutolaunchMethod::RunKey } else { AutolaunchMethod::None };
        AutolaunchStatus { enabled, method, auto_sign_in: None }
    }

    fn enable_autolaunch(&mut self, daemon: &Path) -> Result<AutolaunchMethod, String> {
        let (file, text) = (self.file()?, entry(daemon)?);
        let write = || {
            std::fs::create_dir_all(file.parent().unwrap_or(Path::new("/")))?;
            // Whole or not at all: a half-written entry would be ignored in silence.
            let new = file.with_extension("new");
            std::fs::write(&new, text)?;
            std::fs::rename(&new, &file)
        };
        write().map_err(|e| format!("{} could not be written ({e})", file.display()))?;
        Ok(AutolaunchMethod::RunKey)
    }

    fn disable_autolaunch(&mut self) -> Result<(), String> {
        let file = self.file()?;
        match std::fs::remove_file(&file) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                Err(format!("{} could not be removed ({e})", file.display()))
            }
            _ => Ok(()),
        }
    }

    fn open_sign_in_settings(&mut self) -> Result<(), String> {
        Err("Signing in by itself is set up in this computer's own settings, under Users.".into())
    }

    fn facts(&self) -> SystemFacts {
        SystemFacts::default()
    }

    fn shell(&self, _: ShellMethod) -> Result<Option<String>, String> {
        Ok(None)
    }

    fn set_shell(&mut self, _: ShellMethod, command: Option<&str>) -> Result<(), String> {
        if command.is_some() { Err(NO_SHELL.into()) } else { Ok(()) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn on_off_and_switched_off_by_the_desktop() {
        let root = std::env::temp_dir().join(format!("tenfoot-autostart-{}", std::process::id()));
        let mut s = LinuxSession { folder: Some(root.join("autostart")) };
        assert!(!s.autolaunch().enabled);
        s.disable_autolaunch().unwrap();
        let daemon = Path::new(r#"/opt/ten foot/100% "a$b\c/launcherd"#);
        assert_eq!(s.enable_autolaunch(daemon), Ok(AutolaunchMethod::RunKey));
        assert!(s.autolaunch().enabled);
        let file = root.join("autostart").join(FILE);
        let text = std::fs::read_to_string(&file).unwrap();
        let command = DesktopEntry::parse(&text, &[]).unwrap().command(&file).unwrap();
        assert_eq!(command, [daemon.to_str().unwrap()], "the path comes back as it was");
        std::fs::write(&file, format!("{text}Hidden=true\n")).unwrap();
        assert!(!s.autolaunch().enabled);
        s.disable_autolaunch().unwrap();
        assert!(!file.exists());
        std::fs::remove_dir_all(&root).unwrap();
        assert!(LinuxSession { folder: None }.enable_autolaunch(daemon).is_err());
    }
}
