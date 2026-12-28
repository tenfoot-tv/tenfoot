//! The apps on the phone page (0.3.0): open one, put them in order, hide or
//! show one, add a website. The page sees names and pictures, never a path or
//! a command, and changes nothing the TV would ask the settings code for.
use super::phone::{AppChange, PhoneApp, PhoneRow, Shelf};
use super::*;
use launcher_core::admin::{Gate, Guarded};
use launcher_core::icons::bundled::BundledSet;
use launcher_core::icons::requests::IconsRequest;
use launcher_core::icons::resolve::icon_file;
use launcher_core::icons::store::IconStore;

/// How long an app chosen on the phone waits for the one in front to close.
const OPEN_LIMIT: Millis = 15_000;

impl<D: Desktop> Daemon<D> {
    /// The person's rows as home shows them, then the apps in no row.
    pub fn phone_shelf(&self) -> Shelf {
        let paths = &self.opts.paths;
        let apps: Vec<AppEntry> = self.apps.values().cloned().collect();
        let rows = paths.load_rows(&apps).map(|r| r.rows).unwrap_or_default();
        let counts = paths.load_launches().unwrap_or_default();
        let (store, bundled) = (IconStore::new(paths), BundledSet::locate());
        let app = |a: &AppEntry| PhoneApp {
            id: a.id.clone(),
            name: a.name.clone(),
            icon: icon_file(a, &store, bundled.as_ref()),
        };
        let in_a_row = |id: &str| rows.iter().any(|r| r.apps.iter().any(|a| a == id));
        let hidden = apps.iter().filter(|a| !in_a_row(&a.id)).map(app).collect();
        let shown = rows.iter().map(|r| PhoneRow {
            title: r.title.clone(),
            most_used: r.order == launcher_core::apps::RowOrder::MostUsed,
            apps: r.ordered_apps(&counts).iter().filter_map(|id| self.apps.get(id)).map(app).collect(),
        });
        Shelf { rows: shown.filter(|r| !r.apps.is_empty()).collect(), hidden, locked: self.phone_locked() }
    }

    /// Changing apps asks for the settings code, which is typed on the TV only.
    /// The startup code was answered before the phone remote could be turned on.
    fn phone_locked(&self) -> bool {
        let code_set = self.config.admin_code_hash.is_some();
        Gate { code_set, asks: self.config.code_asks, startup_unlocked: true, visit_ok: false }
            .needs_code(Guarded::AddingApps)
    }

    pub(super) fn show_phone_apps(&self) {
        if let Some(phone) = &self.phone {
            phone.show_apps(self.phone_shelf());
        }
    }

    /// What is in front of Tenfoot, for the page's keyboard.
    pub(super) fn show_phone_front(&self) {
        let Some(phone) = &self.phone else { return };
        phone.show_front(match self.session.state() {
            State::App { apps } => apps.last().map(|id| self.app(id).map_or_else(|| id.clone(), |a| a.name.clone())),
            _ => self.aside().then(|| "the desktop".into()),
        });
    }

    /// Opens, moves, hides, shows or adds an app; the answer is a sentence for the page.
    pub fn phone_apps(&mut self, change: AppChange, now: Millis) -> String {
        if let AppChange::Open(id) = change {
            return self.phone_open(id, now);
        }
        if self.phone_locked() {
            return "This needs the settings code. Do it on the TV.".into();
        }
        let named = |d: &Self, id: &str| d.app(id).map_or_else(|| id.to_string(), |a| a.name.clone());
        let (id, done) = match &change {
            AppChange::Open(id) => (id, ""),
            AppChange::Earlier(id) | AppChange::Later(id) => (id, "moved"),
            AppChange::Hide(id) => (id, "hidden"),
            AppChange::Show(id) => (id, "is back on the home screen"),
            AppChange::Site { url, name } => return self.phone_site(url, name),
        };
        let name = named(self, id);
        if self.app(id).is_none() {
            return format!("There is no app called {name}.");
        }
        let saved = edit_rows_shown(&self.opts.paths, |rows, shown| match &change {
            AppChange::Earlier(id) => rows.step_app(id, -1, shown),
            AppChange::Later(id) => rows.step_app(id, 1, shown),
            AppChange::Hide(id) => rows.hide_app(id),
            _ => {
                crate::registry::place_in_row(rows, id, None);
                Ok(())
            }
        });
        match saved {
            Ok(()) => {
                self.config_changed(ConfigFile::Rows);
                format!("{name} {done}.")
            }
            Err(e) => format!("{name} was not changed: {e}."),
        }
    }

    fn phone_site(&mut self, typed: &str, name: &str) -> String {
        let Some(url) = launcher_core::catalog::normalise_url(typed) else {
            return "That is not a website address. Try one like example.com.".into();
        };
        let name = match launcher_core::catalog::tidy_name(name) {
            blank if blank.is_empty() => launcher_core::catalog::name_from_url(&url),
            name => name,
        };
        let app = launcher_core::catalog::website_app(&name, &url, launcher_core::apps::WindowMode::Fullscreen);
        match crate::library::add_app(&self.opts.paths, &app, None).0 {
            DaemonMessage::AppAdded { ok: true, app_id, message } => {
                self.config_changed(ConfigFile::Apps);
                // The site's own picture, as when it is added on the TV.
                self.icons(IconsRequest::Refresh { app_id });
                message
            }
            DaemonMessage::AppAdded { message, .. } => message,
            _ => String::new(),
        }
    }

    /// The TV screen opens the tile, as OK on it would: some tiles are
    /// Tenfoot's own screens. An app in front goes the way Home sends it first.
    fn phone_open(&mut self, id: String, now: Millis) -> String {
        let Some(app) = self.app(&id) else { return format!("There is no app called {id}.") };
        let name = app.name.clone();
        if matches!(self.session.state(), State::App { apps } if apps.last() == Some(&id)) && !self.aside() {
            return format!("{name} is open already.");
        }
        if self.aside() {
            self.come_back(now);
        }
        if *self.session.state() != State::Home {
            self.home_pressed(now);
        }
        self.phone_next = Some((id, now + OPEN_LIMIT));
        self.phone_open_next(now);
        format!("Opening {name}.")
    }

    /// Opens the app chosen on the phone once Tenfoot is in front.
    pub(super) fn phone_open_next(&mut self, now: Millis) {
        let Some((id, until)) = self.phone_next.take() else { return };
        if *self.session.state() == State::Home {
            self.send(DaemonMessage::PhoneOpen { app_id: id });
        } else if now < until {
            self.phone_next = Some((id, until));
        }
    }
}
