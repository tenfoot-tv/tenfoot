//! What the settings code protects, chosen by the family (owner, 7 December
//! 2026; config.json `codeAsks`), driven like the remote on the offline link,
//! where the code is 1234 and the link answers as the daemon does.
//!
//! - Each switch on: its thing asks; off: it opens straight away. Opening the
//!   network screen never asks; joining a new network and forgetting one do.
//! - A right code counts for the rest of the visit (Settings, then Themes from
//!   it, asks once) and is forgotten back on the home screen.
//! - "Settings code" always asks, so turning a switch off always asks; a new
//!   code (typed twice) and removing the code take effect at once; no code:
//!   nothing asks.
//! - On startup: the code screen comes first, Back and Home stay on it, and
//!   once the code is right nothing else asks; turning the switch on later
//!   never locks the running session.
//! - The setup wizard's "What asks for the code" step asks for a code set in
//!   an earlier run before it shows the switches.
//!
//!   cargo test -p tenfoot-ui --test settings_code

mod common;

use launcher_core::admin::CodeAsks;
use launcher_core::config::OnScreenKeyboard;
use launcher_core::protocol::{Action, DaemonMessage, SetupRequest, UiMessage};
use slint::ComponentHandle;
use tenfoot_ui::app::AppRc;
use tenfoot_ui::{SettingsState, SetupState};

#[test]
fn settings_code() {
    common::init();
    defaults_ask_for_their_things();
    switches_off_open_straight_away();
    one_code_per_visit();
    the_section_always_asks_and_changes_the_switches();
    a_new_code_and_no_code();
    startup_code_screen();
    the_wizard_step_asks_for_an_older_code();
}

// ----- Helpers -----

const OFF: CodeAsks =
    CodeAsks { settings: false, adding_apps: false, wifi_changes: false, look: false, on_startup: false };

fn act(app: &AppRc, action: Action) {
    app.borrow_mut().action(action);
    common::settle();
}

fn choose(app: &AppRc, id: &str) {
    assert!(common::focus(app, id), "{id} can take the focus on {}", app.borrow().current_screen());
    act(app, Action::Ok);
}

fn screen(app: &AppRc) -> &'static str {
    app.borrow().current_screen()
}

fn settings_view(app: &AppRc) -> String {
    app.borrow().ui().global::<SettingsState>().get_view().to_string()
}

/// The digits with the remote's number buttons.
fn type_code(app: &AppRc, code: &str) {
    const DIGITS: [Action; 10] = [
        Action::Digit0,
        Action::Digit1,
        Action::Digit2,
        Action::Digit3,
        Action::Digit4,
        Action::Digit5,
        Action::Digit6,
        Action::Digit7,
        Action::Digit8,
        Action::Digit9,
    ];
    for c in code.chars() {
        let d = c.to_digit(10).expect("a digit") as usize;
        act(app, DIGITS[d]);
    }
}

/// What the daemon would say after storing the switches.
fn switches(app: &AppRc, asks: CodeAsks) {
    app.borrow_mut().receive(DaemonMessage::UiSettings {
        on_screen_keyboard: OnScreenKeyboard::Tenfoot,
        home_widgets: Default::default(),
        code_asks: asks,
        show_now_playing: false,
        ui_sounds: false,
        screen_mode: Some(launcher_core::config::ScreenMode::SharedPc),
    });
    common::settle();
}

fn fresh() -> AppRc {
    let app = common::one_row_app();
    app.borrow_mut().set_home("one-row");
    common::settle();
    app
}

fn sent_asks(app: &AppRc) -> Vec<CodeAsks> {
    app.borrow()
        .sent()
        .into_iter()
        .filter_map(|m| match m {
            UiMessage::UiSettings { code_asks, .. } => code_asks,
            _ => None,
        })
        .collect()
}

// ----- Scenarios -----

fn defaults_ask_for_their_things() {
    let app = fresh();
    // Settings: the code first; a wrong code says so and stays.
    app.borrow_mut().open("settings", "");
    common::settle();
    assert_eq!(settings_view(&app), "code");
    type_code(&app, "9999");
    assert_eq!(settings_view(&app), "code");
    assert!(!app.borrow().ui().global::<SettingsState>().get_message().is_empty(), "a wrong code says so");
    type_code(&app, "1234");
    assert_eq!(settings_view(&app), "list");
    act(&app, Action::Home);

    // Add an app (the tile a home screen without apps shows).
    common::press_add_an_app(&app);
    assert_eq!((screen(&app), settings_view(&app).as_str()), ("settings", "code"), "adding apps asks");
    act(&app, Action::Home);

    // The network screen opens without the code; a new network asks, a saved one does not.
    app.borrow_mut().show_view("network", "");
    common::settle();
    assert_eq!(screen(&app), "network");
    choose(&app, "network-row-2"); // Cafe-Guest: open, never joined
    assert_eq!(app.borrow().focused().as_deref(), Some("network-code-1"), "joining a new network asks");
    type_code(&app, "1234");
    assert!(
        app.borrow().sent().iter().any(|m| matches!(m, UiMessage::Wifi(launcher_core::protocol::WifiRequest::Connect { ssid, .. }) if ssid == "Cafe-Guest")),
        "the right code joins it"
    );
    act(&app, Action::Home);
    app.borrow_mut().show_view("network", "");
    common::settle();
    choose(&app, "network-row-0"); // Home-5G: saved
    assert_ne!(app.borrow().focused().as_deref(), Some("network-code-1"), "a saved network never asks");
    act(&app, Action::Home);
}

