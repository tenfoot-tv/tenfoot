//! Linux menu entries (`.desktop` files, the freedesktop.org Desktop Entry
//! Specification): what a Start menu shortcut is on Windows. Every way of
//! installing a program writes one (apt, dnf, pacman, the AUR, Flatpak, Snap),
//! so listing apps needs no package manager.
//!
//! Pure reading and checking; the daemon walks the folders and starts programs
//! (`platform/linux/apps.rs`, `platform/linux/processes.rs`).

use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// One `[Desktop Entry]`, only the keys Tenfoot uses.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DesktopEntry {
    pub name: String,
    /// The command line, still quoted and with its `%` codes ([`Self::command`]).
    pub exec: String,
    /// The program that must exist for the entry to count.
    pub try_exec: Option<String>,
    pub working_dir: Option<String>,
    /// An icon name from the theme, or a full path.
    pub icon: Option<String>,
    /// `Type=Application` (links and folders are not apps).
    pub application: bool,
    /// Runs in a terminal window.
    pub terminal: bool,
    /// `Hidden` (deleted) or `NoDisplay` (not for menus).
    pub hidden: bool,
    pub only_show_in: Vec<String>,
    pub not_show_in: Vec<String>,
    pub categories: Vec<String>,
}

impl DesktopEntry {
    /// Reads the main group; `languages` are locale names, best first
    /// (`de_DE`, `de`). `None` when there is no such group or no name.
    pub fn parse(text: &str, languages: &[String]) -> Option<DesktopEntry> {
        let mut entry = DesktopEntry::default();
        let mut inside = false;
        // The place in `languages` of the name kept so far.
        let mut name_rank = usize::MAX;
        for line in text.lines().map(str::trim) {
            if let Some(group) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
                if inside {
                    break;
                }
                inside = group == "Desktop Entry";
                continue;
            }
            if !inside || line.starts_with('#') {
                continue;
            }
            let Some((key, raw)) = line.split_once('=') else { continue };
            let (key, raw) = (key.trim_end(), raw.trim_start());
            let value = || unescape(raw);
            match key {
                "Type" => entry.application = raw == "Application",
                "Exec" => entry.exec = value(),
                "TryExec" => entry.try_exec = Some(value()).filter(|v| !v.is_empty()),
                "Path" => entry.working_dir = Some(value()).filter(|v| !v.is_empty()),
                "Icon" => entry.icon = Some(value()).filter(|v| !v.is_empty()),
                "Terminal" => entry.terminal = raw == "true",
                "Hidden" | "NoDisplay" => entry.hidden |= raw == "true",
                "OnlyShowIn" => entry.only_show_in = list(raw),
                "NotShowIn" => entry.not_show_in = list(raw),
                "Categories" => entry.categories = list(raw),
                "Name" if name_rank == usize::MAX => entry.name = value(),
                _ => {
                    let locale = key.strip_prefix("Name[").and_then(|k| k.strip_suffix(']'));
                    let rank = locale.and_then(|l| languages.iter().position(|want| want == l));
                    if let Some(rank) = rank.filter(|r| *r < name_rank) {
                        name_rank = rank;
                        entry.name = value();
                    }
                }
            }
        }
        inside.then_some(entry).filter(|e| !e.name.trim().is_empty())
    }

    /// Belongs in a list of apps: a real program with a window, meant for
    /// menus, on this kind of desktop.
    pub fn listed(&self, desktops: &[String]) -> bool {
        let here = |names: &[String]| names.iter().any(|n| desktops.iter().any(|d| d.eq_ignore_ascii_case(n)));
        // Settings pages of another desktop carry `OnlyShowIn`; a program for
        // everybody does not. `NotShowIn` counts only for the desktop in use.
        self.application
            && !self.hidden
            && !self.terminal
            && !self.exec.trim().is_empty()
            && (self.only_show_in.is_empty() || here(&self.only_show_in))
            && !here(&self.not_show_in)
    }

    /// The program and its options, without the `%` codes for files and
    /// addresses (nothing is opened with it). `None` when the line is broken.
    pub fn command(&self, file: &Path) -> Option<Vec<String>> {
        let mut out = Vec::new();
        for (word, quoted) in split_exec(&self.exec)? {
            if !quoted {
                match word.as_str() {
                    "%f" | "%F" | "%u" | "%U" | "%d" | "%D" | "%n" | "%N" | "%v" | "%m" => continue,
                    "%i" => {
                        if let Some(icon) = &self.icon {
                            out.extend(["--icon".to_string(), icon.clone()]);
                        }
                        continue;
                    }
                    _ => {}
                }
            }
            out.push(self.expand(&word, file));
        }
        // Flatpak wraps the (now empty) file list in these two.
        out.retain(|w| w != "@@" && w != "@@u");
        out.first().is_some_and(|p| !p.is_empty()).then_some(out)
    }

    fn expand(&self, word: &str, file: &Path) -> String {
        let mut out = String::with_capacity(word.len());
        let mut chars = word.chars();
        while let Some(c) = chars.next() {
            if c != '%' {
                out.push(c);
                continue;
            }
            match chars.next() {
                Some('%') => out.push('%'),
                Some('c') => out.push_str(&self.name),
                Some('k') => out.push_str(&file.to_string_lossy()),
                // Files, addresses and old codes: nothing to put there.
                _ => {}
            }
        }
        out
    }
}

