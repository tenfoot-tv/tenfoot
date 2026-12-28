//! The app registry: one file per tile (plan §3.8, §4.4) and the rows file.
//!
//! Frozen contract: `docs/contracts.md` §1. Change it only through the lead.
//! Files are JSON with camelCase keys. Unknown keys are ignored when reading, so
//! an older launcher can read a newer file; `schema` says which version wrote it.

use serde::{Deserialize, Serialize};

use crate::skin::HexColor;

/// Version of the app and rows files written by this code.
pub const APP_SCHEMA_VERSION: u32 = 1;

/// Longest tile name, so a name always fits under a tile in large text.
pub const MAX_NAME_CHARS: usize = 40;

/// One tile's settings: `apps/<id>.json` in the config folder.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppEntry {
    pub schema: u32,
    /// Lower-case letters, digits and `-`, 1 to 40 characters. Also the file
    /// name and the browser profile folder name.
    pub id: String,
    pub name: String,
    pub launch: Launch,
    #[serde(default)]
    pub icon: IconSettings,
    #[serde(default)]
    pub tile: TileStyle,
    /// Feature C: how the daemon makes the app fill the screen.
    #[serde(default)]
    pub fullscreen: FullscreenMode,
    /// App lifecycle: Home hides the app instead of closing it, and choosing
    /// the tile brings it back. `closeApp` closes it.
    #[serde(default, skip_serializing_if = "is_false")]
    pub keep_open: bool,
    /// Started hidden at sign-in, so opening it is instant (implies `keepOpen`).
    #[serde(default, skip_serializing_if = "is_false")]
    pub start_hidden: bool,
}

fn is_false(b: &bool) -> bool {
    !*b
}

/// How the app is started (plan §4.3–4.5, "App types" in plan-amendments).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Launch {
    /// A website (or an installed web app) in a real browser with its own profile.
    #[serde(rename_all = "camelCase")]
    Website {
        url: String,
        #[serde(default)]
        browser: BrowserChoice,
        #[serde(default)]
        window_mode: WindowMode,
        #[serde(default)]
        user_agent: UserAgent,
        #[serde(default)]
        profile: ProfileMode,
        /// Set for a progressive web app installed in the profile (`--app-id`).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        installed_app_id: Option<String>,
        /// The tile menu's "Block adverts". `None`: on, unless Tenfoot's list
        /// says the site refuses ad blockers (`catalog::refuses_ad_blockers`).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        block_ads: Option<bool>,
    },
    /// An ordinary program (.exe).
    #[serde(rename_all = "camelCase")]
    Program {
        command: String,
        #[serde(default)]
        args: Vec<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        working_dir: Option<String>,
    },
    /// A `.lnk` or `.url` file, or a Linux menu entry (`.desktop`); the daemon resolves the target when it starts it.
    Shortcut { path: String },
    /// A Store app, started through its application user model ID.
    #[serde(rename_all = "camelCase")]
    StoreApp { app_user_model_id: String },
    /// One of Tenfoot's own screens (`catalog::BUILT_IN_SCREENS`): the UI opens
    /// it itself, no program starts (16 December 2026).
    BuiltIn { screen: String },
}

/// Which browser runs a website. `Auto` follows `config.json`'s default, which
/// the owner sets from the spike 0.2/0.3 results (handoff §1: browser choice
/// sits behind an interface until the trials settle it).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum BrowserChoice {
    #[default]
    Auto,
    Edge,
    Chrome,
    Brave,
    Firefox,
    Helium,
    #[serde(rename = "librewolf")]
    LibreWolf,
    Waterfox,
}

/// Plan §4.3 window modes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum WindowMode {
    App,
    #[default]
    Fullscreen,
    Kiosk,
}

/// Plan §4.4 user agent switch.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum UserAgent {
    #[default]
    Default,
    Television,
    Custom(String),
}

/// Plan §4.4 profile switch.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ProfileMode {
    #[default]
    Separate,
    /// Shares the named profile folder with other apps (one browser instance).
    Shared(String),
    /// The person's own browser profile, by its folder name in the browser's
    /// data folder (`Default`, `Profile 1`): where an installed web app (PWA)
    /// lives. Only "Add an app" sets it, from the web app's own shortcut; the
    /// person chose that browser and profile when they installed the app.
    UserProfile(String),
}

/// Feature C, per app.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum FullscreenMode {
    /// Browsers: `--app` plus `--start-fullscreen`. Programs: the daemon finds
    /// the main window and makes it borderless fullscreen on the TV's monitor.
    #[default]
    Auto,
    SendF11,
    MaximiseOnly,
    /// For games that manage exclusive fullscreen themselves.
    Off,
}

/// Feature A: where a tile's icon comes from.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IconSettings {
    /// The owner's own choice. Wins over everything; `None` means automatic.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub custom: Option<IconRef>,
    /// The icon found automatically, cached in the config folder.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resolved: Option<ResolvedIcon>,
}

