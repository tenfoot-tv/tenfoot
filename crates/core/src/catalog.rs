//! The app library (plan-amendments, "Find and add apps from inside Tenfoot";
//! built on slint-rebuild): Tenfoot's own list of common TV apps, and the
//! pure helpers the "Add an app" screen and the daemon share to turn a
//! choice into a tile.
//!
//! The list is data, not code: `resources/catalog.json`, reviewed by hand.
//! A copy is built into the program; a `catalog.json` in the resources folder
//! next to the program (or `TV_LAUNCHER_RESOURCES`) replaces it when it reads
//! and checks cleanly, so the list can be updated without a new build.
//! Entries carry generic text names only (no logos).

use serde::{Deserialize, Serialize};

use crate::apps::{
    APP_SCHEMA_VERSION, AppEntry, BrowserChoice, FullscreenMode, IconSettings, Launch, MAX_NAME_CHARS, ProfileMode,
    TileStyle, UserAgent, WindowMode, is_valid_id,
};
use crate::protocol::{CatalogEntry, CatalogKind, InstallChoice, InstalledApp, InstalledKind};

/// Version of `catalog.json` this code reads.
pub const CATALOG_SCHEMA: u32 = 1;

/// The list as built into the program.
const BUILTIN: &str = include_str!("../../../resources/catalog.json");

/// Longest app ID (also the browser profile folder name).
const MAX_ID_CHARS: usize = 40;

/// `catalog.json`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Catalog {
    pub schema: u32,
    /// The categories in the order the screen shows them (plain names).
    pub categories: Vec<String>,
    pub entries: Vec<CatalogEntry>,
}

impl Catalog {
    /// Reads and checks a catalog file's text.
    pub fn parse(text: &str) -> Result<Catalog, String> {
        let catalog: Catalog = serde_json::from_str(text).map_err(|e| format!("catalog.json does not read: {e}"))?;
        catalog.validate().map_err(|p| p.join("; "))?;
        Ok(catalog)
    }

    /// The list built into the program (checked by a test, so it always reads).
    pub fn builtin() -> Catalog {
        Catalog::parse(BUILTIN).unwrap_or_else(|_| Catalog {
            schema: CATALOG_SCHEMA,
            categories: vec![],
            entries: vec![],
        })
    }

    /// `catalog.json` from the resources folder when it is there and checks
    /// cleanly, otherwise the built-in list. The error says why a file there
    /// was not used.
    pub fn load() -> (Catalog, Option<String>) {
        let Some(path) = resources_file() else { return (Catalog::builtin(), None) };
        match crate::host::read_to_string(&path).map_err(|e| e.to_string()).and_then(|t| Catalog::parse(&t)) {
            Ok(c) => (c, None),
            Err(e) => (Catalog::builtin(), Some(format!("{} was not used: {e}", path.display()))),
        }
    }

    pub fn validate(&self) -> Result<(), Vec<String>> {
        let mut problems = Vec::new();
        if self.schema > CATALOG_SCHEMA {
            problems.push(format!("catalog.json was written for a newer Tenfoot (schema {})", self.schema));
        }
        let mut seen = std::collections::BTreeSet::new();
        for e in &self.entries {
            if !is_valid_id(&e.id) {
                problems.push(format!("entry ID \"{}\" may use only a-z, 0-9 and -", e.id));
            }
            if !seen.insert(e.id.as_str()) {
                problems.push(format!("entry ID \"{}\" is used twice", e.id));
            }
            let name = e.name.trim().chars().count();
            if name == 0 || name > MAX_NAME_CHARS {
                problems.push(format!("{}: the name must have 1 to {MAX_NAME_CHARS} characters", e.id));
            }
            if e.about.trim().is_empty() {
                problems.push(format!("{}: needs a sentence about it", e.id));
            }
            if !self.categories.contains(&e.category) {
                problems.push(format!("{}: category \"{}\" is not in the list", e.id, e.category));
            }
            match e.kind {
                CatalogKind::Website => {
                    if !e.url.as_deref().is_some_and(|u| u.starts_with("https://") || u.starts_with("http://")) {
                        problems.push(format!("{}: a website needs an address starting with https://", e.id));
                    }
                }
                CatalogKind::BuiltIn => {
                    if !BUILT_IN_SCREENS.contains(&e.id.as_str()) {
                        problems.push(format!("{}: Tenfoot has no screen of its own with this ID", e.id));
                    }
                }
                CatalogKind::WindowsApp => {
                    if e.paths.is_empty() && e.store_app.is_none() {
                        problems.push(format!("{}: a Windows app needs paths or a Store app ID", e.id));
                    }
                    if e.paths.iter().any(|p| !p.to_ascii_lowercase().ends_with(".exe") && !is_linux_name(p)) {
                        problems.push(format!("{}: every path must name an .exe or a Linux program", e.id));
                    }
                }
            }
        }
        if problems.is_empty() { Ok(()) } else { Err(problems) }
    }