/// The `share` folders whose `applications` and `icons` count, best first:
/// the person's own, the system's, then Flatpak's and Snap's, which a session
/// without them in `XDG_DATA_DIRS` would miss.
pub fn data_folders(var: impl Fn(&str) -> Option<OsString>) -> Vec<PathBuf> {
    let home = var("HOME").map(PathBuf::from);
    let own = var("XDG_DATA_HOME").filter(|v| !v.is_empty()).map(PathBuf::from);
    let own = own.or_else(|| home.as_ref().map(|h| h.join(".local/share")));
    let system = var("XDG_DATA_DIRS").filter(|v| !v.is_empty()).unwrap_or_else(|| "/usr/local/share:/usr/share".into());
    let mut out: Vec<PathBuf> = own.clone().into_iter().collect();
    out.extend(std::env::split_paths(&system));
    out.extend(own.map(|o| o.join("flatpak/exports/share")));
    out.extend(["/var/lib/flatpak/exports/share", "/var/lib/snapd/desktop"].map(PathBuf::from));
    // The specification: a path that is not absolute is ignored.
    let mut seen = std::collections::BTreeSet::new();
    out.retain(|p| p.has_root() && seen.insert(p.clone()));
    out
}

/// The locale names to look for, best first, from `LC_ALL`, `LC_MESSAGES` or
/// `LANG` (`de_DE.UTF-8@euro` -> `de_DE@euro`, `de_DE`, `de@euro`, `de`).
pub fn languages(locale: &str) -> Vec<String> {
    let (rest, modifier) = locale.split_once('@').map_or((locale, None), |(r, m)| (r, Some(m)));
    let full = rest.split('.').next().unwrap_or_default();
    if full.is_empty() || full == "C" || full == "POSIX" {
        return Vec::new();
    }
    let mut out = Vec::new();
    let short = full.split('_').next().unwrap_or(full);
    for name in [full, short] {
        for candidate in [modifier.map(|m| format!("{name}@{m}")), Some(name.to_string())].into_iter().flatten() {
            if !out.contains(&candidate) {
                out.push(candidate);
            }
        }
    }
    out
}

/// The specification's string escapes.
fn unescape(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut chars = raw.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('s') => out.push(' '),
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            Some('r') => out.push('\r'),
            Some('\\') => out.push('\\'),
            // Not one of its escapes: left for the reader of the value (`\;`, `\"`).
            Some(other) => out.extend(['\\', other]),
            None => out.push('\\'),
        }
    }
    out
}

fn list(raw: &str) -> Vec<String> {
    raw.split(';').map(str::trim).filter(|s| !s.is_empty()).map(str::to_string).collect()
}

