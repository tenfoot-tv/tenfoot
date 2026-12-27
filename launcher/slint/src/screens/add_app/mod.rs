//! "Add an app" (the app library, built on slint-rebuild; plan-amendments
//! "Find and add apps from inside Tenfoot" and "App types"). Opened from the
//! home screens' "Add an app" tile and after the setup wizard when "add my
//! own apps" was chosen. The same in every shell.
//!
//! - **The library:** Tenfoot's own list (`resources/catalog.json`, served by
//!   the daemon as `catalog {categories / search}`), browsed by category or
//!   searched; OK on an entry adds it at once (`catalog add`). A Windows app
//!   that is not on this PC says "Install" when Tenfoot can install it (its
//!   own script or winget, `catalog install`, then its tile is added), and
//!   "Install first" otherwise.
//! - **Apps on this PC:** Start-menu and desktop shortcuts and Store apps,
//!   listed read only by the daemon (`installedApps`); OK adds one (`addApp`).
//! - **A website or web app** (full screen, or a PWA-style app window) and **a
//!   program or shortcut** (`.exe` with options, `.lnk`, `.url`), typed with
//!   the core's text entry (`Ctx::request_text`, the keyboard choice).
//! - **The Windows app store** (owner, 12 December 2026): a finished search
//!   of 2 letters or more also asks the daemon (`catalog packages`), which
//!   looks in winget's own source and the Microsoft Store; the packages are
//!   a second list under Tenfoot's own. OK on one asks the daemon to install
//!   it (`catalog install`, `winget:<id>` or `msstore:<id>`), which then adds
//!   its tile; one install at a time.
//!
//! Rule 1: the screen starts and scans nothing itself; the daemon writes the
//! tile under a free ID (nothing is overwritten) in the chosen row.
//!
//! Views: "" (the library), "installed", "website", "program", and for the
//! pictures "nothing" (nothing found), "browse" (the file browser) and
//! "store" (the library searched for "vlc", the Windows app store's list).

use std::collections::BTreeSet;
use std::rc::Rc;

use launcher_core::apps::WindowMode;
use launcher_core::catalog::{self, Catalog};
use launcher_core::icons::requests::BrowseWant;
use launcher_core::protocol::{
    CatalogEntry, CatalogKind, CatalogReply, CatalogRequest, DaemonMessage, InstalledApp, InstalledKind, Package,
    PackageSource, UiMessage,
};
use slint::{ComponentHandle, ModelRc, VecModel};

use super::{Ctx, Screen, TextMode, TextRequest};
use crate::core::browser::folder_name;
use crate::{AddAppState, ChoiceData, LibEntry};

pub const VIEWS: &[&str] = &["", "installed", "website", "program", "nothing", "browse", "store"];

/// `row=<row id>`: opened from a home screen's row, which new tiles go in.
pub const ROW_VIEW: &str = "row=";

/// The "nothing" view's search (the empty-results state, redesign §3.8):
/// words no app in the list has.
const NOTHING_QUERY: &str = "Quilting club";
/// The "store" view's search (the Windows app store's list, for the pictures).
const STORE_QUERY: &str = "vlc";
/// The shortest search sent to the Windows app store.
const STORE_MIN_CHARS: usize = 2;

/// The Back handler of the views under the library.
const SUB: &str = "add-sub";
/// The program's file, from the file picker (`Ctx::pick`).
const PROGRAM_FILE: &str = "program";
/// On Android TV only the TV's own apps can be added: Tenfoot's list holds websites and Windows programs.
const ANDROID: bool = cfg!(target_os = "android");
/// The most apps on this PC listed at once (a long list is slow to walk with
/// the remote; the filter finds the rest).
const MAX_INSTALLED: usize = 60;

pub fn make() -> Box<dyn Screen> {
    Box::new(AddApp::default())
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum View {
    #[default]
    Library,
    Installed,
    Website,
    Program,
}

impl View {
    fn name(self) -> &'static str {
        match self {
            View::Library => "library",
            View::Installed => "installed",
            View::Website => "website",
            View::Program => "program",
        }
    }

    fn title(self) -> &'static str {
        match self {
            View::Library => "Add an app",
            View::Installed if ANDROID => "Add an app",
            View::Installed => "Apps on this PC",
            View::Website => "Add a website",
            View::Program => "Add a program",
        }
    }

    /// The library's button that opens it (the focus goes back there).
    fn opener(self) -> &'static str {
        match self {
            View::Library => "add-search",
            View::Installed => "add-open-installed",
            View::Website => "add-open-website",
            View::Program => "add-open-program",
        }
    }
}