    pub fn find(&self, id: &str) -> Option<&CatalogEntry> {
        self.entries.iter().find(|e| e.id == id)
    }

    /// The entries that match every word of `query` (each word starts a word
    /// of the name, the sentence about it, its category or its keywords) in
    /// `category` (all when `None`). Names that start with the query come
    /// first, then names with a matching word, then the rest; otherwise the
    /// catalog's own order. An empty query lists the whole category.
    pub fn search(&self, query: &str, category: Option<&str>) -> Vec<&CatalogEntry> {
        let wanted = words(query);
        let joined: String = wanted.concat();
        let mut found: Vec<(u8, usize, &CatalogEntry)> = self
            .entries
            .iter()
            .enumerate()
            .filter(|(_, e)| category.is_none_or(|c| e.category == c))
            .filter_map(|(i, e)| rank(e, &wanted, &joined).map(|r| (r, i, e)))
            .collect();
        found.sort_by_key(|(r, i, _)| (*r, *i));
        found.into_iter().map(|(_, _, e)| e).collect()
    }
}

/// 0: the name starts with the query; 1: the query's words start words of
/// the name; 2: they start other words. `None`: no match.
fn rank(e: &CatalogEntry, wanted: &[String], joined: &str) -> Option<u8> {
    if wanted.is_empty() {
        return Some(0);
    }
    let name = words(&e.name);
    if name.concat().starts_with(joined) {
        return Some(0);
    }
    let starts = |pool: &[String], w: &String| pool.iter().any(|p| p.starts_with(w.as_str()));
    if wanted.iter().all(|w| starts(&name, w)) {
        return Some(1);
    }
    let mut pool = name;
    pool.extend(words(&e.about));
    pool.extend(words(&e.category));
    e.keywords.iter().for_each(|k| pool.extend(words(k)));
    wanted.iter().all(|w| starts(&pool, w)).then_some(2)
}

/// Lower-case words of letters and digits.
pub fn words(text: &str) -> Vec<String> {
    text.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_lowercase).collect()
}

fn resources_file() -> Option<std::path::PathBuf> {
    if cfg!(target_arch = "wasm32") {
        return Some(std::path::Path::new(crate::host::ASSETS_DIR).join("catalog.json"));
    }
    if let Some(dir) = std::env::var_os("TV_LAUNCHER_RESOURCES") {
        let file = std::path::Path::new(&dir).join("catalog.json");
        return file.is_file().then_some(file);
    }
    let exe = std::env::current_exe().ok()?;
    exe.ancestors().skip(1).take(5).map(|d| d.join("resources").join("catalog.json")).find(|f| f.is_file())
}

// ----- names and IDs ---------------------------------------------------------------

/// An app ID from a name: lower-case ASCII letters and digits joined by `-`,
/// at most 40 characters; `app` when nothing is left.
pub fn slug(name: &str) -> String {
    let mut out = String::new();
    for c in name.chars().flat_map(char::to_lowercase) {
        if c.is_ascii_alphanumeric() {
            out.push(c);
        } else if !out.is_empty() && !out.ends_with('-') {
            out.push('-');
        }
    }
    out.truncate(MAX_ID_CHARS);
    let out = out.trim_end_matches('-');
    if out.is_empty() { "app".into() } else { out.to_string() }
}

/// `base` (made a valid ID first) or, when taken, `base-2`, `base-3` ...,
/// shortened so it stays within 40 characters.
pub fn unique_id(base: &str, taken: impl Fn(&str) -> bool) -> String {
    let base = if is_valid_id(base) { base.to_string() } else { slug(base) };
    if !taken(&base) {
        return base;
    }
    (2u32..)
        .map(|n| {
            let tail = format!("-{n}");
            let mut head = base.clone();
            head.truncate(MAX_ID_CHARS - tail.len());
            format!("{}{tail}", head.trim_end_matches('-'))
        })
        .find(|id| !taken(id))
        .unwrap_or(base)
}

/// A tile name made to fit (trimmed, at most 40 characters).
pub fn tidy_name(name: &str) -> String {
    name.trim().chars().take(MAX_NAME_CHARS).collect::<String>().trim_end().to_string()
}

