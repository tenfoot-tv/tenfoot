//! What this computer has (Setup's System step and Settings, This computer):
//! the daemon's `systemCheck` list, adding what is missing one thing at a
//! time (`install`, signature checked), its progress, and help for the
//! graphics driver, which only gets instructions. Both screens draw the same
//! rows; only Setup can skip an item (a Setup idea, kept in its progress).

use std::collections::{HashMap, VecDeque};

use launcher_core::protocol::{
    ComponentId, ComponentStatus, InstallChoice, InstallResult, InstallStage, SetupEvent, SetupRequest,
};

use super::wiz::{model, name_of};
use crate::{SetupAct, SetupLine, SetupRowData};

pub const NORMAL: i32 = 0;
pub const WARNING: i32 = 2;

pub fn about(id: ComponentId) -> (&'static str, &'static str) {
    match id {
        ComponentId::Webview2 => ("WebView2", "Not used by Tenfoot."),
        ComponentId::Browser => {
            ("A web browser", "Opens YouTube, The Roku Channel and other sites. Edge, Brave or Chrome.")
        }
        ComponentId::StremioService => ("Stremio Service", "Lets the Stremio app play films. Only needed for Stremio."),
        ComponentId::Mpv => ("mpv player", "Plays films and music from a USB stick."),
        ComponentId::VacuumTube => {
            ("VacuumTube", "YouTube made for the remote, without ads. Only needed for YouTube for TV.")
        }
        ComponentId::BackWhenTv => ("BackWhenTV", "Free classic TV channels. Only needed for the BackWhenTV app."),
        ComponentId::GraphicsDriver => ("Graphics driver", "Makes video smooth. Without it, films may stutter."),
    }
}

fn installer_name(i: InstallChoice) -> &'static str {
    match i {
        InstallChoice::Webview2 => "WebView2",
        InstallChoice::Helium => "Helium",
        InstallChoice::Brave => "Brave",
        InstallChoice::Chrome => "Chrome",
        InstallChoice::StremioService => "Stremio Service",
        InstallChoice::Mpv => "mpv",
        InstallChoice::VacuumTube => "VacuumTube",
        InstallChoice::BackWhenTv => "BackWhenTV",
    }
}

fn stage_text(s: InstallStage) -> &'static str {
    match s {
        InstallStage::Downloading => "Downloading…",
        InstallStage::Checking => "Checking it is genuine…",
        InstallStage::Installing => "Installing…",
        InstallStage::Done => "Installed.",
        InstallStage::Failed => "Could not install.",
    }
}

/// How to get a missing graphics driver, naming this PC's own graphics
/// adapter when the system check read it (never a particular test machine's).
pub fn driver_help(adapter: Option<&str>) -> String {
    let adapter = adapter.map(str::trim).filter(|a| !a.is_empty());
    let what = adapter.map_or_else(|| "your graphics".to_string(), |a| format!("the {a}"));
    format!(
        "Tenfoot cannot add this driver by itself. On a computer with a keyboard, open Windows Update, choose \
         Optional updates and install the display driver it offers. If none is offered, get the driver for {what} \
         from the website of the computer's or the graphics card's maker."
    )
}

fn line(text: impl Into<String>, tone: i32) -> SetupLine {
    SetupLine { text: text.into().into(), tone }
}

fn act(id: impl Into<String>, text: impl Into<String>) -> SetupAct {
    SetupAct { id: id.into().into(), text: text.into().into(), ..SetupAct::default() }
}

/// The list and the installs. Each method that needs the daemon returns the
/// request to send; the screen sends it (Setup through its wizard, Settings
/// through `Ctx::setup`) and hands the answer back.
#[derive(Default)]
pub struct Components {
    items: Option<Vec<ComponentStatus>>,
    error: Option<String>,
    busy: Option<(InstallChoice, InstallStage)>,
    installing: Option<ComponentId>,
    failures: HashMap<String, String>,
    driver_help: bool,
    /// "Add everything that is missing": the rest, one after another.
    queue: VecDeque<(ComponentId, InstallChoice)>,
    /// An install no longer waited for (its answer timed out) reported it
    /// is still running: its progress keeps the screen busy until it ends.
    followed: bool,
}