/// An icon the owner picked in "Change icon".
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "from", rename_all = "camelCase")]
pub enum IconRef {
    /// A name from the bundled icon set.
    Bundled { name: String },
    /// A picture imported from a folder, a USB stick or a program's .exe,
    /// or an app logo or a picture found online, already cropped and copied
    /// into the icon cache (relative path, `/`).
    Cached {
        file: String,
        /// The picture may take a look's colours (Themed icons): a program's
        /// icon, an app logo or a picture found online. A picture the person
        /// chose from a folder or USB stick never does (absent: false; owner,
        /// 20 December 2026).
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        themable: bool,
    },
}

/// The result of automatic icon discovery.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResolvedIcon {
    pub source: IconSource,
    /// Path inside the icon cache folder, with `/`. Empty for a monogram.
    pub file: String,
    /// The icon's dominant colour, used for `TileBackground::Auto`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dominant_color: Option<HexColor>,
}

/// Every place an icon can come from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum IconSource {
    Custom,
    /// An icon pack in the active theme pack.
    ThemePack,
    Manifest,
    AppleTouch,
    Favicon,
    /// Extracted from the program's .exe or the Store app's package.
    Executable,
    Bundled,
    Monogram,
}

/// The order in which icon sources are tried for a tile (handoff, feature A).
///
/// The owner's choice always wins. A theme pack's icon pack replaces the
/// automatic icons but never the owner's choice. Websites try the manifest,
/// `apple-touch-icon` and favicon; programs, shortcuts and Store apps try their
/// executable instead. The bundled set and a monogram are the last resorts.
pub fn icon_source_order(launch: &Launch) -> &'static [IconSource] {
    use IconSource::*;
    match launch {
        Launch::Website { .. } => &[Custom, ThemePack, Manifest, AppleTouch, Favicon, Bundled, Monogram],
        Launch::Program { .. } | Launch::Shortcut { .. } | Launch::StoreApp { .. } => {
            &[Custom, ThemePack, Executable, Bundled, Monogram]
        }
        Launch::BuiltIn { .. } => &[Custom, ThemePack, Bundled, Monogram],
    }
}

/// How the tile looks apart from its icon.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TileStyle {
    #[serde(default)]
    pub background: TileBackground,
    #[serde(default)]
    pub size: TileSize,
}

/// Feature A: the tile's background colour.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(tag = "mode", rename_all = "camelCase")]
pub enum TileBackground {
    /// The icon's dominant colour, adjusted until the label passes the contrast check.
    #[default]
    Auto,
    /// The owner's colour. The UI still warns when the label contrast is too low.
    Color { color: HexColor },
}

/// Plan §4.1: one unit or two by two units.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TileSize {
    #[default]
    Normal,
    Large,
}

/// `rows.json`: the home screen's rows, in order (Living Room: one row by default).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RowsFile {
    pub schema: u32,
    pub rows: Vec<Row>,
    /// An automatic "Recently used" row first at home (the last apps opened,
    /// from launches.json). Off by default; written only when on.
    #[serde(default, skip_serializing_if = "is_false")]
    pub recently_used: bool,
}

/// How many recently opened apps launches.json keeps (the row shows 8).
pub const RECENT_KEPT: usize = 16;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Row {
    pub id: String,
    pub title: String,
    /// App IDs in display order. An ID with no app file is skipped when shown.
    pub apps: Vec<String>,
    /// "My own" (the order above) or "most used" (owner, 9 December). Old
    /// files have no field and read as my own; it is written only when chosen.
    #[serde(default, skip_serializing_if = "RowOrder::is_own")]
    pub order: RowOrder,
}

/// How a row's tiles are ordered on the home screen.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum RowOrder {
    /// The order the person gave them (moved in the tile menu).
    #[default]
    Own,
    /// Most opened first (`launches.json`); ties and apps never opened keep
    /// their own order.
    MostUsed,
}

impl RowOrder {
    pub fn is_own(&self) -> bool {
        *self == RowOrder::Own
    }
}

/// `launches.json`: how often each app was started, written by the daemon
/// only, kept in the config folder and never sent anywhere.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct LaunchCounts {
    pub schema: u32,
    pub counts: std::collections::BTreeMap<String, u64>,
    /// The apps last opened, newest first, at most [`RECENT_KEPT`] (the
    /// Recently used row). Old files have none.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub recent: Vec<String>,
}

impl LaunchCounts {
    pub fn count(&self, app_id: &str) -> u64 {
        self.counts.get(app_id).copied().unwrap_or(0)
    }

    /// One more start of `app_id`.
    pub fn add(&mut self, app_id: &str) {
        self.schema = APP_SCHEMA_VERSION;
        *self.counts.entry(app_id.to_string()).or_insert(0) += 1;
        self.recent.retain(|id| id != app_id);
        self.recent.insert(0, app_id.to_string());
        self.recent.truncate(RECENT_KEPT);
    }
}

impl Row {
    /// The app IDs as the home screen shows them: as saved, or most used
    /// first (a stable sort, so ties keep their own order).
    pub fn ordered_apps(&self, counts: &LaunchCounts) -> Vec<String> {
        let mut apps = self.apps.clone();
        if self.order == RowOrder::MostUsed {
            apps.sort_by_key(|id| std::cmp::Reverse(counts.count(id)));
        }
        apps
    }
}