/// A typed address made complete: `https://` when no scheme is given. `None`
/// when it does not look like a web address.
pub fn normalise_url(typed: &str) -> Option<String> {
    let t = typed.trim();
    let lower = t.to_ascii_lowercase();
    let full = if lower.starts_with("https://") || lower.starts_with("http://") {
        t.to_string()
    } else if lower.contains("://") || t.contains(char::is_whitespace) {
        return None;
    } else {
        format!("https://{t}")
    };
    let url = url::Url::parse(&full).ok()?;
    let host = url.host_str()?;
    (host.contains('.') || host == "localhost").then_some(full)
}

/// A name from an address: the main part of its host, capitalised
/// (`https://www.example.com/tv` → `Example`).
pub fn name_from_url(url: &str) -> String {
    let host = url::Url::parse(url).ok().and_then(|u| u.host_str().map(str::to_string)).unwrap_or_default();
    let parts: Vec<&str> = host.split('.').filter(|p| !p.is_empty() && *p != "www").collect();
    let main = match parts.len() {
        0 => "Website",
        1 => parts[0],
        n => parts[n - 2],
    };
    capitalise(main)
}

/// The app an app link opens (`steam://rungameid/620` → `Steam`); `None` for
/// anything else, such as a web address or a path. In a browser these links are
/// all that can start a program; the page checks the rest of the link again.
pub fn app_link_name(typed: &str) -> Option<&'static str> {
    let (scheme, _) = typed.trim().split_once(':')?;
    [("steam", "Steam"), ("spotify", "Spotify"), ("tidal", "Tidal")]
        .into_iter()
        .find_map(|(known, name)| scheme.eq_ignore_ascii_case(known).then_some(name))
}

/// A name from a file path: its name without the extension.
pub fn name_from_path(path: &str) -> String {
    let file = path.trim().trim_matches('"').rsplit(['\\', '/']).next().unwrap_or_default();
    let stem = tidy_name(file.rsplit_once('.').map_or(file, |(s, _)| s));
    if stem.is_empty() { "Program".into() } else { stem }
}

fn capitalise(word: &str) -> String {
    let mut c = word.chars();
    c.next().map_or_else(String::new, |f| f.to_uppercase().chain(c).collect())
}

/// Start-menu shortcuts that are not apps (uninstallers, help pages ...).
///
/// Words that only ever name a helper hide a shortcut wherever they are
/// ("Uninstall Example", "Example Manual"). Words real apps also use
/// ("Website Builder", "SupportAssist") hide it only as its last word
/// ("Example Help", "Help and Support", "Visit the Example website"); a
/// bracketed note at the end ("(English)") is skipped.
pub fn is_helper_shortcut(name: &str) -> bool {
    /// Anywhere, as whole words (or the start of "uninstall...").
    const ALWAYS: [&str; 11] = [
        "readme",
        "read me",
        "manual",
        "user guide",
        "documentation",
        "license",
        "licence",
        "release notes",
        "changelog",
        "faq",
        "online help",
    ];
    /// Only as the last word.
    const LAST: [&str; 6] = ["help", "website", "web site", "support", "home page", "homepage"];
    let lower = name.to_lowercase();
    if lower.split(|c: char| !c.is_alphanumeric()).any(|w| w.starts_with("uninstall")) {
        return true;
    }
    let mut words: Vec<&str> = lower.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
    let spaced = format!(" {} ", words.join(" "));
    if ALWAYS.iter().any(|h| spaced.contains(&format!(" {h} "))) {
        return true;
    }
    // "Example Help (English)": leave the bracketed note out.
    if let Some(open) = lower.rfind('(')
        && lower.trim_end().ends_with(')')
    {
        words = lower[..open].split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
    }
    let tail = format!(" {}", words.join(" "));
    LAST.iter().any(|h| tail.ends_with(&format!(" {h}")))
}

// ----- %VARIABLES% and program options ------------------------------------------------

/// Expands `%NAME%` with `lookup`. `None` when a named variable is not set
/// (the path cannot be on this PC). A lone `%` stays as it is.
pub fn expand_vars(path: &str, lookup: impl Fn(&str) -> Option<String>) -> Option<String> {
    let mut out = String::new();
    let mut rest = path;
    while let Some(start) = rest.find('%') {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        match after.find('%') {
            Some(end) if end > 0 && after[..end].chars().all(|c| c.is_alphanumeric() || "_()".contains(c)) => {
                out.push_str(&lookup(&after[..end])?);
                rest = &after[end + 1..];
            }
            _ => {
                out.push('%');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    Some(out)
}

/// Splits typed program options the way Windows programs read their command
/// line (`CommandLineToArgvW`): spaces separate, double quotes group,
/// backslashes are literal unless they come before a quote (`2n` of them and
/// a quote: `n` backslashes and the quote groups; `2n + 1`: `n` and a
/// literal quote).
pub fn split_args(text: &str) -> Vec<String> {
    let mut args = Vec::new();
    let mut cur = String::new();
    let mut in_arg = false;
    let mut quoted = false;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\\' => {
                let mut n = 1;
                while chars.peek() == Some(&'\\') {
                    chars.next();
                    n += 1;
                }
                in_arg = true;
                if chars.peek() == Some(&'"') {
                    cur.extend(std::iter::repeat_n('\\', n / 2));
                    if n % 2 == 1 {
                        chars.next();
                        cur.push('"');
                    }
                } else {
                    cur.extend(std::iter::repeat_n('\\', n));
                }
            }
            '"' => {
                in_arg = true;
                if quoted && chars.peek() == Some(&'"') {
                    // `""` inside quotes is a literal quote.
                    chars.next();
                    cur.push('"');
                } else {
                    quoted = !quoted;
                }
            }
            c if c.is_whitespace() && !quoted => {
                if in_arg {
                    args.push(std::mem::take(&mut cur));
                    in_arg = false;
                }
            }
            c => {
                in_arg = true;
                cur.push(c);
            }
        }
    }
    if in_arg {
        args.push(cur);
    }
    args
}