fn switches_off_open_straight_away() {
    let app = fresh();
    switches(&app, OFF);
    app.borrow_mut().open("settings", "");
    common::settle();
    assert_eq!(settings_view(&app), "list", "Settings off: no code");
    // Look off: Themes from the list opens at once.
    choose(&app, "settings-themes");
    assert_eq!(screen(&app), "themes");
    act(&app, Action::Home);
    common::press_add_an_app(&app);
    assert_eq!(screen(&app), "add-app", "Adding apps off: no code");
    act(&app, Action::Home);
    app.borrow_mut().show_view("network", "");
    common::settle();
    choose(&app, "network-row-2");
    assert_ne!(app.borrow().focused().as_deref(), Some("network-code-1"), "Wi-Fi changes off: no code");
    act(&app, Action::Home);

    // Only Look on: Settings opens, Themes from it asks.
    switches(&app, CodeAsks { look: true, ..OFF });
    app.borrow_mut().open("settings", "");
    common::settle();
    assert_eq!(settings_view(&app), "list");
    choose(&app, "settings-themes");
    assert_eq!((screen(&app), settings_view(&app).as_str()), ("settings", "code"), "Look on: Themes asks");
    // Back on the code view returns to the list, not home.
    act(&app, Action::Back);
    assert_eq!((screen(&app), settings_view(&app).as_str()), ("settings", "list"));
    choose(&app, "settings-themes");
    type_code(&app, "1234");
    assert_eq!(screen(&app), "themes", "the right code opens Themes");
    act(&app, Action::Home);
}

fn one_code_per_visit() {
    let app = fresh();
    app.borrow_mut().open("settings", "");
    common::settle();
    type_code(&app, "1234");
    // Look is on too, but the code was typed in this visit.
    choose(&app, "settings-themes");
    assert_eq!(screen(&app), "themes", "one code per visit");
    // Back on the home screen the next visit asks again.
    act(&app, Action::Home);
    app.borrow_mut().open("settings", "");
    common::settle();
    assert_eq!(settings_view(&app), "code", "home forgets the code");
    act(&app, Action::Home);
}

fn the_section_always_asks_and_changes_the_switches() {
    let app = fresh();
    switches(&app, OFF);
    app.borrow_mut().open("settings", "");
    common::settle();
    assert_eq!(settings_view(&app), "list");
    // Everything off, yet the code's own section asks.
    choose(&app, "settings-code");
    assert_eq!(settings_view(&app), "code", "the Settings code section always asks");
    type_code(&app, "1234");
    assert_eq!(settings_view(&app), "code-asks");
    let (code_set, asks_settings, asks_look) = {
        let a = app.borrow();
        let s = a.ui().global::<SettingsState>();
        (s.get_code_set(), s.get_asks_settings(), s.get_asks_look())
    };
    assert!(code_set);
    assert!(!asks_settings && !asks_look);
    choose(&app, "asks-look");
    assert_eq!(sent_asks(&app).last(), Some(&CodeAsks { look: true, ..OFF }), "a switch goes to the daemon");
    assert!(app.borrow().ui().global::<SettingsState>().get_asks_look(), "and shows at once");
    // Back to the list, then out.
    act(&app, Action::Back);
    assert_eq!(settings_view(&app), "list");
    act(&app, Action::Home);
}

