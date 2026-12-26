//! The apps already on this computer, for "Add an app": every menu entry
//! (`.desktop`) and the loose AppImage files. Read only: nothing is started,
//! not even to learn its name.
//!
//! Every way of installing writes menu entries (apt, dnf, pacman, the AUR,
//! Flatpak, Snap), so no package manager is asked and none has to be there.
//! The same app from two sources is listed twice, with the source after the
//! name; an entry in the person's own folder replaces the system's of the
//! same name, as in every Linux menu.

use std::collections::BTreeMap;
use std::io::Read;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use launcher_core::desktop_entry::{self, DesktopEntry};
use launcher_core::protocol::{InstalledApp, InstalledKind};

use crate::platform::AppScan;

/// How deep the menu folders are walked.
const DEPTH: usize = 3;
/// Where people keep AppImage files (AppImageLauncher and Gear Lever use the
/// first two). Not Downloads: a file somebody just downloaded is not an app
/// they chose to have.
const APPIMAGE_FOLDERS: [&str; 3] = ["Applications", "AppImages", ".local/bin"];

/// Where to look: the system's folders, or a test's.
pub struct LinuxAppScan {
    /// The `share` folders, best first.
    pub data: Vec<PathBuf>,
    pub home: Option<PathBuf>,
    pub path: Vec<PathBuf>,
    pub languages: Vec<String>,
    pub desktops: Vec<String>,
}

impl LinuxAppScan {
    pub fn from_env() -> LinuxAppScan {
        let text = |name: &str| std::env::var(name).ok().filter(|v| !v.is_empty());
        let locale = ["LC_ALL", "LC_MESSAGES", "LANG"].iter().find_map(|v| text(v)).unwrap_or_default();
        LinuxAppScan {
            data: desktop_entry::data_folders(|v| std::env::var_os(v)),
            home: std::env::var_os("HOME").map(PathBuf::from),
            path: std::env::var_os("PATH").map(|p| std::env::split_paths(&p).collect()).unwrap_or_default(),
            languages: desktop_entry::languages(&locale),
            desktops: text("XDG_CURRENT_DESKTOP").map(|d| d.split(':').map(Into::into).collect()).unwrap_or_default(),
        }
    }

    /// A program by name (in PATH) or by its whole path.
    fn program(&self, name: &str) -> Option<PathBuf> {
        let runs = |p: &PathBuf| p.metadata().is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0);
        if name.contains('/') {
            return Some(PathBuf::from(name)).filter(runs);
        }
        self.path.iter().filter(|d| d.is_absolute()).map(|d| d.join(name)).find(runs)
    }

    /// Every menu entry by its ID; the first folder that has an ID wins, also
    /// when it only says "hidden".
    fn entries(&self) -> Vec<(PathBuf, DesktopEntry)> {
        let mut files = BTreeMap::new();
        for folder in &self.data {
            walk(&folder.join("applications"), "", DEPTH, &mut files);
        }
        files
            .into_values()
            .filter_map(|file| {
                let text = std::fs::read_to_string(&file).ok()?;
                Some((file, DesktopEntry::parse(&text, &self.languages)?))
            })
            .collect()
    }

    fn appimages(&self) -> Vec<PathBuf> {
        let mut found = Vec::new();
        for folder in self.home.iter().flat_map(|h| APPIMAGE_FOLDERS.map(|f| h.join(f))) {
            let Ok(files) = std::fs::read_dir(folder) else { continue };
            found.extend(files.filter_map(Result::ok).map(|f| f.path()).filter(|f| is_appimage(f)));
        }
        found.sort();
        found
    }
}

fn walk(dir: &Path, prefix: &str, depth: usize, found: &mut BTreeMap<String, PathBuf>) {
    let Ok(files) = std::fs::read_dir(dir) else { return };
    for file in files.filter_map(Result::ok) {
        let (path, name) = (file.path(), file.file_name());
        let Some(name) = name.to_str() else { continue };
        if path.is_dir() {
            if depth > 0 {
                walk(&path, &format!("{prefix}{name}-"), depth - 1, found);
            }
        } else if name.ends_with(".desktop") {
            found.entry(format!("{prefix}{name}")).or_insert(path);
        }
    }
}

/// An AppImage says so in its first bytes (`AI` and its type, 1 or 2).
fn is_appimage(file: &Path) -> bool {
    // Only plain files: opening a pipe would wait for ever.
    if !file.metadata().is_ok_and(|m| m.is_file()) {
        return false;
    }
    let mut head = [0u8; 11];
    std::fs::File::open(file).and_then(|mut f| f.read_exact(&mut head)).is_ok()
        && head.starts_with(b"\x7fELF")
        && matches!(&head[8..], [b'A', b'I', 1 | 2])
}