/// The options as one line `split_args` reads back to the same list.
pub fn join_args(args: &[String]) -> String {
    args.iter().map(|a| quote_arg(a)).collect::<Vec<_>>().join(" ")
}

fn quote_arg(arg: &str) -> String {
    if !arg.is_empty() && !arg.contains(|c: char| c.is_whitespace() || c == '"') {
        return arg.to_string();
    }
    let mut out = String::from('"');
    let mut slashes = 0;
    for c in arg.chars() {
        match c {
            '\\' => slashes += 1,
            '"' => {
                out.extend(std::iter::repeat_n('\\', slashes * 2 + 1));
                out.push('"');
                slashes = 0;
                continue;
            }
            _ => {}
        }
        if c != '\\' {
            out.extend(std::iter::repeat_n('\\', slashes));
            slashes = 0;
            out.push(c);
        }
    }
    out.extend(std::iter::repeat_n('\\', slashes * 2));
    out.push('"');
    out
}

// ----- tiles ------------------------------------------------------------------------------

fn tile(id: &str, name: &str, launch: Launch, fullscreen: FullscreenMode) -> AppEntry {
    AppEntry {
        schema: APP_SCHEMA_VERSION,
        id: slug(id),
        name: tidy_name(name),
        launch,
        icon: IconSettings::default(),
        tile: TileStyle::default(),
        fullscreen,
        keep_open: false,
        start_hidden: false,
    }
}

/// Whether Tenfoot's own list says the site at `url` refuses ad blockers
/// (same host, or a part of it: `www.pluto.tv` is Pluto TV).
pub fn refuses_ad_blockers(url: &str) -> bool {
    let Some(host) = host_of(url) else { return false };
    Catalog::builtin()
        .entries
        .iter()
        .filter(|e| e.refuses_ad_blockers)
        .filter_map(|e| e.url.as_deref())
        .any(|u| host_of(u).is_some_and(|listed| host == listed || host.ends_with(&format!(".{listed}"))))
}

/// The host of an http(s) address, lower case, without `www.`.
pub fn host_of(url: &str) -> Option<String> {
    let rest = url.strip_prefix("https://").or_else(|| url.strip_prefix("http://"))?;
    let host = rest.split(['/', '?', '#']).next()?.split(':').next()?.to_ascii_lowercase();
    let host = host.strip_prefix("www.").map(str::to_string).unwrap_or(host);
    (!host.is_empty()).then_some(host)
}

/// A website or web app in a real browser with its own profile folder
/// (rule 2). `WindowMode::App` opens it as a web app (PWA) window.
pub fn website_app(name: &str, url: &str, window_mode: WindowMode) -> AppEntry {
    let launch = Launch::Website {
        url: url.to_string(),
        browser: BrowserChoice::Auto,
        window_mode,
        user_agent: UserAgent::Default,
        profile: ProfileMode::Separate,
        installed_app_id: None,
        block_ads: None,
    };
    tile(name, name, launch, FullscreenMode::Auto)
}

/// An installed web app (PWA) in the person's own browser profile.
pub fn installed_web_app_tile(name: &str, found: &crate::shortcut::InstalledWebApp) -> AppEntry {
    let launch = Launch::Website {
        url: String::new(),
        browser: found.browser,
        window_mode: WindowMode::App,
        user_agent: UserAgent::Default,
        profile: ProfileMode::UserProfile(found.profile_directory.clone()),
        installed_app_id: Some(found.app_id.clone()),
        block_ads: None,
    };
    tile(name, name, launch, FullscreenMode::Auto)
}