#[derive(Default)]
struct AddApp {
    view: View,
    categories: Vec<String>,
    /// Index into `categories`; `None` for all.
    category: Option<usize>,
    query: String,
    entries: Vec<CatalogEntry>,
    /// Windows apps of `entries` found on this PC.
    here: BTreeSet<String>,
    searching: bool,
    /// The row new tiles go in (`None`: the first).
    row: Option<String>,
    /// The last result: (sentence, is a problem).
    message: Option<(String, bool)>,
    installed: Option<Vec<InstalledApp>>,
    installed_note: Option<String>,
    filter: String,
    /// Apps on this PC added during this visit (their targets).
    added: BTreeSet<String>,
    /// The installed app an `addApp` is for.
    adding: Option<String>,
    /// The tile just added from the website or program form (its id), for
    /// "Choose its picture" (Saturday item 6).
    picture_for: Option<String>,
    web_address: String,
    web_name: String,
    web_app: bool,
    prog_path: String,
    prog_args: String,
    prog_name: String,
    /// The "nothing" view: focus the way on once the empty answer is in.
    focus_escape: bool,
    /// The Windows app store: the search its list is for ("" when none was
    /// asked), the packages, and whether the answer is still on its way.
    store_query: String,
    packages: Vec<Package>,
    store_looking: bool,
    /// Why the store could not be searched (no winget), from the daemon.
    store_note: Option<String>,
    /// The package being installed (its entry ID): one at a time.
    installing: Option<String>,
    /// Packages installed during this visit: entry ID and whether a tile was added.
    installed_pkgs: Vec<(String, bool)>,
    /// The last message is about a package (it shows under the store's list).
    message_in_store: bool,
    /// The "store" view: focus the first package once the answer is in.
    focus_store: bool,
}

fn state<'a>(ctx: &'a Ctx) -> AddAppState<'a> {
    ctx.ui.global::<AddAppState>()
}

fn model<T: Clone + 'static>(items: Vec<T>) -> ModelRc<T> {
    ModelRc::from(Rc::new(VecModel::from(items)))
}

fn region_words(code: &str) -> String {
    match code {
        "US" => "Only in the US".into(),
        "GB" => "Only in the UK".into(),
        other => format!("Only in {other}"),
    }
}

/// An entry's tags in words: remote, account, region.
fn tags(e: &CatalogEntry) -> String {
    let mut t = vec![if e.remote_friendly { "Works with the remote" } else { "May need a mouse" }.to_string()];
    if e.sign_in {
        t.push("Needs an account".into());
    }
    if let Some(r) = &e.region {
        t.push(region_words(r));
    }
    t.push(match e.kind {
        CatalogKind::Website => "Website".into(),
        CatalogKind::WindowsApp if cfg!(windows) => "Windows app".into(),
        CatalogKind::WindowsApp => "Program".into(),
        CatalogKind::BuiltIn => "Part of Tenfoot".into(),
    });
    t.join(" · ")
}

/// What a typed file is, in words.
/// In a browser a link starts an app; there are no files to start.
const WEB: bool = cfg!(target_arch = "wasm32");
const LINK_WANTED: &str = "Type a link that starts with steam:, spotify: or tidal:.";

/// The name a program's tile gets when none is typed.
fn program_name(path: &str) -> String {
    let link = if WEB { catalog::app_link_name(path) } else { None };
    link.map_or_else(|| catalog::name_from_path(path), str::to_owned)
}

fn file_kind(path: &str) -> &'static str {
    if WEB {
        return if path.trim().is_empty() || catalog::app_link_name(path).is_some() { "" } else { LINK_WANTED };
    }
    let lower = path.trim().trim_matches('"').to_ascii_lowercase();
    if lower.is_empty() {
        ""
    } else if lower.ends_with(".exe") {
        "A program. The options below are given to it when it starts."
    } else if lower.ends_with(".lnk") || lower.ends_with(".url") {
        "A shortcut. It starts what it points to; options are not used."
    } else {
        "Type the full path of an .exe, .lnk or .url file."
    }
}

impl AddApp {
    fn category_name(&self) -> Option<&str> {
        self.category.and_then(|i| self.categories.get(i)).map(String::as_str)
    }

    fn on_home(ctx: &Ctx, app_id: &str) -> bool {
        ctx.shared.find_tile(app_id).is_some()
    }