/// `Example_Player-1.2.3-x86_64.AppImage` -> `Example Player`.
fn appimage_name(file: &Path) -> String {
    let stem = file.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let noise = |word: &str| {
        let w = word.trim_start_matches(['v', 'V']);
        w.starts_with(|c: char| c.is_ascii_digit())
            || ["x86", "amd64", "aarch64", "arm64", "linux"].contains(&word.to_ascii_lowercase().as_str())
    };
    let words: Vec<&str> = stem.split(['-', '_', ' ']).filter(|w| !w.is_empty()).collect();
    let kept = words.iter().skip(1).position(|w| noise(w)).map_or(words.len(), |at| at + 1);
    if words.is_empty() { stem } else { words[..kept].join(" ") }
}

fn source(file: &Path) -> &'static str {
    let path = file.to_string_lossy();
    if path.contains("/flatpak/exports/") {
        "Flatpak"
    } else if path.starts_with("/var/lib/snapd/") {
        "Snap"
    } else if path.ends_with(".desktop") {
        "System"
    } else {
        "AppImage"
    }
}

/// Tenfoot does not list itself.
fn is_tenfoot(entry: &DesktopEntry) -> bool {
    let program = entry.command(Path::new("")).and_then(|c| c.into_iter().next()).unwrap_or_default();
    matches!(Path::new(&program).file_name().and_then(|n| n.to_str()), Some("tenfoot" | "launcherd"))
}

impl AppScan for LinuxAppScan {
    fn installed(&self) -> (Vec<InstalledApp>, Option<String>) {
        let mut found: Vec<(String, PathBuf)> = Vec::new();
        let mut started_by_entries = Vec::new();
        for (file, entry) in self.entries() {
            let there = entry.try_exec.as_deref().is_none_or(|p| self.program(p).is_some());
            if !entry.listed(&self.desktops) || !there || is_tenfoot(&entry) {
                continue;
            }
            started_by_entries.extend(entry.command(&file).unwrap_or_default());
            found.push((entry.name.trim().to_string(), file));
        }
        let mut locked = Vec::new();
        for file in self.appimages() {
            // One with a menu entry of its own is already in the list.
            if started_by_entries.iter().any(|word| Path::new(word) == file) {
                continue;
            }
            let name = appimage_name(&file);
            if self.program(&file.to_string_lossy()).is_some() { found.push((name, file)) } else { locked.push(name) }
        }
        let mut count: BTreeMap<String, usize> = BTreeMap::new();
        for (name, _) in &found {
            *count.entry(name.to_lowercase()).or_default() += 1;
        }
        let apps = found
            .into_iter()
            .filter_map(|(name, file)| {
                let twice = count.get(&name.to_lowercase()).is_some_and(|n| *n > 1);
                let name = if twice { format!("{name} ({})", source(&file)) } else { name };
                Some(InstalledApp { name, kind: InstalledKind::Shortcut, target: file.to_str()?.to_string() })
            })
            .collect();
        let message = (!locked.is_empty()).then(|| {
            format!("Not allowed to run yet: {}. Turn on \"run as a program\" for the file first.", locked.join(", "))
        });
        (apps, message)
    }

    /// A path, a menu entry's ID (`vlc.desktop`), or a program's name. Paths
    /// with Windows' `%VARIABLES%` are not for this system.
    fn find_program(&self, paths: &[String]) -> Option<String> {
        let found = paths.iter().filter(|p| !p.contains(['%', '\\'])).find_map(|p| {
            if p.ends_with(".desktop") && !p.contains('/') {
                return self.data.iter().map(|d| d.join("applications").join(p)).find(|f| f.is_file());
            }
            self.program(p)
        })?;
        found.to_str().map(str::to_string)
    }