/// True for an ID that is safe as a file and folder name on every platform.
pub fn is_valid_id(id: &str) -> bool {
    (1..=40).contains(&id.len())
        && id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        && !id.starts_with('-')
        && !id.ends_with('-')
}

impl AppEntry {
    /// Checks what serde cannot. Returns every problem, in plain words.
    pub fn validate(&self) -> Result<(), Vec<String>> {
        let mut problems = Vec::new();
        if self.schema > APP_SCHEMA_VERSION {
            problems.push(format!("this app file was written by a newer launcher (schema {})", self.schema));
        }
        if !is_valid_id(&self.id) {
            problems.push(format!("app ID \"{}\" may use only a-z, 0-9 and -, up to 40 characters", self.id));
        }
        let name_chars = self.name.trim().chars().count();
        if name_chars == 0 || name_chars > MAX_NAME_CHARS {
            problems.push(format!("the name must have 1 to {MAX_NAME_CHARS} characters"));
        }
        match &self.launch {
            Launch::Website { url, profile, installed_app_id, .. } => {
                // An installed web app starts from its ID; it needs no address.
                let address_needed = !(url.is_empty() && installed_app_id.is_some());
                if address_needed && !(url.starts_with("https://") || url.starts_with("http://")) {
                    problems.push("a website address must start with https:// or http://".into());
                }
                match profile {
                    ProfileMode::Shared(name) if !is_valid_id(name) => {
                        problems.push(format!("shared profile name \"{name}\" is not valid"));
                    }
                    ProfileMode::UserProfile(name) if !crate::shortcut::is_profile_directory(name) => {
                        problems.push(format!("browser profile name \"{name}\" is not valid"));
                    }
                    _ => {}
                }
                if let Some(id) = installed_app_id
                    && !crate::shortcut::is_app_id(id)
                {
                    problems.push(format!("installed web app ID \"{id}\" is not valid"));
                }
            }
            Launch::Program { command, .. } => {
                if command.trim().is_empty() {
                    problems.push("a program needs a command".into());
                }
            }
            Launch::Shortcut { path } => {
                if !is_shortcut_file(path) {
                    problems.push("a shortcut must be a .lnk, .url or .desktop file".into());
                }
            }
            Launch::BuiltIn { screen } => {
                if !crate::catalog::BUILT_IN_SCREENS.contains(&screen.as_str()) {
                    problems.push(format!("Tenfoot has no screen called \"{screen}\""));
                }
            }
            Launch::StoreApp { app_user_model_id } => {
                if !app_user_model_id.contains('!') {
                    problems.push("a Store app ID looks like Publisher.App_hash!App".into());
                }
            }
        }
        if problems.is_empty() { Ok(()) } else { Err(problems) }
    }
}

/// A file that stands for a program: Windows' `.lnk` and `.url`, Linux's
/// `.desktop`. All three are accepted everywhere, so a saved setup can move.
pub fn is_shortcut_file(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    [".lnk", ".url", ".desktop"].iter().any(|end| lower.ends_with(end))
}

impl RowsFile {
    /// One row called "Watch" holding the given apps: the Living Room default.
    pub fn single_row(apps: Vec<String>) -> RowsFile {
        RowsFile {
            schema: APP_SCHEMA_VERSION,
            rows: vec![Row { id: "watch".into(), title: "Watch".into(), apps, order: RowOrder::Own }],
            recently_used: false,
        }
    }

    /// Checks row IDs and titles. Returns every problem, in plain words.
    pub fn validate(&self) -> Result<(), Vec<String>> {
        let mut problems = Vec::new();
        let mut seen = std::collections::BTreeSet::new();
        for row in &self.rows {
            if !is_valid_id(&row.id) {
                problems.push(format!("row ID \"{}\" is not valid", row.id));
            }
            if !seen.insert(row.id.as_str()) {
                problems.push(format!("row ID \"{}\" is used twice", row.id));
            }
            let chars = row.title.trim().chars().count();
            if chars == 0 || chars > MAX_NAME_CHARS {
                problems.push(format!("row \"{}\" needs a title of 1 to {MAX_NAME_CHARS} characters", row.id));
            }
        }
        if problems.is_empty() { Ok(()) } else { Err(problems) }
    }

    /// Rows your way (Projectivy): a new empty row at the end, its ID made
    /// from the title. Returns the new row's ID.
    pub fn add_row(&mut self, title: &str) -> Result<String, String> {
        let title = title.trim();
        let chars = title.chars().count();
        if chars == 0 || chars > MAX_NAME_CHARS {
            return Err(format!("a row needs a title of 1 to {MAX_NAME_CHARS} characters"));
        }
        let base = crate::catalog::slug(title);
        let base = if base == "app" { "row".to_string() } else { base };
        let id = crate::catalog::unique_id(&base, |id| self.rows.iter().any(|r| r.id == id));
        self.rows.push(Row { id: id.clone(), title: title.to_string(), apps: Vec::new(), order: RowOrder::Own });
        Ok(id)
    }