    fn search(&mut self, ctx: &mut Ctx) {
        self.searching = true;
        let category = self.category_name().map(str::to_string);
        ctx.send(UiMessage::Catalog(CatalogRequest::Search { query: self.query.clone(), category }));
    }

    /// Asks the Windows app store for the search (once it is finished, not at
    /// every key): 2 letters or more, else its list goes away.
    fn find_packages(&mut self, ctx: &mut Ctx) {
        let query = self.query.trim().to_string();
        self.packages.clear();
        self.store_note = None;
        if query.chars().count() < STORE_MIN_CHARS {
            self.store_query.clear();
            self.store_looking = false;
            return;
        }
        self.store_query = query.clone();
        self.store_looking = true;
        ctx.send(UiMessage::Catalog(CatalogRequest::Packages { query }));
    }

    /// A package as a row of the store's list.
    fn package_entry(&self, p: &Package) -> LibEntry {
        let id = p.entry_id();
        let from = match p.source {
            PackageSource::Winget => "From winget",
            PackageSource::Msstore => "From the Microsoft Store",
        };
        let done = self.installed_pkgs.iter().find(|(e, _)| *e == id).map(|(_, tile)| *tile);
        let (status, ready, said) = match done {
            _ if self.installing.as_deref() == Some(id.as_str()) => ("Installing…", false, "Installing now."),
            Some(true) => ("Added", false, "Installed and on the home screen."),
            Some(false) => ("Installed", false, "Installed. Find it under Apps on this PC."),
            None => ("Install", true, "Press OK to install it and add it to the home screen."),
        };
        let version = p.version.as_deref().map(|v| format!("Version {v}")).unwrap_or_default();
        LibEntry {
            name: p.name.as_str().into(),
            about: from.into(),
            label: format!("{}. {from}. {said}", p.name).into(),
            tags: version.into(),
            status: status.into(),
            ready,
        }
    }

    /// The line over the store's list: looking, nothing found, or why not.
    fn store_list_note(&self) -> String {
        if self.store_looking {
            if cfg!(windows) { "Looking in the Windows app store…" } else { "Looking…" }.into()
        } else if let Some(note) = &self.store_note {
            note.clone()
        } else if self.packages.is_empty() && !self.store_query.is_empty() {
            "Nothing in the Windows app store for that.".into()
        } else {
            String::new()
        }
    }

    fn install_package(&mut self, ctx: &mut Ctx, index: usize) {
        let Some(p) = self.packages.get(index).cloned() else { return };
        let id = p.entry_id();
        if self.installing.is_some() {
            return self.say_store(ctx, "Another app is still being added. Try again when it is done.", false);
        }
        if self.installed_pkgs.iter().any(|(e, _)| *e == id) {
            return self.say_store(ctx, format!("{} is already installed.", p.name), false);
        }
        let row_id = Some(self.row_id(ctx)).filter(|r| !r.is_empty());
        ctx.send(UiMessage::Catalog(CatalogRequest::Install {
            entry_id: id.clone(),
            row_id,
            name: Some(p.name.clone()),
        }));
        self.installing = Some(id);
        self.say_store(ctx, format!("Getting {} from the Windows app store…", p.name), false);
    }

    fn say_store(&mut self, ctx: &Ctx, text: impl Into<String>, problem: bool) {
        self.message = Some((text.into(), problem));
        self.message_in_store = true;
        self.show(ctx);
    }

    /// An install's progress or end (`catalog progress / done / failed`).
    fn package_reply(&mut self, reply: &CatalogReply) {
        let (entry, message, problem) = match reply {
            CatalogReply::Progress { entry_id, message, .. } => (Some(entry_id), message, false),
            CatalogReply::Done { entry_id, message, .. } => (Some(entry_id), message, false),
            CatalogReply::Failed { entry_id, message } => (entry_id.as_ref(), message, true),
            _ => return,
        };
        let ours = entry.is_some_and(|e| self.installing.as_ref() == Some(e));
        let package = entry.is_some_and(|e| e.starts_with("winget:") || e.starts_with("msstore:"));
        self.message = Some((message.clone(), problem));
        self.message_in_store = package;
        if !ours {
            return;
        }
        match reply {
            CatalogReply::Done { entry_id, app_id, .. } if package => {
                self.installing = None;
                self.installed_pkgs.push((entry_id.clone(), app_id.is_some()));
            }
            // An entry in Tenfoot's own list: it is on this PC now.
            CatalogReply::Done { entry_id, .. } => {
                self.installing = None;
                self.here.insert(entry_id.clone());
            }
            CatalogReply::Failed { .. } => self.installing = None,
            _ => {}
        }
    }

