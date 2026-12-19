//! A daemon error is not an empty answer (code-quality review #5, 12 December
//! 2026): when the daemon cannot list the remotes, check this PC or search
//! for Jellyfin, the screen shows its reason instead of "nothing found". The
//! fake daemon here leaves setup requests unanswered; the test answers them
//! with a failure.
//!
//!   cargo test -p tenfoot-ui --test daemon_errors

mod common;
mod random;

use std::ops::ControlFlow;

use i_slint_core::accessibility::AccessibleStringProperty;
use i_slint_core::item_tree::ItemRc;
use i_slint_core::window::WindowInner;
use launcher_core::protocol::{Action, DaemonMessage, SetupRequest, UiMessage};
use random::Rig;
use slint::ComponentHandle;
use tenfoot_ui::ButtonsState;
use tenfoot_ui::app::Options;

#[test]
fn daemon_errors() {
    common::init();
    buttons_say_why_no_device_is_listed();
    setup_input_says_why();
    setup_apps_says_why();
    setup_jellyfin_says_why();
    setup_weather_offers_try_again();
    setup_never_saves_over_progress_it_did_not_get();
    setup_loading_never_holds_the_screen();
    settings_says_when_the_helper_is_silent();
}

/// A rig whose daemon never answers setup requests by itself.
fn rig() -> Rig {
    let r = Rig::new(1, Options::default());
    r.model.borrow_mut().slow_setup = true;
    r
}

fn show(r: &Rig, screen: &str, view: &str) {
    r.app.borrow_mut().show_view(screen, view);
    r.settled();
}

/// The newest request of this kind, by its ID.
fn request_id(r: &Rig, matches: impl Fn(&SetupRequest) -> bool) -> u64 {
    let sent = r.model.borrow().sent.clone();
    sent.iter()
        .rev()
        .find_map(|m| match m {
            UiMessage::Setup { id, request } if matches(request) => Some(*id),
            _ => None,
        })
        .expect("the request was sent")
}

fn fail(r: &Rig, id: u64, why: &str) {
    r.model.borrow().say(DaemonMessage::setup_failed(id, why));
    r.app.borrow_mut().pump();
    r.settled();
}

/// Some text on screen contains `text` (read from Slint's item tree).
fn shows(r: &Rig, text: &str) -> bool {
    let a = r.app.borrow();
    let root = ItemRc::new_root(WindowInner::from_pub(a.ui().window()).component());
    root.visit_descendants(|item| {
        let label = item.accessible_string_property(AccessibleStringProperty::Label).unwrap_or_default();
        if label.contains(text) { ControlFlow::Break(()) } else { ControlFlow::Continue(()) }
    })
    .is_some()
}

fn buttons_say_why_no_device_is_listed() {
    let r = rig();
    show(&r, "buttons", "");
    let id = request_id(&r, |q| matches!(q, SetupRequest::InputDevices));
    fail(&r, id, "the input helper did not start.");
    let a = r.app.borrow();
    let s = a.ui().global::<ButtonsState>();
    assert_eq!(
        s.get_message().as_str(),
        "The remotes and controllers could not be listed. Unplug the receiver, plug it back in, then open Buttons again.",
        "what to do; the raw reason goes to the log, not the screen"
    );
    assert!(s.get_message_warning(), "shown as a problem");
}

fn sent_count(r: &Rig, matches: impl Fn(&SetupRequest) -> bool) -> usize {
    let sent = r.model.borrow().sent.clone();
    sent.iter().filter(|m| matches!(m, UiMessage::Setup { request, .. } if matches(request))).count()
}

fn saves(r: &Rig) -> usize {
    sent_count(r, |q| matches!(q, SetupRequest::SaveProgress { .. }))
}

fn loads(r: &Rig) -> usize {
    sent_count(r, |q| matches!(q, SetupRequest::LoadProgress))
}