    /// Removes a row; its apps are kept and go to the end of the first row
    /// that is left. The last row is never removed.
    pub fn remove_row(&mut self, id: &str) -> Result<(), String> {
        let at = self.row_index(id)?;
        if self.rows.len() == 1 {
            return Err("the last row cannot be removed".into());
        }
        let row = self.rows.remove(at);
        let first = &mut self.rows[0];
        for app in row.apps {
            if !first.apps.contains(&app) {
                first.apps.push(app);
            }
        }
        Ok(())
    }

    /// Moves a row up (`by` < 0) or down (`by` > 0), one place at a time;
    /// at either end it stays where it is.
    pub fn move_row(&mut self, id: &str, by: i32) -> Result<(), String> {
        let at = self.row_index(id)?;
        let to = (at as i64 + i64::from(by.signum())).clamp(0, self.rows.len() as i64 - 1) as usize;
        self.rows.swap(at, to);
        Ok(())
    }

    /// Moves an app to `row_id` at `index` (the end when `None` or past the
    /// end); within its own row this reorders it. The app leaves every other row.
    pub fn move_app(&mut self, app_id: &str, row_id: &str, index: Option<usize>) -> Result<(), String> {
        let to = self.row_index(row_id)?;
        if !self.rows.iter().any(|r| r.apps.iter().any(|a| a == app_id)) {
            return Err(format!("there is no tile called {app_id} on the home screen"));
        }
        for row in &mut self.rows {
            row.apps.retain(|a| a != app_id);
        }
        let apps = &mut self.rows[to].apps;
        let at = index.unwrap_or(apps.len()).min(apps.len());
        apps.insert(at, app_id.to_string());
        Ok(())
    }

    /// Moves an app one place along its row (`by` < 0 left, > 0 right),
    /// past the next app that is `shown` (an app whose file does not load
    /// stays in rows.json but is not on screen). Relative, so two quick
    /// presses move it twice. At the end of the row nothing changes.
    pub fn move_app_by(&mut self, app_id: &str, by: i32, shown: impl Fn(&str) -> bool) -> Result<(), String> {
        let not_here = || format!("there is no tile called {app_id} on the home screen");
        let row = self.rows.iter_mut().find(|r| r.apps.iter().any(|a| a == app_id)).ok_or_else(not_here)?;
        let at = row.apps.iter().position(|a| a == app_id).ok_or_else(not_here)?;
        let next = if by < 0 {
            row.apps[..at].iter().rposition(|a| shown(a))
        } else {
            row.apps[at + 1..].iter().position(|a| shown(a)).map(|i| at + 1 + i)
        };
        let end = if by < 0 { "first" } else { "last" };
        let to = next.ok_or_else(|| format!("it is already {end} in its row"))?;
        row.apps.swap(at, to);
        Ok(())
    }

    /// Moves an app one place (`move_app_by`); from the end of its row it goes
    /// on to the nearest end of the next row that home shows.
    pub fn step_app(&mut self, app_id: &str, by: i32, shown: impl Fn(&str) -> bool) -> Result<(), String> {
        if self.move_app_by(app_id, by, &shown).is_ok() {
            return Ok(());
        }
        let not_here = || format!("there is no tile called {app_id} on the home screen");
        let at = self.rows.iter().position(|r| r.apps.iter().any(|a| a == app_id)).ok_or_else(not_here)?;
        let visible = |r: &Row| r.apps.iter().any(|a| shown(a));
        let (next, index) = if by < 0 {
            (self.rows[..at].iter().rposition(visible), None)
        } else {
            (self.rows[at + 1..].iter().position(visible).map(|i| at + 1 + i), Some(0))
        };
        let end = if by < 0 { "first" } else { "last" };
        let row = next.map(|i| self.rows[i].id.clone()).ok_or_else(|| format!("it is already {end}"))?;
        self.move_app(app_id, &row, index)
    }

    /// Takes an app's tile off the home screen; the app itself stays.
    pub fn hide_app(&mut self, app_id: &str) -> Result<(), String> {
        if !self.rows.iter().any(|r| r.apps.iter().any(|a| a == app_id)) {
            return Err(format!("there is no tile called {app_id} on the home screen"));
        }
        for row in &mut self.rows {
            row.apps.retain(|a| a != app_id);
        }
        Ok(())
    }

    /// Moves a row up (`by` < 0) or down past the next row that home shows
    /// (one with an app that is `shown`), stepping over the rows it hides;
    /// with no such row that way nothing changes.
    pub fn move_row_past_hidden(&mut self, id: &str, by: i32, shown: impl Fn(&str) -> bool) -> Result<(), String> {
        let at = self.row_index(id)?;
        let visible = |r: &Row| r.apps.iter().any(|a| shown(a));
        let target = if by < 0 {
            self.rows[..at].iter().rposition(visible)
        } else {
            self.rows[at + 1..].iter().position(visible).map(|i| at + 1 + i)
        };
        let end = if by < 0 { "at the top" } else { "at the bottom" };
        let to = target.ok_or_else(|| format!("this row is already {end}"))?;
        let row = self.rows.remove(at);
        self.rows.insert(to, row);
        Ok(())
    }