    /// The installed apps that match the filter, at most `MAX_INSTALLED`.
    fn shown_installed(&self) -> (Vec<&InstalledApp>, usize) {
        let wanted = catalog::words(&self.filter);
        let all: Vec<&InstalledApp> = self
            .installed
            .iter()
            .flatten()
            .filter(|a| {
                let name = catalog::words(&a.name);
                wanted.iter().all(|w| name.iter().any(|n| n.contains(w.as_str())))
            })
            .collect();
        let total = all.len();
        (all.into_iter().take(MAX_INSTALLED).collect(), total)
    }

    fn library_entry(&self, ctx: &Ctx, e: &CatalogEntry) -> LibEntry {
        let added = Self::on_home(ctx, &e.id);
        let here = e.kind != CatalogKind::WindowsApp || self.here.contains(&e.id);
        let (status, ready, said) = if added {
            ("Added", false, "Already on the home screen.")
        } else if here {
            ("Add", true, "Press OK to add it.")
        } else if self.installing.as_deref() == Some(e.id.as_str()) {
            ("Installing…", false, "Installing now.")
        } else if catalog::can_install(e) {
            ("Install", true, "Not on this PC yet. Press OK to install it and add it.")
        } else if WEB {
            ("Needs the app", false, "A web browser can’t start it. Get the Tenfoot app to use it.")
        } else {
            ("Install first", false, "Not on this PC yet. Install it first.")
        };
        let tags = tags(e);
        LibEntry {
            name: e.name.as_str().into(),
            about: e.about.as_str().into(),
            label: format!("{}. {} {}. {said}", e.name, e.about, tags).into(),
            tags: tags.into(),
            status: status.into(),
            ready,
        }
    }

    fn show(&self, ctx: &Ctx) {
        let s = state(ctx);
        s.set_view(self.view.name().into());
        s.set_title(self.view.title().into());
        let rows: Vec<ChoiceData> = ctx
            .shared
            .rows
            .iter()
            .map(|r| ChoiceData { value: r.id.as_str().into(), label: r.title.as_str().into(), disabled: false })
            .collect();
        let row = self.row.clone().or_else(|| ctx.shared.rows.first().map(|r| r.id.clone())).unwrap_or_default();
        s.set_rows(model(rows));
        s.set_row(row.into());
        s.set_query(self.query.as_str().into());
        let mut cats = vec![ChoiceData { value: "all".into(), label: "All".into(), disabled: false }];
        cats.extend(self.categories.iter().enumerate().map(|(i, c)| ChoiceData {
            value: i.to_string().into(),
            label: c.into(),
            disabled: false,
        }));
        s.set_categories(model(cats));
        s.set_category(self.category.map_or_else(|| "all".to_string(), |i| i.to_string()).into());
        let entries: Vec<LibEntry> = self.entries.iter().map(|e| self.library_entry(ctx, e)).collect();
        s.set_entries(model(entries));
        s.set_picture_for(self.picture_for.clone().unwrap_or_default().into());
        let (message, warning) = self.message.clone().unwrap_or_default();
        // A package's progress shows under the store's list, where the focus is.
        let (here, store) = if self.message_in_store { ("", message.as_str()) } else { (message.as_str(), "") };
        s.set_message(here.into());
        s.set_message_warning(warning);
        s.set_store_message(store.into());
        s.set_store_shown(!self.store_query.is_empty());
        s.set_store_note(self.store_list_note().into());
        s.set_store_waiting(self.store_looking);
        s.set_store_busy(self.installing.is_some());
        let packages: Vec<LibEntry> = self.packages.iter().map(|p| self.package_entry(p)).collect();
        s.set_packages(model(packages));
        let (installed, total) = self.shown_installed();
        let rows_installed: Vec<LibEntry> = installed
            .iter()
            .map(|a| {
                let added = self.added.contains(&a.target);
                let kind = match a.kind {
                    InstalledKind::Shortcut => "Shortcut",
                    InstalledKind::StoreApp => "Store app",
                };
                let (status, said) = if added { ("Added", "Added.") } else { ("Add", "Press OK to add it.") };
                LibEntry {
                    name: a.name.as_str().into(),
                    about: kind.into(),
                    tags: "".into(),
                    status: status.into(),
                    ready: !added,
                    label: format!("{}, {kind}. {said}", a.name).into(),
                }
            })
            .collect();
        s.set_installed(model(rows_installed));
        s.set_filter(self.filter.as_str().into());
        s.set_list_note(self.list_note(total).into());
        s.set_escape(self.escape(total).into());
        s.set_web_address(self.web_address.as_str().into());
        s.set_web_name(self.web_name.as_str().into());
        s.set_web_mode(if self.web_app { "app" } else { "full" }.into());
        s.set_prog_path(self.prog_path.as_str().into());
        s.set_prog_args(self.prog_args.as_str().into());
        s.set_prog_name(self.prog_name.as_str().into());
        s.set_prog_kind(file_kind(&self.prog_path).into());
        let (name, letters) = self.tile_preview();
        s.set_tile_name(name.into());
        s.set_tile_letters(letters.into());
    }

