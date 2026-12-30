//! Worst-case data on every screen (docs/plan-amendments.md, "Testing
//! additions" 5): every view of every screen and every home shell with
//!
//! - every awkward name and row title at once (40-character names, an
//!   unbreakable word, Arabic right to left, Japanese, Chinese, Thai, Hindi
//!   and Vietnamese with combining marks, joined emoji; tests/random), no apps
//!   at all, and 200 apps in eight rows;
//! - a daemon that answers nothing it is asked (no Wi-Fi list, no app
//!   library, no setup progress: a slow network or a slow daemon), no network
//!   at all, and no daemon (the pipe down from the start);
//! - the daemon crashing while an app starts.
//!
//! The rules are the shell contract's (tests/common/checks.rs): exactly one
//! item focused with one ring and on screen, every item reachable with the
//! arrows, Home on home's first item, and no clipped text at 1x and 2x, full
//! and Lite. With the daemon gone the rules of the random tests apply
//! (tests/random: one focus, Home, nothing stuck on "Opening ...").
//!
//! A name that does not fit (an app's name, a row title) may end in an
//! ellipsis or break a word too long for any line only where the Label says
//! so (`full-text-elsewhere`) and a focusable item says the whole text
//! (ui/core/widgets.slint, tests/common/checks.rs).
//!
//! `awkward_names_fit` (about 40 s, in the normal run) is the clipped-text
//! check with every awkward name on every view. `worst_case` is ignored by
//! default (the focus walks and the 200 apps make it long); results go to a
//! file:
//!
//!   cargo test -p tenfoot-ui --test worst_case -- --ignored --nocapture
//!   TENFOOT_WORST_CASE_RESULTS=<file>   (default: tenfoot-worst-case.txt in the temp folder)

mod common;
mod random;

use std::io::Write;
use std::time::Instant;

use launcher_core::protocol::{ConnectionKind, DaemonMessage, NetworkStatus, SessionState, UiMessage};
use random::{MANY_APPS, NO_APPS, Op, Rig, WORST_NAMES};
use slint::ComponentHandle;
use tenfoot_ui::Nav;
use tenfoot_ui::app::Options;

use common::checks::{LOCK, check_view, lock_home, no_clipped_text, one_focus};

/// The text sizes the clipped-text check runs at here (the contract test
/// runs 0.75x, 1.5x and 2x on the sample data).
const CLIP_SCALES: [f64; 2] = [1.0, 2.0];

/// The data sets: (name, row set of tests/random).
const DATA: [(&str, usize); 3] = [("every awkward name", WORST_NAMES), ("no apps", NO_APPS), ("200 apps", MANY_APPS)];

/// The index of Return in `random::KEYS`.
const RETURN: usize = 4;

struct Report {
    file: std::fs::File,
    failures: Vec<String>,
}

impl Report {
    fn line(&mut self, text: &str) {
        println!("{text}");
        writeln!(self.file, "{text}").expect("the results file");
        self.file.flush().expect("the results file");
    }

    /// Adds the failures a section found, with a line about it.
    fn section(&mut self, name: &str, found: Vec<String>, started: Instant) {
        let secs = started.elapsed().as_secs_f64();
        if found.is_empty() {
            self.line(&format!("PASS  {name} ({secs:.0} s)"));
        } else {
            self.line(&format!("FAIL  {name}: {} problem(s) ({secs:.0} s)", found.len()));
            for f in &found {
                self.line(&format!("        {f}"));
            }
        }
        self.failures.extend(found);
    }
}