    fn known_store_app(&self, _: &str) -> Option<bool> {
        Some(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Pc(PathBuf, LinuxAppScan);

    impl Pc {
        fn new(name: &str) -> Pc {
            let root = std::env::temp_dir().join(format!("tenfoot-apps-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&root);
            let scan = LinuxAppScan {
                data: vec![
                    root.join("home/.local/share"),
                    root.join("usr/share"),
                    root.join("var/lib/flatpak/exports/share"),
                ],
                home: Some(root.join("home")),
                path: vec![root.join("usr/bin")],
                languages: Vec::new(),
                desktops: vec!["Openbox".into()],
            };
            Pc(root, scan)
        }
        fn write(&self, path: &str, bytes: &[u8], mode: u32) {
            let file = self.0.join(path);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(&file, bytes).unwrap();
            std::fs::set_permissions(&file, std::fs::Permissions::from_mode(mode)).unwrap();
        }
        fn entry(&self, path: &str, name: &str, extra: &str) {
            let text = format!("[Desktop Entry]\nType=Application\nName={name}\nExec=run\n{extra}\n");
            self.write(path, text.as_bytes(), 0o644);
        }
        fn names(&self) -> Vec<String> {
            let mut names: Vec<String> = self.1.installed().0.into_iter().map(|a| a.name).collect();
            names.sort();
            names
        }
    }

    impl Drop for Pc {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    const APPIMAGE: &[u8] = b"\x7fELF\x02\x01\x01\x00AI\x02\x00\x00\x00";

    #[test]
    fn lists_apps_from_every_source_and_says_which_when_twice() {
        let pc = Pc::new("sources");
        pc.entry("usr/share/applications/vlc.desktop", "VLC", "");
        pc.entry("usr/share/applications/kde/org.x.Game.desktop", "Game", "");
        pc.entry("var/lib/flatpak/exports/share/applications/org.videolan.VLC.desktop", "VLC", "");
        pc.write("home/Applications/Example_Player-1.2-x86_64.AppImage", APPIMAGE, 0o755);
        assert_eq!(pc.names(), ["Example Player", "Game", "VLC (Flatpak)", "VLC (System)"]);
    }

    #[test]
    fn leaves_out_what_is_not_an_app_here() {
        let pc = Pc::new("not-apps");
        pc.entry("usr/share/applications/a.desktop", "Settings page", "NoDisplay=true");
        pc.entry("usr/share/applications/b.desktop", "Removed program", "TryExec=gone");
        pc.entry("usr/share/applications/c.desktop", "Here", "TryExec=here");
        pc.write("usr/bin/here", b"", 0o755);
        pc.entry("usr/share/applications/d.desktop", "Monitor", "Terminal=true");
        pc.entry("usr/share/applications/e.desktop", "GNOME part", "OnlyShowIn=GNOME;");
        pc.write("usr/share/applications/f.desktop", b"broken", 0o644);
        pc.write("home/Applications/notes.txt", b"hello", 0o755);
        assert_eq!(pc.names(), ["Here"]);
    }

    /// The person hid an app in their own menu: it stays hidden here too.
    #[test]
    fn the_persons_own_entry_wins() {
        let pc = Pc::new("own");
        pc.entry("usr/share/applications/a.desktop", "A", "");
        pc.entry("home/.local/share/applications/a.desktop", "A", "Hidden=true");
        pc.entry("usr/share/applications/b.desktop", "B", "");
        pc.entry("home/.local/share/applications/b.desktop", "My B", "");
        assert_eq!(pc.names(), ["My B"]);
    }

    #[test]
    fn an_appimage_needs_permission_and_is_listed_once() {
        let pc = Pc::new("appimage");
        pc.write("home/AppImages/Locked-2.0.AppImage", APPIMAGE, 0o644);
        pc.write("home/AppImages/Integrated.AppImage", APPIMAGE, 0o755);
        let image = pc.0.join("home/AppImages/Integrated.AppImage");
        let text = format!("[Desktop Entry]\nType=Application\nName=Integrated\nExec=\"{}\" %U\n", image.display());
        pc.write("home/.local/share/applications/i.desktop", text.as_bytes(), 0o644);
        let (apps, message) = pc.1.installed();
        assert_eq!(apps.iter().map(|a| a.name.as_str()).collect::<Vec<_>>(), ["Integrated"]);
        assert!(message.unwrap().contains("Locked"));
    }

    #[test]
    fn finds_a_program_by_entry_name_or_path() {
        let pc = Pc::new("find");
        pc.entry("usr/share/applications/vlc.desktop", "VLC", "");
        pc.write("usr/bin/kodi", b"", 0o755);
        let find = |p: &str| pc.1.find_program(&[r"%ProgramFiles%\VLC\vlc.exe".into(), p.into()]);
        assert_eq!(find("vlc.desktop"), pc.0.join("usr/share/applications/vlc.desktop").to_str().map(Into::into));
        assert_eq!(find("kodi"), pc.0.join("usr/bin/kodi").to_str().map(Into::into));
        assert_eq!(find("nothing.desktop"), None);
    }

    #[test]
    fn appimage_names_lose_version_and_machine() {
        for (file, name) in [
            ("RetroArch-Linux-x86_64.AppImage", "RetroArch"),
            ("Jellyfin Media Player.AppImage", "Jellyfin Media Player"),
            ("app_v2.1.AppImage", "app"),
            ("2048.AppImage", "2048"),
        ] {
            assert_eq!(appimage_name(Path::new(file)), name);
        }
    }
}