    /// The name and letters the new tile would get (the website or program
    /// view's preview): the typed name, or the one taken from the address or file.
    fn tile_preview(&self) -> (String, String) {
        let typed = |n: &str| Some(catalog::tidy_name(n)).filter(|n| !n.is_empty());
        let name = match self.view {
            View::Website => typed(&self.web_name)
                .or_else(|| catalog::normalise_url(&self.web_address).map(|u| catalog::name_from_url(&u))),
            View::Program => {
                let path = self.prog_path.trim().trim_matches('"');
                typed(&self.prog_name).or_else(|| (!path.is_empty()).then(|| program_name(path)))
            }
            _ => None,
        }
        .unwrap_or_default();
        let letters = match crate::data::monogram(&name) {
            crate::data::TileIcon::Monogram(l) => l,
            _ => String::new(),
        };
        (name, letters)
    }

    /// Nothing found: the one way on under the note (redesign §3.8).
    fn escape(&self, installed_total: usize) -> &'static str {
        match self.view {
            View::Library if self.entries.is_empty() && !self.searching => "website",
            View::Installed if !ANDROID && self.installed.is_some() && installed_total == 0 => "program",
            _ => "",
        }
    }

    fn list_note(&self, installed_total: usize) -> String {
        match self.view {
            View::Library if self.entries.is_empty() && self.searching => "Looking…".into(),
            View::Library if self.entries.is_empty() => "Nothing found. Try a shorter name.".into(),
            View::Installed => match &self.installed {
                None => {
                    if ANDROID { "Looking for the apps on this TV…" } else { "Looking for the apps on this PC…" }.into()
                }
                Some(_) => {
                    let mut note = match installed_total {
                        0 if self.filter.is_empty() => {
                            if ANDROID { "No apps were found on this TV." } else { "No apps were found on this PC." }
                                .to_string()
                        }
                        0 => if ANDROID {
                            "No app on this TV has that name."
                        } else {
                            "No app on this PC has that name."
                        }
                        .to_string(),
                        n if n > MAX_INSTALLED => {
                            format!("Showing {MAX_INSTALLED} of {n}. Type part of a name to find the others.")
                        }
                        _ => String::new(),
                    };
                    if let Some(extra) = &self.installed_note {
                        note = format!("{note} {extra}").trim().to_string();
                    }
                    note
                }
            },
            _ => String::new(),
        }
    }

    fn open_view(&mut self, ctx: &mut Ctx, view: View) {
        self.view = view;
        self.message = None;
        self.picture_for = None;
        match view {
            View::Library => {}
            View::Installed => {
                if self.installed.is_none() {
                    ctx.send(UiMessage::InstalledApps);
                }
                ctx.push_back(SUB);
            }
            View::Website | View::Program => ctx.push_back(SUB),
        }
        self.show(ctx);
        let first = match view {
            View::Library => "add-search",
            View::Installed => "add-installed-filter",
            View::Website => "add-web-address",
            View::Program => "add-prog-path",
        };
        ctx.focus_item(first);
    }

    fn pick_program(ctx: &mut Ctx) {
        ctx.pick(PROGRAM_FILE, "Choose a program", BrowseWant::Program);
    }

    fn back_to_library(&mut self, ctx: &mut Ctx) {
        if ANDROID {
            return ctx.close();
        }
        let from = self.view;
        ctx.pop_back(SUB);
        self.view = View::Library;
        self.message = None;
        self.show(ctx);
        ctx.focus_item(from.opener());
    }

    fn say(&mut self, ctx: &Ctx, text: impl Into<String>, problem: bool) {
        self.message = Some((text.into(), problem));
        self.message_in_store = false;
        self.show(ctx);
    }

    fn add_entry(&mut self, ctx: &mut Ctx, index: usize) {
        let Some(e) = self.entries.get(index).cloned() else { return };
        if Self::on_home(ctx, &e.id) {
            return self.say(ctx, format!("{} is already on the home screen.", e.name), false);
        }
        if e.kind == CatalogKind::WindowsApp && !self.here.contains(&e.id) && catalog::can_install(&e) {
            if self.installing.is_some() {
                return self.say(ctx, "Another app is still being added. Try again when it is done.", false);
            }
            let row_id = Some(self.row_id(ctx)).filter(|r| !r.is_empty());
            ctx.send(UiMessage::Catalog(CatalogRequest::Install { entry_id: e.id.clone(), row_id, name: None }));
            self.installing = Some(e.id.clone());
            return self.say(ctx, format!("Installing {}…", e.name), false);
        }
        if e.kind == CatalogKind::WindowsApp && !self.here.contains(&e.id) {
            if WEB {
                let text = format!("A web browser can’t start {}. Get the Tenfoot app to use it.", e.name);
                return self.say(ctx, text, true);
            }
            let from = if cfg!(windows) {
                "from its maker’s website or the Microsoft Store"
            } else {
                "with this computer’s own app store or package program"
            };
            let text = format!("{} is not on this PC yet. Install it {from}, then add it here.", e.name);
            return self.say(ctx, text, true);
        }
        let row_id = self.row_id(ctx);
        ctx.send(UiMessage::Catalog(CatalogRequest::Add { entry_id: e.id.clone(), row_id }));
        self.say(ctx, format!("Adding {}…", e.name), false);
    }

    fn row_id(&self, ctx: &Ctx) -> String {
        self.row.clone().or_else(|| ctx.shared.rows.first().map(|r| r.id.clone())).unwrap_or_default()
    }

    fn add(&mut self, ctx: &mut Ctx, app: launcher_core::apps::AppEntry) {
        let name = app.name.clone();
        let row_id = Some(self.row_id(ctx)).filter(|r| !r.is_empty());
        ctx.send(UiMessage::AddApp { app: Box::new(app), row_id });
        self.say(ctx, format!("Adding {name}…"), false);
    }

    fn add_installed(&mut self, ctx: &mut Ctx, index: usize) {
        let Some(app) = self.shown_installed().0.get(index).map(|a| (*a).clone()) else { return };
        if self.added.contains(&app.target) {
            return self.say(ctx, format!("{} is already on the home screen.", app.name), false);
        }
        self.adding = Some(app.target.clone());
        self.add(ctx, catalog::installed_app(&app));
    }

    fn add_website(&mut self, ctx: &mut Ctx) {
        let Some(url) = catalog::normalise_url(&self.web_address) else {
            return self.say(ctx, "Type a web address first, for example example.com.", true);
        };
        let name = Some(catalog::tidy_name(&self.web_name)).filter(|n| !n.is_empty());
        let name = name.unwrap_or_else(|| catalog::name_from_url(&url));
        let mode = if self.web_app { WindowMode::App } else { WindowMode::Fullscreen };
        self.add(ctx, catalog::website_app(&name, &url, mode));
    }

    fn add_program(&mut self, ctx: &mut Ctx) {
        let path = self.prog_path.trim().trim_matches('"').to_string();
        let lower = path.to_ascii_lowercase();
        if WEB {
            if catalog::app_link_name(&path).is_none() {
                return self.say(ctx, LINK_WANTED, true);
            }
        } else if !(lower.ends_with(".exe") || lower.ends_with(".lnk") || lower.ends_with(".url")) {
            return self.say(ctx, "Type the full path of an .exe, .lnk or .url file first.", true);
        }
        let name = Some(catalog::tidy_name(&self.prog_name)).filter(|n| !n.is_empty());
        let name = name.unwrap_or_else(|| program_name(&path));
        self.add(ctx, catalog::program_app(&name, &path, catalog::split_args(&self.prog_args)));
    }

    fn ask(ctx: &mut Ctx, key: &str, title: &str, mode: TextMode, initial: &str) {
        ctx.request_text(TextRequest {
            key: key.into(),
            mode,
            title: title.into(),
            initial: initial.into(),
            max_len: None,
        });
    }
}