fn a_new_code_and_no_code() {
    let app = fresh();
    app.borrow_mut().open("settings", "");
    common::settle();
    type_code(&app, "1234");
    choose(&app, "settings-code");
    assert_eq!(settings_view(&app), "code-asks", "the code was typed in this visit");
    // Two different codes: start again.
    choose(&app, "code-new");
    type_code(&app, "5678");
    type_code(&app, "5679");
    assert_eq!(settings_view(&app), "code");
    assert!(!app.borrow().ui().global::<SettingsState>().get_message().is_empty());
    type_code(&app, "5678");
    type_code(&app, "5678");
    assert_eq!(settings_view(&app), "code-asks");
    assert!(
        app.borrow().sent().iter().any(
            |m| matches!(m, UiMessage::Setup { request: SetupRequest::SetAdminCode { code }, .. } if code == "5678")
        )
    );
    app.borrow_mut().pump();
    common::settle();
    assert!(app.borrow().ui().global::<SettingsState>().get_code_status().contains("saved"));
    act(&app, Action::Home);
    // The new code counts at once; the old one no longer does.
    app.borrow_mut().open("settings", "");
    common::settle();
    type_code(&app, "1234");
    assert_eq!(settings_view(&app), "code", "the old code is refused");
    type_code(&app, "5678");
    assert_eq!(settings_view(&app), "list", "the new code opens Settings");

    // Remove it: nothing asks any more.
    choose(&app, "settings-code");
    choose(&app, "code-remove");
    app.borrow_mut().pump();
    common::settle();
    assert!(
        app.borrow().sent().iter().any(|m| matches!(m, UiMessage::Setup { request: SetupRequest::ClearAdminCode, .. }))
    );
    assert!(!app.borrow().ui().global::<SettingsState>().get_code_set());
    act(&app, Action::Home);
    app.borrow_mut().open("settings", "");
    common::settle();
    assert_eq!(settings_view(&app), "list", "no code: Settings opens");
    act(&app, Action::Home);
    common::press_add_an_app(&app);
    assert_eq!(screen(&app), "add-app", "no code: adding apps opens");
    act(&app, Action::Home);
}

fn startup_code_screen() {
    let app = fresh();
    // The daemon's settings at start say "On startup", the rest off.
    switches(&app, CodeAsks { on_startup: true, ..OFF });
    assert_eq!(screen(&app), "lock", "Tenfoot starts on the code screen");
    assert_eq!(app.borrow().focused().as_deref(), Some("lock-1"));
    act(&app, Action::Back);
    assert_eq!(screen(&app), "lock", "Back stays");
    act(&app, Action::Home);
    assert_eq!(screen(&app), "lock", "Home stays");
    assert_eq!(app.borrow().focused().as_deref(), Some("lock-1"));
    // The admin combination's Settings asks for the code too.
    app.borrow_mut().receive(DaemonMessage::AdminMenu);
    common::settle();
    assert_eq!((screen(&app), settings_view(&app).as_str()), ("settings", "code"));
    act(&app, Action::Back);
    assert_eq!(screen(&app), "lock");
    type_code(&app, "4321");
    assert_eq!(screen(&app), "lock", "a wrong code stays");
    choose(&app, "lock-1");
    choose(&app, "lock-2");
    choose(&app, "lock-3");
    choose(&app, "lock-4");
    assert_eq!(screen(&app), app.borrow().home_screen(), "the right code opens Tenfoot");
    // Once right, nothing else asks until Tenfoot restarts, whatever the switches.
    switches(&app, CodeAsks { on_startup: true, ..CodeAsks::default() });
    assert_eq!(screen(&app), app.borrow().home_screen(), "no second lock");
    app.borrow_mut().open("settings", "");
    common::settle();
    assert_eq!(settings_view(&app), "list", "nothing else asks");
    act(&app, Action::Home);

    // Turning the switch on in Settings never locks the running session.
    let app = fresh();
    app.borrow_mut().open("settings", "");
    common::settle();
    type_code(&app, "1234");
    choose(&app, "settings-code");
    choose(&app, "asks-on-startup");
    assert_eq!(sent_asks(&app).last().map(|a| a.on_startup), Some(true));
    act(&app, Action::Home);
    assert_ne!(screen(&app), "lock");
}

fn the_wizard_step_asks_for_an_older_code() {
    let app = fresh();
    app.borrow_mut().show_view("setup", "codeAsks");
    common::settle();
    let locked = app.borrow().ui().global::<SetupState>().get_asks_locked();
    assert!(locked, "a code from an earlier run is asked for first");
    // The same pad as step 1: Clear, 0 and Delete at the bottom.
    let typed = |app: &AppRc| app.borrow().ui().global::<SetupState>().get_code_typed();
    choose(&app, "asks-code-5");
    choose(&app, "asks-code-6");
    assert_eq!(typed(&app), 2);
    choose(&app, "asks-code-clear");
    assert_eq!(typed(&app), 0, "Clear empties the boxes");
    type_code(&app, "1234");
    assert!(!app.borrow().ui().global::<SetupState>().get_asks_locked());
    choose(&app, "asks-adding-apps");
    assert_eq!(sent_asks(&app).last(), Some(&CodeAsks { adding_apps: false, ..CodeAsks::default() }));
    // The text size step: Bigger and Smaller go one step at a time.
    app.borrow_mut().show_view("setup", "textSize");
    common::settle();
    choose(&app, "text-bigger");
    let display = |app: &AppRc| {
        app.borrow().sent().into_iter().rev().find_map(|m| match m {
            UiMessage::Display { text_scale, .. } => text_scale,
            _ => None,
        })
    };
    assert_eq!(display(&app), Some(1.15));
    assert_eq!(app.borrow().ui().global::<SetupState>().get_text_size(), "1.15×", "the size shows at once");
    choose(&app, "text-smaller");
    choose(&app, "text-smaller");
    assert_eq!(display(&app), Some(0.85));
    act(&app, Action::Home);
}