#[test]
#[ignore = "about half an hour in a debug build (200 apps: 23 min); cargo test -p tenfoot-ui --test worst_case -- --ignored --nocapture"]
fn worst_case() {
    common::init();
    let path = std::env::var_os("TENFOOT_WORST_CASE_RESULTS")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::env::temp_dir().join("tenfoot-worst-case.txt"));
    let mut report = Report { file: std::fs::File::create(&path).expect("the results file"), failures: Vec::new() };
    report.line(&format!("Tenfoot worst-case data, every screen ({} build)", build()));

    for (name, set) in DATA {
        let rig = Rig::new(set, Options::default());
        every_view(&rig, name, &mut report);
    }
    no_network(&mut report);
    no_daemon(&mut report);
    daemon_crashes_mid_launch(&mut report);

    report.line(&format!("RESULT: {} problem(s); results in {}", report.failures.len(), path.display()));
    assert!(
        report.failures.is_empty(),
        "{} worst-case failures:\n  {}",
        report.failures.len(),
        report.failures.join("\n  ")
    );
}

/// The fast part, in the normal test run: every awkward name and row title
/// at once on every view and home shell, and no clipped text at 1x and 2x
/// (full and Lite). The focus walks, the 200 apps and the daemon cases stay
/// in `worst_case`.
#[test]
fn awkward_names_fit() {
    common::init();
    let rig = Rig::new(WORST_NAMES, Options::default());
    let mut found = Vec::new();
    for (screen, view) in common::views() {
        for scale in CLIP_SCALES {
            no_clipped_text(&rig.app, screen, view, scale, &mut found);
        }
    }
    assert!(
        found.is_empty(),
        "{} clipped-text failures with every awkward name:\n  {}",
        found.len(),
        found.join("\n  ")
    );
}

fn build() -> &'static str {
    if cfg!(debug_assertions) { "debug" } else { "release" }
}

/// Every view and home shell: the contract's focus, reach and Home rules at
/// 1x (full) and 2x (Lite), and no clipped text at 1x and 2x.
fn every_view(rig: &Rig, data: &str, report: &mut Report) {
    let started = Instant::now();
    let mut found = Vec::new();
    for (screen, view) in common::views() {
        for (mode, lite, scale) in [("full, 1x", false, 1.0), ("Lite, 2x", true, 2.0)] {
            let name = format!("{} ({data}, {mode})", common::label(screen, view));
            common::show(&rig.app, screen, view, common::display(lite, scale));
            check_view(&rig.app, &name, screen, view, lite, &mut found);
        }
        for scale in CLIP_SCALES {
            let mut clipped = Vec::new();
            no_clipped_text(&rig.app, screen, view, scale, &mut clipped);
            found.extend(clipped.into_iter().map(|c| format!("{c} ({data})")));
        }
    }
    report.section(&format!("every view with {data}"), found, started);
}

/// No network at all: the home shells' network chip and the network screen.
fn no_network(report: &mut Report) {
    let started = Instant::now();
    let rig = Rig::new(WORST_NAMES, Options::default());
    let status =
        NetworkStatus { kind: ConnectionKind::None, internet: false, ssid: None, signal: None, wifi_adapter: true };
    rig.model.borrow().say(DaemonMessage::Network { status });
    rig.settled();
    let mut found = Vec::new();
    for (screen, view) in common::views()
        .into_iter()
        .filter(|(s, _)| *s == "network" || tenfoot_ui::screens::find(s).is_some_and(|d| d.home))
    {
        let name = format!("{} (no network)", common::label(screen, view));
        common::show(&rig.app, screen, view, common::display(false, 1.0));
        check_view(&rig.app, &name, screen, view, false, &mut found);
        no_clipped_text(&rig.app, screen, view, 2.0, &mut found);
    }
    report.section("no network", found, started);
}