/// The saved answers that did not arrive (no daemon, or it did not answer in
/// time) are not "could not be read": nothing is saved over them, setup
/// says it is waiting and asks again; the answers that come are used
/// (review of 12 December, #4).
fn setup_never_saves_over_progress_it_did_not_get() {
    let r = rig();
    show(&r, "setup", "");
    assert_eq!(loads(&r), 1);
    let saves_before = saves(&r);
    // 30 seconds without an answer.
    i_slint_backend_testing::mock_elapsed_time(std::time::Duration::from_secs(31));
    r.settled();
    r.settled();
    assert_eq!(saves(&r), saves_before, "nothing is saved over the real progress");
    assert!(!shows(&r, "could not be read"), "not called unreadable");
    assert!(shows(&r, "not answering"), "says it is waiting");
    assert_eq!(loads(&r), 2, "and asks again");

    // The link drops and comes back: asked again, still nothing saved.
    r.app.borrow_mut().link_lost();
    r.settled();
    assert_eq!(loads(&r), 3, "asked again after the link came back");
    assert_eq!(saves(&r), saves_before);

    // The answer comes: setup resumes where it stopped.
    let load = request_id(&r, |q| matches!(q, SetupRequest::LoadProgress));
    let saved = serde_json::json!({"schema": 1, "current": "apps", "steps": {"welcome": "done"}});
    r.model.borrow().say(DaemonMessage::setup_ok(load, &saved));
    r.app.borrow_mut().pump();
    r.settled();
    assert!(!shows(&r, "not answering"));
    assert!(shows(&r, "Welcome back"), "resumed from the saved progress");
}

fn setup_input_says_why() {
    let r = rig();
    show(&r, "setup", "input");
    let id = request_id(&r, |q| matches!(q, SetupRequest::InputDevices));
    fail(&r, id, "the input helper did not start.");
    assert!(
        shows(
            &r,
            "The remotes and controllers could not be listed. Unplug the receiver, plug it back in, then choose Look for devices again."
        ),
        "what to do is shown"
    );
    assert!(!shows(&r, "the input helper did not start"), "the raw reason goes to the log, not the screen");
    assert!(!shows(&r, "No remote, controller or mouse was found."), "not 'nothing found'");
}

fn setup_apps_says_why() {
    let r = rig();
    show(&r, "setup", "apps");
    let id = request_id(&r, |q| matches!(q, SetupRequest::SystemCheck));
    fail(&r, id, "PowerShell did not answer.");
    assert!(shows(&r, "The check of this PC did not finish: PowerShell did not answer."), "the reason is shown");
}

fn setup_jellyfin_says_why() {
    let r = rig();
    // Setup resumes at Sign in with Jellyfin chosen (its saved progress).
    show(&r, "setup", "");
    let load = request_id(&r, |q| matches!(q, SetupRequest::LoadProgress));
    let saved = serde_json::json!({"schema": 1, "current": "signIn", "apps": ["jellyfin"]});
    r.model.borrow().say(DaemonMessage::setup_ok(load, &saved));
    r.app.borrow_mut().pump();
    r.settled();
    assert!(r.app.borrow_mut().focus("jellyfin-search"), "Find Jellyfin can take the focus");
    r.settled();
    r.app.borrow_mut().action(Action::Ok);
    r.settled();
    let id = request_id(&r, |q| matches!(q, SetupRequest::JellyfinDiscover));
    fail(&r, id, "the network could not be searched.");
    assert!(
        shows(&r, "The search for Jellyfin did not finish: the network could not be searched."),
        "the reason is shown"
    );
    assert!(!shows(&r, "No Jellyfin server answered"), "not 'none answered'");
}