/// A program (`.exe` with options) or, for a `.lnk`, `.url` or `.desktop` file, a shortcut.
pub fn program_app(name: &str, path: &str, args: Vec<String>) -> AppEntry {
    let path = path.trim().trim_matches('"').to_string();
    let launch = if crate::apps::is_shortcut_file(&path) {
        Launch::Shortcut { path }
    } else {
        Launch::Program { command: path, args, working_dir: None }
    };
    tile(name, name, launch, FullscreenMode::Auto)
}

/// A Store app.
pub fn store_app(name: &str, app_user_model_id: &str) -> AppEntry {
    tile(name, name, Launch::StoreApp { app_user_model_id: app_user_model_id.to_string() }, FullscreenMode::Auto)
}

/// Tenfoot's own setup script for a program in the list that comes from
/// GitHub (`scripts/setup/`), when it has one.
pub fn setup_installer(entry: &CatalogEntry) -> Option<InstallChoice> {
    match entry.github.as_ref()?.repo.to_ascii_lowercase().as_str() {
        "shy1132/vacuumtube" => Some(InstallChoice::VacuumTube),
        "michaelrobgrove/backwhentv" => Some(InstallChoice::BackWhenTv),
        _ => None,
    }
}

/// A program's plain name (`vlc`) or its menu entry (`org.videolan.VLC.desktop`)
/// among an entry's paths: how Linux finds it. Windows skips these.
pub fn is_linux_name(path: &str) -> bool {
    !path.is_empty()
        && !path.to_ascii_lowercase().ends_with(".exe")
        && path.chars().all(|c| c.is_ascii_alphanumeric() || "._-+".contains(c))
}

/// Whether Tenfoot can install a Windows app in the list itself (its own
/// script, or winget). The daemon checks the winget ID again. On Linux it
/// installs nothing yet: apps come from the system's own package program.
pub fn can_install(entry: &CatalogEntry) -> bool {
    cfg!(windows)
        && entry.kind == CatalogKind::WindowsApp
        && (setup_installer(entry).is_some() || entry.winget.is_some())
}

/// An app already on this PC.
pub fn installed_app(app: &InstalledApp) -> AppEntry {
    match app.kind {
        InstalledKind::Shortcut => program_app(&app.name, &app.target, Vec::new()),
        InstalledKind::StoreApp => store_app(&app.name, &app.target),
    }
}

/// Tenfoot's own screens that can be a tile; the entry's ID names the screen.
pub const BUILT_IN_SCREENS: [&str; 2] = ["files", "games"];

/// Where a catalog entry was found on this PC.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Found {
    /// A website: nothing to find.
    Website,
    /// One of Tenfoot's own screens: always here.
    BuiltIn,
    /// The program at this path.
    Program(String),
    /// The Store app is installed.
    Store,
}