/// The daemon is not there (the pipe down from the start): every view keeps
/// one focus and Home works; OK on an app tile is not left on "Opening ...".
fn no_daemon(report: &mut Report) {
    let started = Instant::now();
    let rig = Rig::new(WORST_NAMES, Options::default());
    random::run(&rig, &Op::PipeDown);
    let mut found = Vec::new();
    for (screen, view) in common::views() {
        let name = format!("{} (no daemon)", common::label(screen, view));
        common::show(&rig.app, screen, view, common::display(false, 1.0));
        // The contract's rule, with no exception for a wizard still waiting
        // for its answers (its loading view offers "Leave setup for now").
        one_focus(&rig.app, &name, "with no daemon", &mut found);
        if let Err(e) = random::check(&rig, &random::Did::default()) {
            found.push(format!("{name}: {e} {}", random::context(&rig)));
        }
        // Home on the startup code screen stays there (the contract's rule).
        let homes = rig.app.borrow().sent().iter().filter(|m| matches!(m, UiMessage::Home)).count();
        let did = random::run(&rig, &Op::Key(home_key()));
        rig.settled();
        if screen == LOCK {
            lock_home(&rig.app, &name, homes, &mut found);
        } else if let Err(e) = random::check(&rig, &did) {
            found.push(format!("{name}, after Home: {e} {}", random::context(&rig)));
        }
    }
    // OK on the first app tile with nobody to start it.
    common::show(&rig.app, "one-row", "", common::display(false, 1.0));
    if common::focus(&rig.app, "tile-0-0") {
        random::run(&rig, &Op::Key(RETURN));
        rig.settled();
        let opening = rig.app.borrow().ui().global::<Nav>().get_opening().to_string();
        if !opening.is_empty() {
            found.push(format!("OK on an app tile with no daemon: \"Opening {opening}\" stays up"));
        }
        let notice = rig.app.borrow().ui().global::<Nav>().get_notice().to_string();
        if notice != tenfoot_ui::app::NO_DAEMON_NOTICE {
            found.push(format!("OK on an app tile with no daemon: the notice is {notice:?}"));
        }
        if let Err(e) = random::check(&rig, &random::Did::default()) {
            found.push(format!("OK on an app tile with no daemon: {e}"));
        }
    } else {
        found.push("no daemon: tile-0-0 could not take the focus".into());
    }
    random::run(&rig, &Op::PipeUp);
    rig.settled();
    if let Err(e) = random::check(&rig, &random::Did::default()) {
        found.push(format!("no daemon, then the daemon came: {e} {}", random::context(&rig)));
    }
    report.section("no daemon", found, started);
}

/// The daemon crashes (restarts) or the pipe drops while an app starts, on
/// each data set with apps.
fn daemon_crashes_mid_launch(report: &mut Report) {
    let started = Instant::now();
    let mut found = Vec::new();
    for (data, set) in DATA.into_iter().filter(|(_, set)| *set != NO_APPS) {
        for crash in [Op::DaemonRestarts, Op::PipeDrops { app_ended: true }, Op::PipeDrops { app_ended: false }] {
            let rig = Rig::new(set, Options::default());
            let name = format!("{data}, {crash:?} mid-launch");
            if !common::focus(&rig.app, "tile-0-0") {
                found.push(format!("{name}: tile-0-0 could not take the focus"));
                continue;
            }
            random::run(&rig, &Op::Key(RETURN));
            rig.settled();
            if !matches!(rig.model.borrow().state, SessionState::Launching { .. }) {
                found.push(format!("{name}: OK did not start the app ({:?})", rig.model.borrow().state));
            }
            let did = random::run(&rig, &crash);
            rig.settled();
            if let Err(e) = random::check(&rig, &did) {
                found.push(format!("{name}: {e} {}", random::context(&rig)));
            }
            // And the window still works: Home, then a move.
            let did = random::run(&rig, &Op::Key(home_key()));
            rig.settled();
            if let Err(e) = random::check(&rig, &did) {
                found.push(format!("{name}, then Home: {e} {}", random::context(&rig)));
            }
        }
    }
    report.section("the daemon crashes mid-launch", found, started);
}

/// The index of Home in `random::KEYS`.
fn home_key() -> usize {
    random::KEYS.iter().position(|k| *k == slint::platform::Key::Home).expect("Home in KEYS")
}