impl Screen for AddApp {
    fn enter(&mut self, ctx: &mut Ctx, view: &str) {
        *self = AddApp { searching: true, ..AddApp::default() };
        self.row =
            view.strip_prefix(ROW_VIEW).filter(|id| ctx.shared.rows.iter().any(|r| r.id == *id)).map(str::to_owned);
        // "search <words>" said aloud (voice to text) opens the library on those words.
        if let Some(words) = ctx.shared.voice_search.borrow_mut().take() {
            self.query = words;
        }
        if view == "nothing" {
            self.query = NOTHING_QUERY.into();
            self.focus_escape = true;
        }
        if view == "store" {
            self.query = STORE_QUERY.into();
            self.focus_store = true;
        }
        ctx.send(UiMessage::Catalog(CatalogRequest::Categories));
        self.search(ctx);
        // Words said aloud (or a picture's search) are a finished search.
        self.find_packages(ctx);
        self.show(ctx);
        match view {
            _ if ANDROID => self.open_view(ctx, View::Installed),
            "installed" => self.open_view(ctx, View::Installed),
            "website" => self.open_view(ctx, View::Website),
            "program" => self.open_view(ctx, View::Program),
            "browse" => {
                self.open_view(ctx, View::Program);
                Self::pick_program(ctx);
            }
            _ => ctx.focus_item("add-search"),
        }
    }