/// The countries that did not load say what to do, and Try again asks again.
fn setup_weather_offers_try_again() {
    let r = rig();
    show(&r, "setup", "weather");
    let countries = |q: &SetupRequest| matches!(q, SetupRequest::WeatherCountries);
    let id = request_id(&r, countries);
    let asked = sent_count(&r, countries);
    fail(&r, id, "the weather service did not answer.");
    assert!(shows(&r, "The list of countries did not load. Check the internet connection, then choose Try again."));
    assert!(!shows(&r, "the weather service did not answer"), "the raw reason is not shown");
    assert!(r.app.borrow_mut().focus("weather-retry"), "Try again can take the focus");
    r.settled();
    act(&r, Action::Ok);
    assert_eq!(sent_count(&r, countries), asked + 1, "the countries are asked for again");
    assert!(!shows(&r, "The list of countries did not load."), "the problem goes while it asks");
}

fn act(r: &Rig, action: Action) {
    r.app.borrow_mut().action(action);
    r.settled();
}

fn wait_past_the_timeout(r: &Rig) {
    i_slint_backend_testing::mock_elapsed_time(std::time::Duration::from_secs(31));
    r.settled();
    r.settled();
}

/// While the saved answers do not come, setup never holds the screen: Back
/// leaves it, Home goes home (at once once the service is not answering,
/// on a second press before that), and "Continue without earlier answers"
/// goes on without saving anything over them (review of 12 December, #1).
fn setup_loading_never_holds_the_screen() {
    // Back leaves setup while it loads.
    let r = rig();
    show(&r, "setup", "");
    act(&r, Action::Back);
    assert_ne!(r.app.borrow().current_screen(), "setup", "Back leaves setup while it loads");

    // Home goes home once the service is not answering.
    let r = rig();
    show(&r, "setup", "");
    wait_past_the_timeout(&r);
    assert!(shows(&r, "not answering"));
    act(&r, Action::Home);
    assert_ne!(r.app.borrow().current_screen(), "setup", "Home goes home");

    // Before that, a first Home waits for the list of steps, a second goes home.
    let r = rig();
    show(&r, "setup", "");
    act(&r, Action::Home);
    assert_eq!(r.app.borrow().current_screen(), "setup", "a first Home waits for the list of steps");
    act(&r, Action::Home);
    assert_ne!(r.app.borrow().current_screen(), "setup", "a second Home goes home");

    // Continue without earlier answers: setup goes on and saves nothing.
    let r = rig();
    show(&r, "setup", "");
    let saves_before = saves(&r);
    assert!(!r.app.borrow_mut().focus("loading-continue"), "not offered while it is still loading");
    wait_past_the_timeout(&r);
    assert!(r.app.borrow_mut().focus("loading-continue"), "offered once the service is not answering");
    r.settled();
    act(&r, Action::Ok);
    assert!(shows(&r, "are not saved"), "says the answers are not saved");
    assert!(!shows(&r, "not answering"), "no longer waits");
    assert!(r.app.borrow_mut().focus("welcome-skip"), "the first step is open");
    r.settled();
    act(&r, Action::Ok);
    assert_eq!(saves(&r), saves_before, "nothing is saved over the answers it never got");
    // A late answer is not taken any more.
    let load = request_id(&r, |q| matches!(q, SetupRequest::LoadProgress));
    let saved = serde_json::json!({"schema": 1, "current": "apps", "steps": {"welcome": "done"}});
    r.model.borrow().say(DaemonMessage::setup_ok(load, &saved));
    r.app.borrow_mut().pump();
    r.settled();
    assert!(!shows(&r, "Welcome back"), "a late answer does not move setup");
}

/// The start-up switch waits for the helper, but not for ever: with no
/// answer it says what to do instead of "Waiting…" (review 18 December).
fn settings_says_when_the_helper_is_silent() {
    let r = rig();
    show(&r, "settings", "general");
    assert!(shows(&r, "Waiting for Tenfoot’s helper"), "first it waits");
    i_slint_backend_testing::mock_elapsed_time(std::time::Duration::from_secs(11));
    r.settled();
    assert!(!shows(&r, "Waiting for Tenfoot’s helper"), "the wait ends");
    assert!(shows(&r, "Tenfoot’s helper is not answering. Restart this PC"), "and says what to do");
}