/// The tile for a catalog entry, once it was found. `None` when `found`
/// does not fit the entry.
pub fn entry_app(entry: &CatalogEntry, found: &Found) -> Option<AppEntry> {
    let fullscreen = entry.fullscreen.unwrap_or_default();
    let mut app = match (entry.kind, found) {
        (CatalogKind::Website, Found::Website) => {
            website_app(&entry.name, entry.url.as_deref()?, WindowMode::default())
        }
        (CatalogKind::BuiltIn, Found::BuiltIn) => {
            tile(&entry.name, &entry.name, Launch::BuiltIn { screen: entry.id.clone() }, FullscreenMode::Off)
        }
        (CatalogKind::WindowsApp, Found::Program(path)) => program_app(&entry.name, path, entry.args.clone()),
        (CatalogKind::WindowsApp, Found::Store) => store_app(&entry.name, entry.store_app.as_deref()?),
        _ => return None,
    };
    app.id = entry.id.clone();
    app.fullscreen = fullscreen;
    Some(app)
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn sites_that_refuse_ad_blockers_come_from_the_list() {
        assert!(refuses_ad_blockers("https://pluto.tv/live-tv"));
        assert!(refuses_ad_blockers("https://www.pluto.tv"));
        assert!(!refuses_ad_blockers("https://www.youtube.com/tv"));
        assert!(!refuses_ad_blockers("https://notpluto.tv"));
        assert!(!refuses_ad_blockers("not an address"));
        assert_eq!(host_of("https://WWW.Example.com:8080/a?b").as_deref(), Some("example.com"));
    }

    fn entry(id: &str, name: &str, category: &str) -> CatalogEntry {
        CatalogEntry {
            id: id.into(),
            name: name.into(),
            kind: CatalogKind::Website,
            url: Some(format!("https://{id}.example")),
            winget: None,
            github: None,
            checks: vec![],
            remote_friendly: false,
            sign_in: false,
            region: None,
            about: format!("About {name}."),
            category: category.into(),
            paths: vec![],
            args: vec![],
            store_app: None,
            fullscreen: None,
            keywords: vec![],
            refuses_ad_blockers: false,
        }
    }

    fn sample() -> Catalog {
        Catalog {
            schema: 1,
            categories: vec!["Films and TV".into(), "Games".into()],
            entries: vec![
                entry("free-films", "Free Films", "Films and TV"),
                entry("game-hub", "Game Hub", "Games"),
                entry("films-plus", "Films Plus", "Films and TV"),
            ],
        }
    }

    #[test]
    fn the_built_in_list_reads_and_checks() {
        let c = Catalog::parse(BUILTIN).expect("resources/catalog.json reads and checks");
        assert!(c.entries.len() >= 20, "a useful list");
        for category in &c.categories {
            assert!(c.entries.iter().any(|e| &e.category == category), "{category} has entries");
        }
        // Every app type the library offers is in it.
        assert!(c.entries.iter().any(|e| e.kind == CatalogKind::Website));
        assert!(c.entries.iter().any(|e| !e.paths.is_empty()));
        assert!(c.entries.iter().any(|e| e.store_app.is_some()));
        for e in &c.entries {
            let found = match e.kind {
                CatalogKind::Website => Found::Website,
                CatalogKind::BuiltIn => Found::BuiltIn,
                _ if !e.paths.is_empty() => Found::Program(r"C:\x\x.exe".into()),
                _ => Found::Store,
            };
            let app = entry_app(e, &found).expect("a tile");
            assert!(app.validate().is_ok(), "{}: {:?}", e.id, app.validate());
        }
    }

    #[test]
    fn a_linux_program_is_named_without_a_path() {
        assert!(is_linux_name("vlc") && is_linux_name("org.videolan.VLC.desktop"));
        for path in ["", "vlc.exe", r"C:\vlc", "/usr/bin/vlc", "%VLC%", "a b"] {
            assert!(!is_linux_name(path), "{path}");
        }
    }

    #[test]
    fn bad_catalogs_are_refused() {
        let mut c = sample();
        c.entries.push(entry("free-films", "Again", "Films and TV"));
        c.entries.push(entry("odd", "Odd", "Nowhere"));
        let mut app = entry("prog", "Prog", "Games");
        app.kind = CatalogKind::WindowsApp;
        c.entries.push(app);
        let problems = c.validate().unwrap_err();
        assert_eq!(problems.len(), 3, "{problems:?}");
        assert!(Catalog::parse("{").is_err());
    }

    /// Mutation testing (docs/testing/mutants.md): the limits are exact.
    #[test]
    fn catalog_limits_are_exact() {
        let mut c = sample();
        c.entries[0].name = "n".repeat(MAX_NAME_CHARS);
        assert_eq!(c.validate(), Ok(()));
        c.entries[0].name = "n".repeat(MAX_NAME_CHARS + 1);
        assert_eq!(c.validate().unwrap_err().len(), 1);
        c.entries[0].name = " ".into();
        assert_eq!(c.validate().unwrap_err().len(), 1);
        let newer = Catalog { schema: CATALOG_SCHEMA + 1, ..sample() };
        assert!(newer.validate().unwrap_err()[0].contains("newer Tenfoot"));
    }

    #[test]
    fn entries_are_found_by_id() {
        let c = sample();
        assert_eq!(c.find("game-hub").map(|e| e.name.as_str()), Some("Game Hub"));
        assert_eq!(c.find("films-plus").map(|e| e.name.as_str()), Some("Films Plus"));
        assert!(c.find("nothing").is_none());
    }

    #[test]
    fn ids_and_addresses_at_their_edges() {
        let long = "a".repeat(MAX_ID_CHARS);
        assert_eq!(unique_id(&long, |id| id == long), format!("{}-2", "a".repeat(MAX_ID_CHARS - 2)));
        assert_eq!(normalise_url("example.com/my page"), None, "a space: not an address");
        assert_eq!(name_from_url("https://www.example"), "Example");
    }

    /// In the repository the resources folder is found from the test
    /// program (as from tenfoot.exe in an install) and its list is used.
    #[test]
    fn the_resources_list_is_found_and_used() {
        let (c, error) = Catalog::load();
        assert_eq!(error, None);
        assert_eq!(c, Catalog::builtin());
    }

    #[test]
    fn search_ranks_names_first() {
        let c = sample();
        let ids = |q: &str, cat: Option<&str>| c.search(q, cat).iter().map(|e| e.id.as_str()).collect::<Vec<_>>();
        assert_eq!(ids("", None), ["free-films", "game-hub", "films-plus"]);
        assert_eq!(ids("films", None), ["films-plus", "free-films"]);
        assert_eq!(ids("FREE fil", None), ["free-films"]);
        assert_eq!(ids("game", Some("Films and TV")), Vec::<&str>::new());
        assert_eq!(ids("gamehub", None), ["game-hub"]);
        assert_eq!(ids("tv", None), ["free-films", "films-plus"], "the category's words count");
        assert_eq!(ids("zzz", None), Vec::<&str>::new());
    }

    #[test]
    fn names_ids_and_addresses() {
        assert_eq!(slug("Steam Big Picture!"), "steam-big-picture");
        assert_eq!(slug("  ¡Ñ!  "), "app");
        assert_eq!(unique_id("tubi", |id| id == "tubi" || id == "tubi-2"), "tubi-3");
        assert_eq!(normalise_url("example.com/tv").as_deref(), Some("https://example.com/tv"));
        assert_eq!(normalise_url("http://localhost:8096").as_deref(), Some("http://localhost:8096"));
        assert_eq!(normalise_url("not an address"), None);
        assert_eq!(normalise_url("ftp://x.org"), None);
        assert_eq!(name_from_url("https://www.example.co/tv"), "Example");
        assert_eq!(name_from_url("https://watch.example.com"), "Example");
        assert_eq!(name_from_path(r#""C:\Games\My Game.exe""#), "My Game");
        assert_eq!(app_link_name(" Steam://rungameid/620"), Some("Steam"));
        assert_eq!(app_link_name("spotify:track:abc"), Some("Spotify"));
        for not in ["https://example.com", r"C:\Games\a.exe", "/usr/bin/vlc", "steam", ""] {
            assert_eq!(app_link_name(not), None, "{not}");
        }
        assert!(is_helper_shortcut("Uninstall Example"));
        assert!(!is_helper_shortcut("Example Player"));
    }

    #[test]
    fn helper_links_are_hidden_but_apps_with_those_words_are_not() {
        for helper in [
            "Uninstall Example",
            "Example Uninstaller",
            "Example Help",
            "Example Website",
            "Example Web Site",
            "Example Support",
            "Help and Support",
            "Example Online Help",
            "Visit the Example website",
            "Example Help (English)",
            "Example Home Page",
            "Read Me",
            "README",
            "Example Manual",
            "Example User Guide",
            "Example Documentation",
            "License",
            "Release Notes",
            "Changelog",
            "Example FAQ",
        ] {
            assert!(is_helper_shortcut(helper), "{helper} is a helper");
        }
        for app in [
            "Website Builder",
            "SupportAssist",
            "Support Assistant",
            "Helpdesk Remote",
            "Help Viewer Pro",
            "Example Player",
            "Supportive Games",
            "Websites Offline",
            "Mahjong Helper",
        ] {
            assert!(!is_helper_shortcut(app), "{app} is an app");
        }
    }

    #[test]
    fn an_installed_web_app_becomes_a_tile_in_the_users_profile() {
        let found = crate::shortcut::InstalledWebApp {
            browser: BrowserChoice::Edge,
            profile_directory: "Profile 1".into(),
            app_id: "abcdefghijklmnopabcdefghijklmnop".into(),
        };
        let app = installed_web_app_tile("Music", &found);
        assert_eq!(app.id, "music");
        assert_eq!(
            app.launch,
            Launch::Website {
                url: String::new(),
                browser: BrowserChoice::Edge,
                window_mode: WindowMode::App,
                user_agent: UserAgent::Default,
                profile: ProfileMode::UserProfile("Profile 1".into()),
                installed_app_id: Some("abcdefghijklmnopabcdefghijklmnop".into()),
                block_ads: None,
            }
        );
        assert_eq!(app.validate(), Ok(()));
    }

    #[test]
    fn variables_expand() {
        let env = |n: &str| (n == "ProgramFiles(x86)").then(|| r"C:\PF86".to_string());
        assert_eq!(
            expand_vars(r"%ProgramFiles(x86)%\Steam\steam.exe", env).as_deref(),
            Some(r"C:\PF86\Steam\steam.exe")
        );
        assert_eq!(expand_vars(r"%NOPE%\x.exe", env), None);
        assert_eq!(expand_vars("100% sure", env).as_deref(), Some("100% sure"));
        // Text between two signs that cannot be a name, and two signs together, stay.
        assert_eq!(expand_vars("50% off, 20% more", env).as_deref(), Some("50% off, 20% more"));
        assert_eq!(expand_vars("a %% b", env).as_deref(), Some("a %% b"));
    }

    #[test]
    fn options_split_like_windows() {
        assert_eq!(split_args(r#"-a "b c" d\e"#), ["-a", "b c", r"d\e"]);
        assert_eq!(split_args(r#""C:\dir\\" x"#), [r"C:\dir\", "x"]);
        assert_eq!(split_args(r#"a\"b"#), [r#"a"b"#]);
        assert_eq!(split_args(r#""""#), [""]);
        assert!(split_args("   ").is_empty());
    }

    #[test]
    fn tiles_for_every_type() {
        let lnk = program_app("Game", r"C:\Users\Public\Desktop\Game.lnk", vec![]);
        assert!(matches!(lnk.launch, Launch::Shortcut { .. }));
        let exe = program_app("Player", r#""C:\P\player.exe""#, vec!["--tv".into()]);
        assert!(
            matches!(&exe.launch, Launch::Program { command, args, .. } if command == r"C:\P\player.exe" && args == &["--tv"])
        );
        let pwa = website_app("Music", "https://music.example.com", WindowMode::App);
        assert!(matches!(pwa.launch, Launch::Website { window_mode: WindowMode::App, .. }));
        let store = installed_app(&InstalledApp {
            name: "Store Thing".into(),
            kind: InstalledKind::StoreApp,
            target: "Pub.Thing_abc!App".into(),
        });
        assert_eq!(store.id, "store-thing");
        for app in [lnk, exe, pwa, store] {
            assert!(app.validate().is_ok(), "{:?}", app.validate());
        }
    }

    fn arb_entry() -> impl Strategy<Value = CatalogEntry> {
        ("[a-z]([a-z0-9-]{0,8}[a-z0-9])?", "[A-Za-z0-9 ]{1,20}", 0usize..2).prop_map(|(id, name, cat)| {
            let name = if name.trim().is_empty() { "X".to_string() } else { name };
            entry(&id, &name, ["Films and TV", "Games"][cat])
        })
    }

    fn arb_catalog() -> impl Strategy<Value = Catalog> {
        prop::collection::vec(arb_entry(), 0..12).prop_map(|mut entries| {
            let mut seen = std::collections::BTreeSet::new();
            entries.retain(|e| seen.insert(e.id.clone()));
            Catalog { schema: 1, categories: vec!["Films and TV".into(), "Games".into()], entries }
        })
    }

    proptest! {
        #[test]
        fn a_catalog_reads_back_the_same(c in arb_catalog()) {
            let text = serde_json::to_string(&c).unwrap();
            prop_assert_eq!(Catalog::parse(&text), Ok(c));
        }

        #[test]
        fn search_finds_a_subset_once_in_the_category(c in arb_catalog(), q in "[a-zA-Z ]{0,6}", cat in 0usize..3) {
            let category = ["Films and TV", "Games"].get(cat).copied();
            let found = c.search(&q, category);
            let mut ids: Vec<&str> = found.iter().map(|e| e.id.as_str()).collect();
            prop_assert!(found.iter().all(|e| category.is_none_or(|k| e.category == k)));
            let n = ids.len();
            ids.sort_unstable();
            ids.dedup();
            prop_assert_eq!(ids.len(), n, "no entry twice");
            if words(&q).is_empty() {
                prop_assert_eq!(n, c.entries.iter().filter(|e| category.is_none_or(|k| e.category == k)).count());
            }
        }

        #[test]
        fn every_entry_is_found_by_its_name(c in arb_catalog()) {
            for e in &c.entries {
                prop_assert!(c.search(&e.name, None).iter().any(|f| f.id == e.id), "{} by {:?}", e.id, e.name);
            }
        }

        #[test]
        fn slugs_are_valid_ids(name in "\\PC{0,60}") {
            prop_assert!(is_valid_id(&slug(&name)));
        }

        #[test]
        fn unique_ids_are_valid_and_free(base in "\\PC{0,50}", taken in prop::collection::btree_set("[a-z0-9-]{1,42}", 0..20)) {
            let mut taken = taken;
            taken.insert(slug(&base));
            let id = unique_id(&base, |i| taken.contains(i));
            prop_assert!(is_valid_id(&id), "{id}");
            prop_assert!(!taken.contains(&id));
        }

        #[test]
        fn options_round_trip(args in prop::collection::vec("[a-z\\\\\" ]{0,8}", 0..6)) {
            prop_assert_eq!(split_args(&join_args(&args)), args);
        }

        #[test]
        fn splitting_is_stable(text in "[a-z\\\\\" ]{0,24}") {
            let once = split_args(&text);
            prop_assert_eq!(split_args(&join_args(&once)), once);
        }

        #[test]
        fn names_from_anything_fit(text in "\\PC{0,80}") {
            let n = name_from_path(&text);
            prop_assert!(!n.is_empty() && n.chars().count() <= MAX_NAME_CHARS);
            prop_assert!(tidy_name(&text).chars().count() <= MAX_NAME_CHARS);
        }
    }
}