    fn select(&mut self, ctx: &mut Ctx, item: &str) {
        let index = |prefix: &str| item.strip_prefix(prefix).and_then(|i| i.parse::<usize>().ok());
        match item {
            "add-back" if self.view == View::Library => ctx.close(),
            "add-prog-browse" => Self::pick_program(ctx),
            "add-picture" => {
                if let Some(id) = self.picture_for.clone() {
                    let row = self.row.clone().or_else(|| ctx.shared.rows.first().map(|r| r.id.clone()));
                    ctx.open_tile_menu(&id, &row.unwrap_or_default());
                }
            }
            "add-back" => self.back_to_library(ctx),
            "add-open-installed" => self.open_view(ctx, View::Installed),
            "add-open-website" => self.open_view(ctx, View::Website),
            "add-open-program" => self.open_view(ctx, View::Program),
            // Nothing found: the searched words become the new tile's name.
            "add-nothing-website" => {
                self.web_name = catalog::tidy_name(&self.query);
                self.open_view(ctx, View::Website);
            }
            "add-nothing-program" => {
                self.prog_name = catalog::tidy_name(&self.filter);
                self.open_view(ctx, View::Program);
            }
            "add-search" => Self::ask(ctx, "search", "Search Tenfoot’s app list", TextMode::Text, &self.query.clone()),
            "add-installed-filter" => Self::ask(ctx, "filter", "Search", TextMode::Text, &self.filter.clone()),
            "add-web-address" => {
                Self::ask(ctx, "web-address", "Website address", TextMode::Address, &self.web_address.clone())
            }
            "add-web-name" => Self::ask(ctx, "web-name", "Name on the tile", TextMode::Text, &self.web_name.clone()),
            "add-web-mode-full" | "add-web-mode-app" => {
                self.web_app = item.ends_with("app");
                self.show(ctx);
            }
            "add-web-add" => self.add_website(ctx),
            "add-prog-path" => Self::ask(
                ctx,
                "prog-path",
                if WEB { "App link" } else { "Program or shortcut file" },
                TextMode::Text,
                &self.prog_path.clone(),
            ),
            "add-prog-args" => Self::ask(ctx, "prog-args", "Options", TextMode::Text, &self.prog_args.clone()),
            "add-prog-name" => Self::ask(ctx, "prog-name", "Name on the tile", TextMode::Text, &self.prog_name.clone()),
            "add-prog-add" => self.add_program(ctx),
            _ => {
                if let Some(i) = index("add-entry-") {
                    self.add_entry(ctx, i);
                } else if let Some(i) = index("add-pkg-") {
                    self.install_package(ctx, i);
                } else if let Some(i) = index("add-installed-") {
                    self.add_installed(ctx, i);
                } else if let Some(cat) = item.strip_prefix("add-cat-") {
                    self.category = cat.parse().ok().filter(|i| *i < self.categories.len());
                    self.show(ctx);
                    self.search(ctx);
                } else if let Some(row) = item.strip_prefix("add-row-") {
                    self.row = Some(row.to_string());
                    self.show(ctx);
                }
            }
        }
    }