impl Components {
    pub fn items(&self) -> Option<&[ComponentStatus]> {
        self.items.as_deref()
    }

    pub fn busy(&self) -> bool {
        self.busy.is_some()
    }

    /// Asks again what this computer has.
    pub fn check(&mut self) -> SetupRequest {
        self.error = None;
        SetupRequest::SystemCheck
    }

    /// Missing items that can be added, except those `skipped`.
    pub fn missing(&self, skipped: impl Fn(&str) -> bool) -> Vec<&ComponentStatus> {
        self.items
            .iter()
            .flatten()
            .filter(|c| !c.present && !c.installers.is_empty() && !skipped(&name_of(&c.id)))
            .collect()
    }

    fn install(&mut self, id: ComponentId, installer: InstallChoice) -> Option<SetupRequest> {
        if self.busy.is_some() {
            return None;
        }
        self.busy = Some((installer, InstallStage::Downloading));
        self.installing = Some(id);
        Some(SetupRequest::Install { installer })
    }

    /// The rest of "add everything" is not started (an install was given up
    /// on and may still be running).
    pub fn stop_queue(&mut self) {
        self.queue.clear();
    }

    /// The next of "add everything", if any.
    pub fn install_next(&mut self) -> Option<SetupRequest> {
        let (id, installer) = self.queue.pop_front()?;
        self.install(id, installer)
    }

    /// Adds every missing item (`skipped` ones aside), one after another.
    pub fn install_all(&mut self, skipped: impl Fn(&str) -> bool) -> Option<SetupRequest> {
        if self.busy.is_some() {
            return None;
        }
        self.queue = self.missing(skipped).iter().map(|c| (c.id, c.installers[0])).collect();
        self.install_next()
    }

    /// OK on one of the rows' buttons: `install-<installer>` or
    /// `driver-help`. `None` when it is not one of them or nothing is sent.
    pub fn select(&mut self, item: &str) -> Option<SetupRequest> {
        if item == "driver-help" {
            self.driver_help = true;
            return Some(SetupRequest::OpenDriverHelp);
        }
        let name = item.strip_prefix("install-")?;
        let (id, installer) = self
            .items
            .iter()
            .flatten()
            .find_map(|c| c.installers.iter().find(|i| name_of(*i) == name).map(|i| (c.id, *i)))?;
        self.install(id, installer)
    }

    /// The answer to `systemCheck`. True the first time a list arrives.
    pub fn checked(&mut self, list: Result<Vec<ComponentStatus>, String>, failed: &str) -> bool {
        match list {
            Ok(mut list) => {
                // Tenfoot's screen is drawn without WebView2 (only the old
                // web build used it), so it is never shown or offered.
                list.retain(|c| c.id != ComponentId::Webview2);
                let first = self.items.is_none();
                self.items = Some(list);
                first
            }
            Err(_) => {
                self.error = Some(failed.into());
                false
            }
        }
    }

    /// The answer to `install`: which item, and whether it was added. The
    /// screen then checks again and starts the next of "add everything".
    pub fn installed(&mut self, result: Result<InstallResult, String>) -> Option<(ComponentId, bool)> {
        let id = self.installing.take()?;
        let ok = match result {
            Ok(r) if r.ok => {
                self.failures.remove(&name_of(&id));
                true
            }
            Ok(r) => {
                self.failures.insert(name_of(&id), r.message);
                false
            }
            Err(message) => {
                self.failures.insert(name_of(&id), message);
                false
            }
        };
        self.busy = None;
        self.followed = false;
        Some((id, ok))
    }

    /// An install's progress. An install given up on (its answer timed out)
    /// that reports it is still running is followed again: the screen is busy
    /// until it ends. True when such a followed install has ended (the screen
    /// then checks this computer again).
    pub fn event(&mut self, event: &SetupEvent) -> bool {
        let SetupEvent::InstallProgress { installer, stage, .. } = event else { return false };
        let running = !matches!(stage, InstallStage::Done | InstallStage::Failed);
        if self.busy.is_none() && running {
            let owner = self.items.iter().flatten().find(|c| c.installers.contains(installer)).map(|c| c.id);
            if let Some(id) = owner {
                self.installing = Some(id);
                self.followed = true;
                self.busy = Some((*installer, *stage));
            }
            return false;
        }
        if self.busy.is_none() {
            return false;
        }
        if self.followed && !running {
            self.followed = false;
            self.busy = None;
            if let Some(id) = self.installing.take()
                && *stage == InstallStage::Done
            {
                self.failures.remove(&name_of(&id));
            }
            return true;
        }
        self.busy = Some((*installer, *stage));
        false
    }

