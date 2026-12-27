//! Settings, Updates (ui/screens/settings/updates.slint): this Tenfoot's
//! version, looking for a new one, installing it, going back to the version
//! before, and the daily automatic check. Everything comes from the daemon's
//! `updateStatus` (kept by the Settings screen) and goes back as `update`
//! requests; the daemon checks, downloads and installs (rule 1).
//!
//! "What's new" (view "whats-new") shows the notes of the version on offer
//! (the signed manifest's, carried in `updateStatus.notes`) and of this one
//! (its section of CHANGELOG.md, built in). Only when asked: no pop-up.

use launcher_core::changelog;
use launcher_core::clock::{SystemTime, UNIX_EPOCH};
use launcher_core::protocol::{UiMessage, UpdateRequest, UpdateState, UpdateStatus};
use slint::{ComponentHandle, ModelRc, SharedString, VecModel};

use super::Ctx;
use crate::UpdatesState;

pub const VIEW: &str = "updates";
/// "What's new" (owner, 11 December 2026): opened from Updates, never by itself.
pub const NOTES_VIEW: &str = "whats-new";
/// The notes of every release, built in: this Tenfoot shows its own section.
const CHANGELOG: &str = include_str!("../../../../../CHANGELOG.md");

/// What "What's new" shows: the version on offer, then this one.
#[derive(Debug, PartialEq)]
struct WhatsNew {
    /// The row in Updates ("" when there is nothing to show).
    row: String,
    hint: String,
    offer_version: String,
    offer: Vec<String>,
    this_version: String,
    this: Vec<String>,
}

fn whats_new(status: Option<&UpdateStatus>, changelog: &str) -> WhatsNew {
    let this_version = status.map_or(env!("CARGO_PKG_VERSION"), |u| u.current.as_str()).to_string();
    let this = changelog::section(changelog, &this_version).map(changelog::plain_lines).unwrap_or_default();
    let offer_version = match status.map(|u| &u.state) {
        Some(
            UpdateState::Ready { version } | UpdateState::Waiting { version } | UpdateState::Installing { version },
        ) => version.clone(),
        _ => String::new(),
    };
    let offer: Vec<String> = match status.and_then(|u| u.notes.as_deref()) {
        Some(notes) if !offer_version.is_empty() => notes.lines().map(str::to_string).collect(),
        _ => Vec::new(),
    };
    let (row, hint) = match status.and_then(|u| u.updated_from.as_deref()) {
        Some(from) => {
            (format!("Updated to {this_version}: see what’s new"), format!("What changed since version {from}."))
        }
        None if !offer.is_empty() => {
            ("What’s new".to_string(), format!("What version {offer_version} brings, before you install it."))
        }
        None if !this.is_empty() => ("What’s new".to_string(), format!("What is in Tenfoot {this_version}.")),
        None => (String::new(), String::new()),
    };
    WhatsNew { row, hint, offer_version, offer, this_version, this }
}

fn lines_model(lines: Vec<String>) -> ModelRc<SharedString> {
    ModelRc::new(VecModel::from(lines.into_iter().map(SharedString::from).collect::<Vec<_>>()))
}

/// What the view shows, worked out from the daemon's status.
#[derive(Debug, PartialEq)]
struct Shown {
    line: String,
    waiting: bool,
    warning: bool,
    percent: i32,
    /// The version that can be installed ("" when none).
    ready: String,
    install_waiting: bool,
    can_check: bool,
    /// An install or a rollback is running: nothing else can start.
    busy: bool,
}

const WAITING_FOR_SERVICE: &str = "Waiting for Tenfoot’s helper…";

fn shown(status: Option<&UpdateStatus>) -> Shown {
    let mut s = Shown {
        line: String::new(),
        waiting: false,
        warning: false,
        percent: -1,
        ready: String::new(),
        install_waiting: false,
        can_check: false,
        busy: false,
    };
    let Some(u) = status else {
        s.line = WAITING_FOR_SERVICE.into();
        s.waiting = true;
        return s;
    };
    s.can_check = u.can_update;
    match &u.state {
        UpdateState::Idle => {
            s.line = if u.can_update {
                "Tenfoot has not looked for a new version since it started.".into()
            } else {
                String::new()
            };
        }
        UpdateState::Checking => {
            s.line = "Looking for a new version…".into();
            s.waiting = true;
            s.can_check = false;
        }
        UpdateState::UpToDate => s.line = "Tenfoot is up to date.".into(),
        UpdateState::Downloading { version, percent } => {
            s.line = format!("Downloading version {version}: {percent}%");
            s.waiting = true;
            s.percent = i32::from(*percent).min(100);
            s.can_check = false;
        }
        UpdateState::Ready { version } => {
            s.line = format!("Version {version} is ready to install.");
            s.ready = version.clone();
        }
        UpdateState::Waiting { version } => {
            s.line = format!("Version {version} installs when you are back on the home screen with no app open.");
            s.waiting = true;
            s.ready = version.clone();
            s.install_waiting = true;
        }
        UpdateState::Installing { version } => {
            s.line = if cfg!(target_os = "android") {
                format!("Installing version {version}. If Tenfoot does not come back by itself, open it again.")
            } else {
                format!("Installing version {version}. Tenfoot closes and starts again.")
            };
            s.waiting = true;
            s.busy = true;
            s.can_check = false;
        }
        UpdateState::RollingBack { version } => {
            s.line = format!("Going back to version {version}. Tenfoot closes and starts again.");
            s.waiting = true;
            s.busy = true;
            s.can_check = false;
        }
        UpdateState::Failed { message } => {
            s.line = message.clone();
            s.warning = true;
        }
    }
    s
}