/// `Exec` split into words, each with whether it was quoted (a quoted word
/// holds no `%` code of its own). `None` when a quote never closes.
fn split_exec(line: &str) -> Option<Vec<(String, bool)>> {
    let mut words = Vec::new();
    let mut chars = line.chars().peekable();
    loop {
        while chars.next_if(|c| c.is_ascii_whitespace()).is_some() {}
        if chars.peek().is_none() {
            return Some(words);
        }
        let (mut word, mut any_quote) = (String::new(), false);
        while let Some(c) = chars.next_if(|c| !c.is_ascii_whitespace()) {
            match c {
                '"' => {
                    any_quote = true;
                    loop {
                        match chars.next()? {
                            '"' => break,
                            '\\' => word.push(chars.next()?),
                            other => word.push(other),
                        }
                    }
                }
                '\\' => word.push(chars.next()?),
                other => word.push(other),
            }
        }
        words.push((word, any_quote));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    fn entry(text: &str) -> DesktopEntry {
        DesktopEntry::parse(text, &[]).expect("an entry")
    }

    fn command(exec: &str) -> Option<Vec<String>> {
        let e =
            DesktopEntry { name: "My App".into(), exec: exec.into(), icon: Some("app".into()), ..Default::default() };
        e.command(Path::new("/usr/share/applications/app.desktop"))
    }

    #[test]
    fn reads_the_main_group_only() {
        let e = entry(
            "# a comment\n[Desktop Entry]\nType=Application\nName=VLC media player\nName[de]=VLC Medienspieler\n\
             Exec=/usr/bin/vlc --started-from-file %U\nTryExec=/usr/bin/vlc\nIcon=vlc\nCategories=AudioVideo;Player;\n\
             Path=/srv/a\\sb\n\n[Desktop Action new]\nName=Other\nExec=rm -rf /\nNoDisplay=true\n",
        );
        assert_eq!(e.name, "VLC media player");
        assert_eq!(e.categories, ["AudioVideo", "Player"]);
        assert_eq!(e.working_dir.as_deref(), Some("/srv/a b"));
        assert!(e.listed(&[]), "the action's NoDisplay is not the entry's");
        assert_eq!(e.command(Path::new("/x")).unwrap(), ["/usr/bin/vlc", "--started-from-file"]);
    }

    #[test]
    fn the_name_follows_the_language() {
        let text = "[Desktop Entry]\nName[de]=Rechner\nName=Calculator\nName[de_AT]=Taschenrechner\nExec=calc\n";
        let name = |locale: &str| DesktopEntry::parse(text, &languages(locale)).unwrap().name;
        assert_eq!(name("de_AT.UTF-8"), "Taschenrechner");
        assert_eq!(name("de_DE.UTF-8"), "Rechner");
        assert_eq!(name("fr_FR.UTF-8"), "Calculator");
        assert_eq!(name("C"), "Calculator");
        assert_eq!(languages("sr_RS.UTF-8@latin"), ["sr_RS@latin", "sr_RS", "sr@latin", "sr"]);
    }

    #[test]
    fn only_real_apps_for_this_desktop_are_listed() {
        let with = |extra: &str| entry(&format!("[Desktop Entry]\nType=Application\nName=A\nExec=a\n{extra}\n"));
        let gnome = ["GNOME".to_string()];
        assert!(with("").listed(&gnome));
        assert!(!with("NoDisplay=true").listed(&gnome));
        assert!(!with("Hidden=true").listed(&gnome));
        assert!(!with("Terminal=true").listed(&gnome));
        assert!(with("OnlyShowIn=GNOME;Unity;").listed(&gnome));
        assert!(!with("OnlyShowIn=KDE;").listed(&gnome));
        assert!(!with("NotShowIn=gnome;").listed(&gnome));
        assert!(!with("Type=Link").listed(&gnome));
        assert!(!entry("[Desktop Entry]\nType=Application\nName=D-Bus only\n").listed(&gnome));
    }

    #[test]
    fn nothing_that_is_not_an_entry_is_read() {
        assert_eq!(DesktopEntry::parse("", &[]), None);
        assert_eq!(DesktopEntry::parse("[Other]\nName=A\nExec=a\n", &[]), None);
        assert_eq!(DesktopEntry::parse("[Desktop Entry]\nExec=a\n", &[]), None, "no name");
    }

    #[test]
    fn codes_and_quotes_in_a_command() {
        assert_eq!(
            command(r#""/opt/My App/run" --title %c 100%% %f"#).unwrap(),
            ["/opt/My App/run", "--title", "My App", "100%"]
        );
        assert_eq!(
            command("app %i --from=%k").unwrap(),
            ["app", "--icon", "app", "--from=/usr/share/applications/app.desktop"]
        );
        assert_eq!(command(r#"sh -c "echo \"\$HOME\"""#).unwrap(), ["sh", "-c", r#"echo "$HOME""#]);
        // Flatpak's way of passing files.
        let flatpak = "/usr/bin/flatpak run --command=x --file-forwarding org.x.X @@u %U @@";
        assert_eq!(command(flatpak).unwrap().last().unwrap(), "org.x.X");
        assert_eq!(command(r#"app "never closed"#), None);
        assert_eq!(command(""), None);
        assert_eq!(command("%f"), None);
    }

    #[cfg(unix)]
    #[test]
    fn flatpak_and_snap_are_looked_at_in_every_session() {
        let bare = data_folders(|v| (v == "HOME").then(|| "/home/tv".into()));
        assert_eq!(
            bare.iter().map(|p| p.to_str().unwrap()).collect::<Vec<_>>(),
            [
                "/home/tv/.local/share",
                "/usr/local/share",
                "/usr/share",
                "/home/tv/.local/share/flatpak/exports/share",
                "/var/lib/flatpak/exports/share",
                "/var/lib/snapd/desktop",
            ]
        );
        let set = data_folders(|v| match v {
            "XDG_DATA_HOME" => Some("/data".into()),
            "XDG_DATA_DIRS" => Some("/var/lib/flatpak/exports/share:relative:/usr/share".into()),
            _ => None,
        });
        assert_eq!(set.iter().filter(|p| p.ends_with("exports/share")).count(), 2, "no folder twice");
        assert!(set.iter().all(|p| p.has_root()));
    }

    /// The specification's own quoting rule.
    fn quoted(word: &str) -> String {
        let mut out = String::from("\"");
        for c in word.chars() {
            match c {
                '"' | '`' | '$' | '\\' => out.extend(['\\', c]),
                '%' => out.push_str("%%"),
                _ => out.push(c),
            }
        }
        out.push('"');
        out
    }

    proptest! {
        /// Whatever a package puts in quotes arrives as written: no word is
        /// split, joined, dropped or read as a code.
        #[test]
        fn quoted_words_come_back_as_written(words in prop::collection::vec("[^\\x00-\\x1f]{1,12}", 1..6)) {
            prop_assume!(words.iter().all(|w| w != "@@" && w != "@@u"));
            let line = words.iter().map(|w| quoted(w)).collect::<Vec<_>>().join(" ");
            prop_assert_eq!(command(&line).unwrap(), words);
        }
    }
}