    /// The lines over the rows: checking, a failed check, an install's progress.
    pub fn lines(&self) -> Vec<SetupLine> {
        let mut lines = Vec::new();
        if self.items.is_none() && self.error.is_none() {
            lines.push(line("Checking this PC…", NORMAL));
        }
        if let Some(e) = &self.error {
            lines.push(line(e.clone(), WARNING));
        }
        if let Some((installer, stage)) = self.busy {
            lines.push(line(format!("{}: {}", installer_name(installer), stage_text(stage)), NORMAL));
        }
        lines
    }

    pub fn failed(&self) -> bool {
        self.error.is_some()
    }

    /// One row per item. `skipped` says whether Setup's progress skipped it;
    /// `can_skip` adds the Skip button (Setup only).
    pub fn rows(&self, skipped: impl Fn(&str) -> bool, can_skip: bool) -> Vec<SetupRowData> {
        self.items
            .iter()
            .flatten()
            .map(|c| {
                let (name, what) = about(c.id);
                let key = name_of(&c.id);
                let is_skipped = skipped(&key);
                let failure = self.failures.get(&key);
                let state = if c.present {
                    match &c.detail {
                        Some(d) => format!("Ready ({d})"),
                        None => "Ready".into(),
                    }
                } else if is_skipped {
                    "Skipped. You can add it later in Settings.".into()
                } else if let Some(f) = failure {
                    format!("Could not add it: {f}")
                } else {
                    match (c.download_mb, &c.detail) {
                        // Linux: nothing Tenfoot can add, but how to.
                        (None, Some(how)) if c.installers.is_empty() && c.id != ComponentId::GraphicsDriver => {
                            format!("Missing. {how}")
                        }
                        (Some(mb), _) => format!("Missing. Download: about {mb} MB"),
                        (None, _) => "Missing".into(),
                    }
                };
                let mut actions = Vec::new();
                // A browser is there but not the one website tiles prefer
                // (Helium, then Brave): offered, never pushed.
                if c.present
                    && c.id == ComponentId::Browser
                    && self.busy.is_none()
                    && let Some(&i) = c.installers.first()
                {
                    let name = installer_name(i);
                    let text = match failure {
                        Some(_) => format!("Try {name} again"),
                        None => format!("Add {name} (blocks ads, recommended)"),
                    };
                    actions.push(act(format!("install-{}", name_of(&i)), text));
                }
                if !c.present && !is_skipped && self.busy.is_none() {
                    for i in &c.installers {
                        let text = if failure.is_some() {
                            format!("Try {} again", installer_name(*i))
                        } else {
                            format!("Add {}", installer_name(*i))
                        };
                        actions.push(act(format!("install-{}", name_of(i)), text));
                    }
                    if c.id == ComponentId::GraphicsDriver {
                        actions.push(act("driver-help", "Show me how"));
                    }
                    if can_skip {
                        actions.push(act(format!("skip-{key}"), "Skip"));
                    }
                }
                let mut r = SetupRowData { name: name.into(), ..SetupRowData::default() };
                r.about = what.into();
                r.state = state.into();
                r.warn = !c.present;
                if c.id == ComponentId::GraphicsDriver && self.driver_help && !c.present {
                    r.help = driver_help(c.detail.as_deref()).into();
                }
                r.actions = model(actions);
                r
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use slint::Model;

    use super::*;

    /// Tenfoot is for any PC: the help names this PC's adapter, or none.
    #[test]
    fn the_driver_help_names_this_pcs_graphics_or_none() {
        let named = driver_help(Some("Intel UHD Graphics 620"));
        assert!(named.contains("the driver for the Intel UHD Graphics 620 from"), "{named}");
        for nothing in [None, Some("  ")] {
            let plain = driver_help(nothing);
            assert!(plain.contains("the driver for your graphics from"), "{plain}");
        }
        assert!(!driver_help(None).contains("AMD"), "no particular maker");
    }

    fn status(id: ComponentId, present: bool, installers: Vec<InstallChoice>) -> ComponentStatus {
        ComponentStatus { id, present, detail: None, path: None, download_mb: None, installers }
    }

    /// One install at a time; its answer frees the next of "add everything",
    /// and a failure is told on the row with "Try … again".
    #[test]
    fn installs_one_at_a_time_and_say_a_failure() {
        let mut c = Components::default();
        let list = vec![
            status(ComponentId::Mpv, false, vec![InstallChoice::Mpv]),
            status(ComponentId::VacuumTube, false, vec![InstallChoice::VacuumTube]),
        ];
        assert!(c.checked(Ok(list), "failed"));
        assert_eq!(c.install_all(|_| false), Some(SetupRequest::Install { installer: InstallChoice::Mpv }));
        assert_eq!(c.select("install-vacuumTube"), None, "busy: nothing else starts");
        let failed = InstallResult { ok: false, message: "no network".into() };
        assert_eq!(c.installed(Ok(failed)), Some((ComponentId::Mpv, false)));
        assert_eq!(c.install_next(), Some(SetupRequest::Install { installer: InstallChoice::VacuumTube }));
        assert!(c.rows(|_| false, false)[0].state.contains("no network"));
        let texts: Vec<String> =
            c.rows(|_| false, false).iter().flat_map(|r| r.actions.iter().map(|a| a.text.to_string())).collect();
        assert!(texts.is_empty(), "no buttons while an install runs: {texts:?}");
    }

    /// Tenfoot's screen is drawn without WebView2, so a missing WebView2 is
    /// neither shown nor added (a Tiny10 PC need not install it).
    /// An install given up on that reports it is still running is followed
    /// again, and its end is said once (review of 12 December, fixes #5).
    #[test]
    fn a_given_up_install_is_followed_again() {
        let mut c = Components::default();
        c.checked(Ok(vec![status(ComponentId::Mpv, false, vec![InstallChoice::Mpv])]), "");
        assert!(c.select("install-mpv").is_some());
        c.installed(Err("Tenfoot’s helper did not answer.".into()));
        assert!(!c.busy());
        let progress =
            |stage| SetupEvent::InstallProgress { installer: InstallChoice::Mpv, stage, message: String::new() };
        assert!(!c.event(&progress(InstallStage::Installing)));
        assert!(c.busy(), "still running: busy again");
        assert_eq!(c.select("install-mpv"), None, "not started twice");
        assert!(c.event(&progress(InstallStage::Done)), "its end is said");
        assert!(!c.busy());
        assert!(!c.event(&progress(InstallStage::Done)), "once");
    }

    #[test]
    fn webview2_is_never_shown_or_added() {
        let mut c = Components::default();
        let list = vec![
            status(ComponentId::Webview2, false, vec![InstallChoice::Webview2]),
            status(ComponentId::Mpv, false, vec![InstallChoice::Mpv]),
        ];
        c.checked(Ok(list), "failed");
        let rows = c.rows(|_| false, true);
        assert_eq!(rows.len(), 1, "only mpv is listed");
        assert_ne!(rows[0].name.as_str(), "WebView2");
        assert_eq!(c.install_all(|_| false), Some(SetupRequest::Install { installer: InstallChoice::Mpv }));
        assert!(c.queue.is_empty(), "WebView2 is not queued");
    }

    /// Settings has no Skip; Setup does.
    #[test]
    fn only_setup_can_skip() {
        let mut c = Components::default();
        c.checked(Ok(vec![status(ComponentId::Mpv, false, vec![InstallChoice::Mpv])]), "failed");
        let ids = |skip| c.rows(|_| false, skip)[0].actions.iter().map(|a| a.id.to_string()).collect::<Vec<_>>();
        assert_eq!(ids(false), ["install-mpv"]);
        assert_eq!(ids(true), ["install-mpv", "skip-mpv"]);
    }
}