/// "Last looked 3 hours ago." from the last check and now (Unix seconds).
fn last_check_words(last: Option<u64>, now: u64) -> String {
    let Some(last) = last else { return String::new() };
    let ago = now.saturating_sub(last);
    // One whole sentence per count, so each could be translated as it is.
    match ago {
        0..60 => "Last looked a moment ago.".into(),
        60..120 => "Last looked 1 minute ago.".into(),
        120..3_600 => format!("Last looked {} minutes ago.", ago / 60),
        3_600..7_200 => "Last looked 1 hour ago.".into(),
        7_200..86_400 => format!("Last looked {} hours ago.", ago / 3_600),
        86_400..172_800 => "Last looked 1 day ago.".into(),
        _ => format!("Last looked {} days ago.", ago / 86_400),
    }
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

pub fn show(ctx: &Ctx) {
    let status = ctx.shared.update.as_ref();
    let s = shown(status);
    let g = ctx.ui.global::<UpdatesState>();
    g.set_known(status.is_some());
    g.set_current(status.map(|u| u.current.as_str()).unwrap_or_default().into());
    g.set_previous(status.and_then(|u| u.previous.as_deref()).unwrap_or_default().into());
    g.set_automatic(status.is_some_and(|u| u.automatic));
    g.set_can_update(status.is_none_or(|u| u.can_update));
    g.set_last_check(last_check_words(status.and_then(|u| u.last_check), now()).into());
    g.set_line(s.line.into());
    g.set_waiting(s.waiting);
    g.set_warning(s.warning);
    g.set_percent(s.percent);
    g.set_ready(s.ready.into());
    g.set_install_waiting(s.install_waiting);
    g.set_can_check(s.can_check);
    g.set_busy(s.busy);
    let w = whats_new(status, CHANGELOG);
    g.set_whats_new(w.row.into());
    g.set_whats_new_hint(w.hint.into());
    g.set_offer_version(w.offer_version.into());
    g.set_offer_lines(lines_model(w.offer));
    g.set_this_version(w.this_version.into());
    g.set_this_lines(lines_model(w.this));
}

/// Opening the view asks for a fresh status.
pub fn open(ctx: &mut Ctx) {
    show(ctx);
    ctx.send(UiMessage::Update(UpdateRequest::Status));
}

/// What a press on one of the view's items asks the daemon; `None` when the
/// item is not the view's, `Some(None)` when it is but may not act now.
fn request(item: &str, status: Option<&UpdateStatus>) -> Option<Option<UpdateRequest>> {
    let s = shown(status);
    let request = match item {
        "updates-check" => s.can_check.then_some(UpdateRequest::Check),
        "updates-install" => (!s.ready.is_empty() && !s.install_waiting && !s.busy).then_some(UpdateRequest::Install),
        "updates-rollback" => {
            (status.is_some_and(|u| u.previous.is_some()) && !s.busy).then_some(UpdateRequest::Rollback)
        }
        "updates-auto" => status.map(|u| UpdateRequest::Settings { automatic: !u.automatic }),
        _ => return None,
    };
    Some(request)
}

/// A press on one of the view's items; false when the item is not the view's.
pub fn select(ctx: &mut Ctx, item: &str) -> bool {
    match request(item, ctx.shared.update.as_ref()) {
        None => false,
        Some(Some(r)) => {
            ctx.send(UiMessage::Update(r));
            true
        }
        Some(None) => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn status(state: UpdateState) -> UpdateStatus {
        UpdateStatus {
            current: "0.1.0".into(),
            previous: Some("0.0.9".into()),
            automatic: false,
            last_check: None,
            can_update: true,
            state,
            notes: None,
            updated_from: None,
        }
    }

    const LOG: &str = "## 0.2.0\n- Later.\n\n## 0.1.0\n- **First** release.\n- With voice.\n";

    #[test]
    fn whats_new_shows_this_version_and_the_one_on_offer() {
        let idle = status(UpdateState::Idle);
        let w = whats_new(Some(&idle), LOG);
        assert_eq!((w.row.as_str(), w.this_version.as_str()), ("What’s new", "0.1.0"));
        assert_eq!(w.this, vec!["First release.", "With voice."]);
        assert!(w.offer.is_empty(), "nothing on offer");

        let mut ready = status(UpdateState::Ready { version: "0.2.0".into() });
        ready.notes = Some("Rows your way.\nFaster start.".into());
        let w = whats_new(Some(&ready), LOG);
        assert_eq!(w.offer_version, "0.2.0");
        assert_eq!(w.offer, vec!["Rows your way.", "Faster start."]);
        assert!(w.hint.contains("0.2.0"), "{}", w.hint);

        // Notes go with a version on offer only.
        let mut checking = status(UpdateState::Checking);
        checking.notes = Some("Stale.".into());
        assert!(whats_new(Some(&checking), LOG).offer.is_empty());
    }

    #[test]
    fn after_an_update_the_row_says_so() {
        let mut s = status(UpdateState::Idle);
        s.updated_from = Some("0.0.9".into());
        let w = whats_new(Some(&s), LOG);
        assert_eq!(w.row, "Updated to 0.1.0: see what’s new");
        assert_eq!(w.hint, "What changed since version 0.0.9.");
    }

    #[test]
    fn no_notes_at_all_hides_the_row() {
        let mut s = status(UpdateState::Idle);
        s.current = "9.9.9".into();
        let w = whats_new(Some(&s), LOG);
        assert_eq!(w.row, "");
        assert!(w.this.is_empty());
        assert!(!whats_new(None, CHANGELOG).this_version.is_empty(), "before the daemon answers: this build");
    }

    #[test]
    fn waiting_for_the_daemon_says_so_and_offers_nothing() {
        let s = shown(None);
        assert_eq!(s.line, WAITING_FOR_SERVICE);
        assert!(s.waiting && !s.can_check);
        assert_eq!(request("updates-check", None), Some(None));
        assert_eq!(request("updates-auto", None), Some(None));
    }

    #[test]
    fn each_state_in_plain_words() {
        let cases = [
            (UpdateState::UpToDate, "Tenfoot is up to date."),
            (UpdateState::Checking, "Looking for a new version…"),
            (UpdateState::Ready { version: "0.2.0".into() }, "Version 0.2.0 is ready to install."),
            (
                UpdateState::Failed { message: "No internet connection. Tenfoot tries again later.".into() },
                "No internet connection. Tenfoot tries again later.",
            ),
        ];
        for (state, line) in cases {
            assert_eq!(shown(Some(&status(state))).line, line);
        }
        let d = shown(Some(&status(UpdateState::Downloading { version: "0.2.0".into(), percent: 40 })));
        assert_eq!((d.line.as_str(), d.percent, d.waiting), ("Downloading version 0.2.0: 40%", 40, true));
        assert!(shown(Some(&status(UpdateState::Failed { message: "x".into() }))).warning);
    }

    #[test]
    fn install_only_when_ready_and_not_waiting() {
        let ready = status(UpdateState::Ready { version: "0.2.0".into() });
        assert_eq!(request("updates-install", Some(&ready)), Some(Some(UpdateRequest::Install)));
        let waiting = status(UpdateState::Waiting { version: "0.2.0".into() });
        assert_eq!(request("updates-install", Some(&waiting)), Some(None));
        let idle = status(UpdateState::Idle);
        assert_eq!(request("updates-install", Some(&idle)), Some(None));
    }

    #[test]
    fn nothing_starts_while_installing_or_going_back() {
        for state in
            [UpdateState::Installing { version: "0.2.0".into() }, UpdateState::RollingBack { version: "0.0.9".into() }]
        {
            let s = status(state);
            assert_eq!(request("updates-check", Some(&s)), Some(None));
            assert_eq!(request("updates-rollback", Some(&s)), Some(None));
        }
        let idle = status(UpdateState::Idle);
        assert_eq!(request("updates-rollback", Some(&idle)), Some(Some(UpdateRequest::Rollback)));
        assert_eq!(request("updates-check", Some(&idle)), Some(Some(UpdateRequest::Check)));
    }

    #[test]
    fn a_build_without_the_key_never_checks() {
        let mut s = status(UpdateState::Idle);
        s.can_update = false;
        assert_eq!(request("updates-check", Some(&s)), Some(None));
        assert_eq!(shown(Some(&s)).line, "");
    }

    #[test]
    fn the_switch_flips_the_automatic_check() {
        let mut s = status(UpdateState::Idle);
        assert_eq!(request("updates-auto", Some(&s)), Some(Some(UpdateRequest::Settings { automatic: true })));
        s.automatic = true;
        assert_eq!(request("updates-auto", Some(&s)), Some(Some(UpdateRequest::Settings { automatic: false })));
        assert_eq!(request("settings-back", Some(&s)), None);
    }

    #[test]
    fn last_check_in_words() {
        assert_eq!(last_check_words(None, 100), "");
        assert_eq!(last_check_words(Some(100), 130), "Last looked a moment ago.");
        assert_eq!(last_check_words(Some(0), 60), "Last looked 1 minute ago.");
        assert_eq!(last_check_words(Some(0), 3 * 3_600 + 5), "Last looked 3 hours ago.");
        assert_eq!(last_check_words(Some(0), 2 * 86_400), "Last looked 2 days ago.");
        assert_eq!(last_check_words(Some(500), 100), "Last looked a moment ago.");
    }
}