    fn back(&mut self, ctx: &mut Ctx, key: &str) {
        if key == SUB {
            self.back_to_library(ctx);
        }
    }

    fn picked(&mut self, ctx: &mut Ctx, key: &str, path: &str) {
        if key == PROGRAM_FILE {
            self.prog_path = path.to_owned();
            self.say(ctx, format!("{} is chosen. Press Add to the home screen.", folder_name(path)), false);
            ctx.focus_item("add-prog-add");
        }
    }

    fn text_entered(&mut self, ctx: &mut Ctx, key: &str, text: &str, done: bool) {
        match key {
            "search" => {
                self.query = text.to_string();
                self.search(ctx);
                // The Windows app store is slow: asked once the search is finished.
                if done {
                    self.find_packages(ctx);
                }
            }
            "filter" => self.filter = text.to_string(),
            "web-address" => self.web_address = text.to_string(),
            "web-name" => self.web_name = text.to_string(),
            "prog-path" => self.prog_path = text.to_string(),
            "prog-args" => self.prog_args = text.to_string(),
            "prog-name" => self.prog_name = text.to_string(),
            _ => return,
        }
        self.show(ctx);
    }

    fn message(&mut self, ctx: &mut Ctx, message: &DaemonMessage) {
        match message {
            DaemonMessage::Catalog { reply } => match reply {
                CatalogReply::Categories { categories } => {
                    self.categories = categories.clone();
                    if self.category.is_some_and(|i| i >= self.categories.len()) {
                        self.category = None;
                    }
                }
                CatalogReply::Results { entries, installed } => {
                    self.searching = false;
                    // A late answer to an older search is filtered again for the current one.
                    let got = Catalog { schema: catalog::CATALOG_SCHEMA, categories: vec![], entries: entries.clone() };
                    self.entries = got.search(&self.query, self.category_name()).into_iter().cloned().collect();
                    self.here = installed.iter().cloned().collect();
                    if std::mem::take(&mut self.focus_escape) && self.entries.is_empty() {
                        self.show(ctx);
                        ctx.focus_item("add-nothing-website");
                    }
                }
                CatalogReply::Done { .. } | CatalogReply::Failed { .. } | CatalogReply::Progress { .. } => {
                    self.package_reply(reply)
                }
                // A late answer to an older search is dropped.
                CatalogReply::Packages { query, .. } if *query != self.store_query => return,
                CatalogReply::Packages { packages, message, .. } => {
                    self.store_looking = false;
                    self.packages = packages.clone();
                    self.store_note = message.clone();
                    if std::mem::take(&mut self.focus_store) && !self.packages.is_empty() {
                        self.show(ctx);
                        ctx.focus_item("add-pkg-0");
                    }
                }
            },
            DaemonMessage::InstalledApps { apps, message } => {
                self.installed = Some(apps.clone());
                self.installed_note = message.clone();
            }
            DaemonMessage::AppAdded { ok, message, app_id } => {
                if let Some(target) = self.adding.take()
                    && *ok
                {
                    self.added.insert(target);
                }
                self.message = Some((message.clone(), !ok));
                self.message_in_store = false;
                let by_hand = matches!(self.view, View::Website | View::Program);
                self.picture_for = app_id.clone().filter(|_| *ok && by_hand);
                if self.picture_for.is_some() && ctx.is_shown() {
                    self.show(ctx);
                    ctx.focus_item("add-picture");
                    return;
                }
            }
            DaemonMessage::ConfigChanged { .. } => {}
            _ => return,
        }
        if ctx.is_shown() {
            self.show(ctx);
        }
    }

    fn data_changed(&mut self, ctx: &mut Ctx) {
        if ctx.is_shown() {
            self.show(ctx);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_are_described() {
        assert_eq!(file_kind(""), "");
        assert!(file_kind(r"C:\G\game.EXE").starts_with("A program"));
        assert!(file_kind(r#""C:\G\Game.lnk""#).starts_with("A shortcut"));
        assert!(file_kind("game").starts_with("Type"));
    }

    #[test]
    fn tags_say_remote_account_and_region() {
        let c = Catalog::builtin();
        let roku = c.find("roku-channel").expect("in the list");
        assert_eq!(tags(roku), "May need a mouse · Needs an account · Only in the US · Website");
        let steam = c.find("steam-big-picture").expect("in the list");
        let kind = if cfg!(windows) { "Windows app" } else { "Program" };
        assert_eq!(tags(steam), format!("Works with the remote · {kind}"));
    }
}