    /// A row's order: my own or most used.
    pub fn set_order(&mut self, id: &str, order: RowOrder) -> Result<(), String> {
        let at = self.row_index(id)?;
        self.rows[at].order = order;
        Ok(())
    }

    fn row_index(&self, id: &str) -> Result<usize, String> {
        self.rows.iter().position(|r| r.id == id).ok_or_else(|| format!("there is no row called {id}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows(spec: &[(&str, &[&str])]) -> RowsFile {
        RowsFile {
            schema: APP_SCHEMA_VERSION,
            rows: spec
                .iter()
                .map(|(id, apps)| Row {
                    id: (*id).into(),
                    title: (*id).into(),
                    apps: apps.iter().map(|a| (*a).to_string()).collect(),
                    order: RowOrder::Own,
                })
                .collect(),
            recently_used: false,
        }
    }

    fn shape(r: &RowsFile) -> Vec<(String, Vec<String>)> {
        r.rows.iter().map(|r| (r.id.clone(), r.apps.clone())).collect()
    }

    /// Rows your way: add, remove (apps kept), move rows and apps.
    /// Order by use (owner, 9 December): an old rows.json reads as "my own";
    /// "most used" is written only when chosen; the sort is stable for ties
    /// and keeps apps never opened in their own order at the end.
    #[test]
    fn a_row_in_most_used_order() {
        let old: Row = serde_json::from_str(r#"{"id":"watch","title":"Watch","apps":["a","b"]}"#).unwrap();
        assert_eq!(old.order, RowOrder::Own);
        assert!(!serde_json::to_string(&old).unwrap().contains("order"));
        let mut r = rows(&[("watch", &["a", "b", "c", "d"])]);
        r.set_order("watch", RowOrder::MostUsed).unwrap();
        assert!(serde_json::to_string(&r).unwrap().contains(r#""order":"mostUsed""#));
        assert!(r.set_order("nope", RowOrder::MostUsed).is_err());
        let mut counts = LaunchCounts::default();
        for id in ["c", "c", "b", "d", "unknown"] {
            counts.add(id);
        }
        // c twice; b and d once each (a tie keeps b before d); a never.
        assert_eq!(r.rows[0].ordered_apps(&counts), ["c", "b", "d", "a"]);
        r.set_order("watch", RowOrder::Own).unwrap();
        assert_eq!(r.rows[0].ordered_apps(&counts), ["a", "b", "c", "d"]);
        let read: LaunchCounts = serde_json::from_str(r#"{"schema":1,"counts":{"c":2}}"#).unwrap();
        assert_eq!(read.count("c"), 2);
        assert_eq!(read.count("x"), 0);
        assert_eq!(serde_json::from_str::<LaunchCounts>("{}").unwrap(), LaunchCounts::default());
    }

    /// The automatic Recently used row: launches.json keeps the last apps
    /// opened, newest first (an app opened again moves to the front); rows.json
    /// says whether the row shows, written only when on. Old files read as off.
    #[test]
    fn recently_used_apps_newest_first() {
        let mut counts = LaunchCounts::default();
        for id in ["a", "b", "c", "a"] {
            counts.add(id);
        }
        assert_eq!(counts.recent, ["a", "c", "b"]);
        assert_eq!(counts.count("a"), 2, "counting still works");
        for i in 0..(RECENT_KEPT + 5) {
            counts.add(&format!("app-{i}"));
        }
        assert_eq!(counts.recent.len(), RECENT_KEPT, "only the last few are kept");
        assert_eq!(counts.recent[0], format!("app-{}", RECENT_KEPT + 4));
        let old: LaunchCounts = serde_json::from_str(r#"{"schema":1,"counts":{"c":2}}"#).unwrap();
        assert!(old.recent.is_empty());

        let old: RowsFile = serde_json::from_str(r#"{"schema":1,"rows":[]}"#).unwrap();
        assert!(!old.recently_used);
        assert!(!serde_json::to_string(&old).unwrap().contains("recentlyUsed"));
        let on = RowsFile { recently_used: true, ..old };
        assert!(serde_json::to_string(&on).unwrap().contains(r#""recentlyUsed":true"#));
    }

    /// The phone's arrows walk an app through the whole home screen.
    #[test]
    fn an_app_steps_from_row_to_row_and_can_be_hidden() {
        let shown = |id: &str| id != "ghost";
        let mut r = rows(&[("watch", &["a", "b"]), ("empty", &["ghost"]), ("play", &["c", "d"])]);
        r.step_app("b", 1, shown).unwrap();
        assert_eq!(
            (&r.rows[0].apps[..], &r.rows[2].apps[..]),
            (&["a".into()][..], &["b".into(), "c".into(), "d".into()][..])
        );
        r.step_app("b", 1, shown).unwrap();
        assert_eq!(r.rows[2].apps, ["c", "b", "d"]);
        r.step_app("c", -1, shown).unwrap();
        assert_eq!(r.rows[0].apps, ["a", "c"], "the end of the row before, past the empty one");
        for (id, by) in [("a", -1), ("d", 1), ("nope", 1)] {
            let before = r.clone();
            assert!(r.step_app(id, by, shown).is_err(), "{id}");
            assert_eq!(r, before, "{id}");
        }
        r.hide_app("a").unwrap();
        assert_eq!(r.rows[0].apps, ["c"]);
        assert!(r.hide_app("a").is_err());
    }

    #[test]
    fn tiles_move_one_shown_neighbour_at_a_time() {
        // Review #3/#8: a tile whose app file does not load ("ghost") stays
        // in rows.json but is not shown; Move left/right steps over it, and
        // two quick presses move twice.
        let shown = |id: &str| id != "ghost";
        let mut r = rows(&[("watch", &["a", "ghost", "b", "c"])]);
        r.move_app_by("b", -1, shown).unwrap();
        assert_eq!(r.rows[0].apps, ["b", "ghost", "a", "c"]);
        let mut r = rows(&[("watch", &["a", "ghost", "b", "c"])]);
        r.move_app_by("a", 1, shown).unwrap();
        r.move_app_by("a", 1, shown).unwrap();
        assert_eq!(r.rows[0].apps, ["b", "ghost", "c", "a"], "twice");
        let before = r.clone();
        assert!(r.move_app_by("a", 1, shown).is_err(), "already last");
        assert_eq!(r, before, "nothing changes at the end");
        assert!(r.move_app_by("zzz", 1, shown).is_err());
    }

    #[test]
    fn a_row_moves_past_the_rows_home_hides() {
        // Review #7: home hides rows with no shown tile, so moving a row
        // from home steps over them to the next row the person can see.
        let shown = |id: &str| id != "ghost";
        let mut r = rows(&[("watch", &["a"]), ("empty", &[]), ("only-ghost", &["ghost"]), ("games", &["d"])]);
        r.move_row_past_hidden("watch", 1, shown).unwrap();
        let ids: Vec<&str> = r.rows.iter().map(|r| r.id.as_str()).collect();
        assert_eq!(ids, ["empty", "only-ghost", "games", "watch"]);
        let before = r.clone();
        assert!(r.move_row_past_hidden("watch", 1, shown).is_err(), "already at the bottom");
        assert_eq!(r, before);
        r.move_row_past_hidden("watch", -1, shown).unwrap();
        let ids: Vec<&str> = r.rows.iter().map(|r| r.id.as_str()).collect();
        assert_eq!(ids, ["empty", "only-ghost", "watch", "games"]);
        assert!(r.move_row_past_hidden("watch", -1, shown).is_err(), "only hidden rows above");
    }

    #[test]
    fn rows_are_added_removed_and_moved() {
        let mut r = rows(&[("watch", &["a", "b", "c"]), ("games", &["d"])]);
        assert_eq!(r.add_row("  My Games! ").unwrap(), "my-games");
        assert_eq!(r.add_row("Watch").unwrap(), "watch-2");
        assert_eq!(r.add_row("***").unwrap(), "row");
        assert!(r.add_row("  ").is_err() && r.add_row(&"x".repeat(41)).is_err());
        assert_eq!(r.rows[2].title, "My Games!");
        r.validate().unwrap();

        let mut r = rows(&[("watch", &["a", "b", "c"]), ("games", &["d"])]);
        r.move_app("a", "watch", Some(2)).unwrap();
        assert_eq!(r.rows[0].apps, ["b", "c", "a"]);
        r.move_app("c", "games", None).unwrap();
        assert_eq!(shape(&r)[1].1, ["d", "c"]);
        r.move_app("b", "games", Some(0)).unwrap();
        assert_eq!(
            shape(&r),
            [("watch".into(), vec!["a".into()]), ("games".into(), vec!["b".into(), "d".into(), "c".into()])]
        );
        assert!(r.move_app("zzz", "watch", None).is_err() && r.move_app("a", "nowhere", None).is_err());

        r.move_row("games", -1).unwrap();
        assert_eq!(r.rows[0].id, "games");
        r.move_row("games", -1).unwrap();
        assert_eq!(r.rows[0].id, "games", "stays at the top");
        r.move_row("games", 5).unwrap();
        assert_eq!(r.rows[1].id, "games", "one place at a time");

        r.remove_row("games").unwrap();
        assert_eq!(shape(&r), [("watch".into(), vec!["a".into(), "b".into(), "d".into(), "c".into()])]);
        assert!(r.remove_row("watch").is_err(), "the last row stays");
        assert!(r.remove_row("nowhere").is_err());
    }

    /// Mutation-testing gaps: the exact title limit, the bottom row moving
    /// down, a tile in a later row, and which end the refusal names.
    #[test]
    fn row_and_tile_moves_at_the_edges() {
        let mut r = rows(&[("watch", &["a", "b"]), ("games", &["c", "d"])]);
        assert!(r.add_row(&"x".repeat(MAX_NAME_CHARS)).is_ok(), "exactly the limit is allowed");

        let mut r = rows(&[("watch", &["a"]), ("games", &["c"])]);
        r.move_row("games", 1).unwrap();
        assert_eq!(r.rows[1].id, "games", "the bottom row stays at the bottom");

        let shown = |_: &str| true;
        let mut r = rows(&[("watch", &["a", "b"]), ("games", &["c", "d"])]);
        r.move_app_by("d", -1, shown).unwrap();
        assert_eq!(r.rows[1].apps, ["d", "c"], "a tile in the second row moves");
        assert_eq!(r.rows[0].apps, ["a", "b"]);
        assert_eq!(r.move_app_by("d", -1, shown).unwrap_err(), "it is already first in its row");
        assert_eq!(r.move_app_by("c", 1, shown).unwrap_err(), "it is already last in its row");

        let mut r = rows(&[("watch", &["a"]), ("games", &["c"])]);
        assert_eq!(r.move_row_past_hidden("watch", -1, shown).unwrap_err(), "this row is already at the top");
        assert_eq!(r.move_row_past_hidden("games", 1, shown).unwrap_err(), "this row is already at the bottom");
    }

    fn website() -> AppEntry {
        AppEntry {
            schema: 1,
            keep_open: false,
            start_hidden: false,
            id: "youtube".into(),
            name: "YouTube".into(),
            launch: Launch::Website {
                url: "https://www.youtube.com/tv".into(),
                browser: BrowserChoice::Auto,
                window_mode: WindowMode::Fullscreen,
                user_agent: UserAgent::Television,
                profile: ProfileMode::Separate,
                installed_app_id: None,
                block_ads: None,
            },
            icon: IconSettings::default(),
            tile: TileStyle::default(),
            fullscreen: FullscreenMode::Auto,
        }
    }

    #[test]
    fn minimal_file_reads_with_defaults() {
        let json = r#"{"schema":1,"id":"stremio","name":"Stremio",
            "launch":{"kind":"website","url":"https://web.stremio.com"}}"#;
        let app: AppEntry = serde_json::from_str(json).unwrap();
        assert_eq!(app.fullscreen, FullscreenMode::Auto);
        assert_eq!(app.tile.background, TileBackground::Auto);
        assert!(app.icon.custom.is_none());
        match app.launch {
            Launch::Website { browser, window_mode, .. } => {
                assert_eq!(browser, BrowserChoice::Auto);
                assert_eq!(window_mode, WindowMode::Fullscreen);
            }
            other => panic!("expected a website, got {other:?}"),
        }
        app_is_valid(&website());
    }

    fn app_is_valid(app: &AppEntry) {
        assert_eq!(app.validate(), Ok(()));
    }

    #[test]
    fn round_trips_every_field() {
        let mut app = website();
        app.icon.custom = Some(IconRef::Cached { file: "custom/youtube.png".into(), themable: false });
        app.icon.resolved = Some(ResolvedIcon {
            source: IconSource::Manifest,
            file: "auto/youtube.png".into(),
            dominant_color: Some(HexColor::parse("#ff0033").unwrap()),
        });
        app.tile.background = TileBackground::Color { color: HexColor::parse("#202020").unwrap() };
        app.fullscreen = FullscreenMode::SendF11;
        let text = serde_json::to_string(&app).unwrap();
        assert!(text.contains(r#""fullscreen":"sendF11""#), "{text}");
        assert!(text.contains(r#""from":"cached""#), "{text}");
        let back: AppEntry = serde_json::from_str(&text).unwrap();
        assert_eq!(back, app);
    }

    #[test]
    fn newer_fields_are_ignored() {
        let json = r#"{"schema":1,"id":"a","name":"A","someday":true,
            "launch":{"kind":"program","command":"C:\\a.exe","future":1}}"#;
        let app: AppEntry = serde_json::from_str(json).unwrap();
        app_is_valid(&app);
    }

    #[test]
    fn validation_names_each_problem() {
        let mut app = website();
        app.id = "You Tube".into();
        app.name = String::new();
        app.launch = Launch::Website {
            url: "file:///c:/x".into(),
            browser: BrowserChoice::Brave,
            window_mode: WindowMode::App,
            user_agent: UserAgent::Default,
            profile: ProfileMode::Shared("../x".into()),
            installed_app_id: None,
            block_ads: None,
        };
        let problems = app.validate().unwrap_err();
        assert_eq!(problems.len(), 4, "{problems:?}");
    }

    fn installed_pwa(profile: &str, app_id: Option<&str>, url: &str) -> AppEntry {
        AppEntry {
            launch: Launch::Website {
                url: url.into(),
                browser: BrowserChoice::Chrome,
                window_mode: WindowMode::App,
                user_agent: UserAgent::Default,
                profile: ProfileMode::UserProfile(profile.into()),
                installed_app_id: app_id.map(str::to_string),
                block_ads: None,
            },
            ..website()
        }
    }

    #[test]
    fn an_installed_web_app_in_the_users_profile_round_trips_and_needs_no_address() {
        let app = installed_pwa("Profile 1", Some("abcdefghijklmnopabcdefghijklmnop"), "");
        let text = serde_json::to_string(&app).unwrap();
        assert!(text.contains(r#""profile":{"userProfile":"Profile 1"}"#), "{text}");
        assert!(text.contains(r#""installedAppId":"abcdefghijklmnopabcdefghijklmnop""#), "{text}");
        assert_eq!(serde_json::from_str::<AppEntry>(&text).unwrap(), app);
        app_is_valid(&app);
    }

    #[test]
    fn an_installed_web_app_is_checked() {
        let id = "abcdefghijklmnopabcdefghijklmnop";
        assert_eq!(installed_pwa("Default", None, "").validate().unwrap_err().len(), 1, "no address and no app ID");
        assert_eq!(installed_pwa("..", Some(id), "").validate().unwrap_err().len(), 1, "a profile name that is a path");
        assert_eq!(installed_pwa(r"a\b", Some(id), "").validate().unwrap_err().len(), 1);
        assert_eq!(installed_pwa("", Some(id), "").validate().unwrap_err().len(), 1);
        assert_eq!(installed_pwa("Default", Some("../x"), "").validate().unwrap_err().len(), 1, "not an app ID");
        app_is_valid(&installed_pwa("Default", None, "https://music.example/"));
    }

    #[test]
    fn ids() {
        assert!(is_valid_id("roku-channel"));
        assert!(is_valid_id("a1"));
        assert!(!is_valid_id(""));
        assert!(!is_valid_id("-a"));
        assert!(!is_valid_id("A"));
        assert!(!is_valid_id("a/b"));
        assert!(!is_valid_id(&"a".repeat(41)));
    }

    #[test]
    fn icon_order_puts_owner_first_and_monogram_last() {
        for launch in [website().launch, Launch::Program { command: "x.exe".into(), args: vec![], working_dir: None }] {
            let order = icon_source_order(&launch);
            assert_eq!(order.first(), Some(&IconSource::Custom));
            assert_eq!(order.last(), Some(&IconSource::Monogram));
        }
        let web = icon_source_order(&website().launch);
        let pos = |s| web.iter().position(|x| *x == s).unwrap();
        assert!(pos(IconSource::Manifest) < pos(IconSource::AppleTouch));
        assert!(pos(IconSource::AppleTouch) < pos(IconSource::Favicon));
        assert!(pos(IconSource::Favicon) < pos(IconSource::Bundled));
    }

    #[test]
    fn rows_validate() {
        let mut rows = RowsFile::single_row(vec!["youtube".into()]);
        assert_eq!(rows.validate(), Ok(()));
        rows.rows.push(rows.rows[0].clone());
        assert_eq!(rows.validate().unwrap_err().len(), 1);
    }

    /// Mutation testing (docs/testing/mutants.md): the limits are exact.
    #[test]
    fn name_and_title_limits_are_exact_and_newer_schemas_are_refused() {
        let mut app = website();
        app.name = "n".repeat(MAX_NAME_CHARS);
        app_is_valid(&app);
        app.name = "n".repeat(MAX_NAME_CHARS + 1);
        assert_eq!(app.validate().unwrap_err().len(), 1);
        app.name = "  ".into();
        assert_eq!(app.validate().unwrap_err().len(), 1);
        let mut app = website();
        app.schema = APP_SCHEMA_VERSION + 1;
        assert!(app.validate().unwrap_err()[0].contains("newer launcher"));

        let row = |title: &str| Row { id: "watch".into(), title: title.into(), apps: vec![], order: RowOrder::Own };
        let rows = |title: &str| RowsFile { schema: 1, rows: vec![row(title)], recently_used: false };
        assert_eq!(rows(&"t".repeat(MAX_NAME_CHARS)).validate(), Ok(()));
        assert_eq!(rows(&"t".repeat(MAX_NAME_CHARS + 1)).validate().unwrap_err().len(), 1);
        assert_eq!(rows(" ").validate().unwrap_err().len(), 1);
    }

    /// `keepOpen` and `startHidden` are written only when on.
    #[test]
    fn keep_open_and_start_hidden_are_written_only_when_on() {
        let mut app = website();
        let off = serde_json::to_string(&app).unwrap();
        assert!(!off.contains("keepOpen") && !off.contains("startHidden"), "{off}");
        app.keep_open = true;
        app.start_hidden = true;
        let on = serde_json::to_string(&app).unwrap();
        assert!(on.contains(r#""keepOpen":true"#) && on.contains(r#""startHidden":true"#), "{on}");
        assert_eq!(serde_json::from_str::<AppEntry>(&on).unwrap(), app);
    }

    /// Themed icons (owner, 20 December 2026): an older cached picture is
    /// the person's own and is never recoloured; the flag is written only
    /// when it is set.
    #[test]
    fn a_cached_picture_is_the_persons_own_unless_marked() {
        let old: IconRef = serde_json::from_str(r#"{"from":"cached","file":"custom/a.png"}"#).unwrap();
        assert_eq!(old, IconRef::Cached { file: "custom/a.png".into(), themable: false });
        assert_eq!(serde_json::to_string(&old).unwrap(), r#"{"from":"cached","file":"custom/a.png"}"#);
        let logo = IconRef::Cached { file: "custom/a.png".into(), themable: true };
        let text = serde_json::to_string(&logo).unwrap();
        assert!(text.contains(r#""themable":true"#), "{text}");
        assert_eq!(serde_json::from_str::<IconRef>(&text).unwrap(), logo);
    }
}
