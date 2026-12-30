//! Behaviour tests (the owner's Wyse test, 6 December 2026: "much more
//! thorough tests of behaviour, not only screens"). Scenarios, each from the
//! viewer's side: launching an app, returning home, adding an app, an app
//! still open. After every step exactly one item is focused.
//!
//! - On the offline link (`OfflineLink` with scripted daemon answers): the
//!   UI's side of every exchange with the daemon, including the pictures drawn
//!   on Slint's testing backend (the "Opening ..." overlay is opaque in the
//!   skin's colours from the click on; nothing white or empty in between).
//! - Joined: the real daemon's handlers (`launcherd::supervisor::Daemon` on
//!   its fake desktop, a temporary config folder) wired to the real window in
//!   the same thread: `saveApp` writes the files, `configChanged` comes back,
//!   the UI reads the rows again and the new tile is on screen; then it is
//!   launched, ends by itself, and Home inside an app is pressed.
//!
//! Input is driven from inside the program; nothing reaches the desktop.
//!
//!   cargo test -p tenfoot-ui --test behaviour

mod common;

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::mpsc::{Receiver, channel};

use i_slint_backend_testing::ElementHandle;
use launcher_core::apps::{AppEntry, FullscreenMode, Launch, RowsFile};
use launcher_core::config::{Config, ConfigPaths, read_json, write_json};
use launcher_core::protocol::{
    Action, ConfigFile, DaemonMessage, RawPress, SessionState, SetupEvent, SetupRequest, UiMessage,
};
use launcherd::ipc::Incoming;
use launcherd::platform::AppProcesses;
use launcherd::platform::fake::windows::FakeDesktop;
use launcherd::state::Millis;
use launcherd::supervisor::{Daemon, FORCE_HOME_AFTER, NoSession, Options as DaemonOptions, UI_KEY, UiCommand};
use slint::platform::{Key, WindowEvent};
use slint::{ComponentHandle, LogicalPosition, Model, Rgba8Pixel, SharedPixelBuffer};
use tenfoot_ui::app::{App, AppRc, Options};
use tenfoot_ui::core::input::KeyPress;
use tenfoot_ui::link::offline::Replies;
use tenfoot_ui::link::{DaemonLink, Inbox};
use tenfoot_ui::{AppWindow, Focus, HomeData, Nav, SettingsState, SetupState, ThemesState, Tokens};

#[test]
fn behaviour() {
    common::init();
    // Offline link.
    launch_opens_and_returns_to_the_tile();
    home_inside_an_app_lands_where_the_home_screen_says();
    a_failed_launch_shows_a_notice_and_keeps_the_tile();
    opening_covers_the_screen_from_the_click();
    home_works_from_anywhere();
    a_running_app_is_marked();
    input_capture_leaves_only_home();
    setup_home_opens_the_step_list();
    the_input_test_captures_the_keys();
    text_fields_take_typing();
    home_screens_draw_the_notice_once();
    items_below_the_fold_are_reachable();
    letters_are_text_not_actions();
    the_pointer_home_button_is_not_yellow();
    a_screens_own_notice_holds_only_while_it_is_on_top();
    a_chosen_town_fetches_the_weather_at_once();
    // The real daemon's handlers next to the window.
    joined_add_launch_and_return();
    most_used_first_and_only_when_home_starts_again();
    recently_used_first_and_only_when_home_starts_again();
}

// ----- Weather -----

/// The forecast URLs the fake weather service was asked for.
static WEATHER_ASKED: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

fn fake_weather(url: &str) -> Result<String, String> {
    WEATHER_ASKED.lock().expect("the list").push(url.to_string());
    Err("the fake service".into())
}

/// Brother, 9 December 2026: a town picked in Settings "doesn't set, just goes
/// away". The daemon saved it, but the window asked for the forecast only every
/// 30 minutes: `configChanged` must ask at once.
fn a_chosen_town_fetches_the_weather_at_once() {
    let root = std::env::temp_dir().join(format!("tenfoot-weather-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let paths = ConfigPaths::new(&root);
    paths.save_config(&Default::default()).expect("config.json");
    let options = Options { config_dir: Some(root.clone()), weather_get: Some(fake_weather), ..Options::default() };
    let app = tenfoot_ui::offline_app(options, common::SIZE).expect("the window");
    common::settle();

    let mut config = paths.load_config().expect("config.json");
    config.weather =
        Some(launcher_core::config::WeatherPlace { name: "Testville".into(), latitude: 41.08, longitude: -81.52 });
    paths.save_config(&config).expect("config.json");
    app.borrow_mut().receive(DaemonMessage::ConfigChanged { what: launcher_core::protocol::ConfigFile::Config });
    common::settle();

    let asked = (0..40).any(|_| {
        if WEATHER_ASKED.lock().expect("the list").iter().any(|u| u.contains("latitude=41.08")) {
            return true;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
        false
    });
    assert!(asked, "the forecast for the new town was asked for at once");
    let _ = std::fs::remove_dir_all(&root);
}

// ----- Helpers -----

fn offline(replies: &Replies) -> AppRc {
    let app = tenfoot_ui::offline_app_with(Options::default(), common::SIZE, replies.clone()).expect("the window");
    common::settle();
    app
}

fn press(app: &AppRc, key: Key) {
    app.borrow_mut().key(&KeyPress::key(key));
    common::settle();
}

fn receive(app: &AppRc, message: DaemonMessage) {
    app.borrow_mut().receive(message);
    common::settle();
}

fn state(app: &AppRc, state: SessionState) {
    receive(app, DaemonMessage::State { state });
}

fn focus(app: &AppRc, id: &str) {
    assert!(app.borrow_mut().focus(id) || app.borrow().focused().as_deref() == Some(id), "{id} can take the focus");
    common::settle();
}

fn focused(app: &AppRc) -> String {
    app.borrow().focused().unwrap_or_default()
}

fn first_item(app: &AppRc) -> String {
    app.borrow().items().first().map(|i| i.id.clone()).unwrap_or_default()
}

fn opening(app: &AppRc) -> String {
    app.borrow().ui().global::<Nav>().get_opening().to_string()
}

fn notice(app: &AppRc) -> String {
    app.borrow().ui().global::<Nav>().get_notice().to_string()
}

fn sent(app: &AppRc) -> Vec<UiMessage> {
    app.borrow().sent()
}

fn count(app: &AppRc, what: impl Fn(&UiMessage) -> bool) -> usize {
    sent(app).iter().filter(|m| what(m)).count()
}

/// Exactly one item focused, on screen, the same in Slint and the core, with one ring.
fn one_focus(app: &AppRc, when: &str) {
    app.borrow_mut().refresh_focus(false);
    let a = app.borrow();
    let focused = a.focused().unwrap_or_else(|| panic!("nothing focused {when}"));
    assert!(a.items().iter().any(|i| i.id == focused), "the focused item {focused} is not on screen {when}");
    assert_eq!(a.ui().global::<Focus>().get_focused(), focused.as_str(), "Slint and the core disagree {when}");
    let marks = common::checks::focus_marks(a.ui());
    assert_eq!(marks, 1, "{marks} focus marks {when}");
}

fn has_label(app: &AppRc, label: &str) -> bool {
    ElementHandle::find_by_accessible_label(app.borrow().ui(), label).next().is_some()
}

/// What a frame is made of: the share of pixels in the colour "Opening ..."
/// is drawn in (the skin's strong surface) and in white.
struct Frame {
    background: f64,
    white: f64,
    pixels: SharedPixelBuffer<Rgba8Pixel>,
}

fn color_of(c: slint::Color) -> Rgba8Pixel {
    Rgba8Pixel { r: c.red(), g: c.green(), b: c.blue(), a: 255 }
}

fn frame(app: &AppRc) -> Frame {
    let a = app.borrow();
    let pixels = a.ui().window().take_snapshot().expect("a snapshot");
    let background = color_of(a.ui().global::<Tokens>().get_color_surface_strong());
    let white = Rgba8Pixel { r: 255, g: 255, b: 255, a: 255 };
    let all = pixels.as_slice();
    let share = |want: Rgba8Pixel| all.iter().filter(|p| **p == want).count() as f64 / all.len() as f64;
    Frame { background: share(background), white: share(white), pixels }
}

/// While "Opening ..." shows: the whole frame is the skin's strong surface with
/// the overlay's words on it, nothing of the home screen and nothing white.
fn assert_opening_frame(app: &AppRc, when: &str) {
    let f = frame(app);
    assert!(f.background > 0.9, "only {:.0} % of the frame is the overlay color {when}", f.background * 100.0);
    assert!(f.white < 0.05, "{:.0} % of the frame is white {when}", f.white * 100.0);
}

/// The home screen is drawn (not an empty or white frame).
fn assert_home_frame(app: &AppRc, when: &str) {
    let f = frame(app);
    assert!(f.background < 0.9, "the frame is empty {when}");
    assert!(f.white < 0.2, "{:.0} % of the frame is white {when}", f.white * 100.0);
}

// ----- Offline scenarios -----

/// OK on a tile: `launch`, "Opening ...", the heartbeat stops while the app is
/// in front, and when it ends by itself home comes back with its tile focused.
fn launch_opens_and_returns_to_the_tile() {
    let replies = Replies::default();
    let app = offline(&replies);
    focus(&app, "tile-0-1");
    press(&app, Key::Return);
    assert!(sent(&app).contains(&UiMessage::Launch { app_id: "roku".into() }), "OK sends launch");
    assert_eq!(opening(&app), "The Roku Channel");
    assert_opening_frame(&app, "while the app starts");
    assert!(app.borrow().heartbeat(), "the heartbeat runs while the app starts");
    one_focus(&app, "while the app starts");

    // Arrows and OK do nothing under "Opening ..." (no second launch).
    press(&app, Key::RightArrow);
    press(&app, Key::Return);
    assert_eq!(focused(&app), "tile-0-1");
    assert_eq!(count(&app, |m| matches!(m, UiMessage::Launch { .. })), 1);

    state(&app, SessionState::App { app_ids: vec!["roku".into()] });
    assert!(!app.borrow().heartbeat(), "the heartbeat stops while the app is in front");
    assert!(!app.borrow().visible(), "the window hides while the app is in front");
    // The last frame drawn is still "Opening ..." in the skin's colours.
    assert_opening_frame(&app, "while the app is in front (hidden)");

    receive(&app, DaemonMessage::AppExited { app_id: "roku".into(), code: Some(0) });
    state(&app, SessionState::Returning);
    assert!(app.borrow().visible(), "the window shows again on the way back");
    assert!(app.borrow().heartbeat());
    assert_eq!(opening(&app), "");
    assert_eq!(app.borrow().current_screen(), tenfoot_ui::screens::DEFAULT_HOME);
    assert_eq!(focused(&app), "tile-0-1", "the tile that was opened has the focus");
    assert_home_frame(&app, "on the way back");
    state(&app, SessionState::Home);
    assert_eq!(focused(&app), "tile-0-1");
    one_focus(&app, "back home");
}

/// Home pressed inside the app (the daemon closes it; the UI only hears the
/// states): the app just used on a home screen that remembers it
/// (`Screen::return_focus`), the first item on any other.
fn home_inside_an_app_lands_where_the_home_screen_says() {
    for (shell, remembers) in [("dock", true), ("lavender", false)] {
        let replies = Replies::default();
        let app = offline(&replies);
        app.borrow_mut().set_home(shell);
        common::settle();
        press(&app, Key::Home);
        let first = first_item(&app);
        focus(&app, "tile-0-2");
        press(&app, Key::Return);
        state(&app, SessionState::App { app_ids: vec!["youtube".into()] });
        state(&app, SessionState::Returning);
        state(&app, SessionState::Home);
        assert_eq!(focused(&app), if remembers { "tile-0-2".to_string() } else { first }, "{shell}");
        assert_eq!(opening(&app), "");
        one_focus(&app, "after Home inside an app");
    }
}

/// `launchFailed`: a plain notice, no "Opening ...", the same tile focused,
/// whether the daemon refused at once or after it started.
fn a_failed_launch_shows_a_notice_and_keeps_the_tile() {
    let replies = Replies::default();
    let app = offline(&replies);
    let failed = |m: &str| DaemonMessage::LaunchFailed { app_id: "youtube".into(), message: m.into() };

    // Refused at once (no state change).
    replies.push("launch", vec![failed("YouTube did not open. Try again.")]);
    focus(&app, "tile-0-2");
    press(&app, Key::Return);
    assert_eq!(notice(&app), "YouTube did not open. Try again.");
    assert_eq!(opening(&app), "");
    assert_eq!(focused(&app), "tile-0-2");
    assert!(app.borrow().heartbeat());
    one_focus(&app, "after a refused launch");

    // Started, then failed (the daemon's timeout): launching, launchFailed, returning, home.
    replies.push(
        "launch",
        vec![
            DaemonMessage::State { state: SessionState::Launching { app_id: "youtube".into() } },
            failed("The app did not open. Try again, or ask for help."),
            DaemonMessage::State { state: SessionState::Returning },
            DaemonMessage::State { state: SessionState::Home },
        ],
    );
    focus(&app, "tile-0-0");
    focus(&app, "tile-0-2");
    press(&app, Key::Return);
    assert_eq!(notice(&app), "The app did not open. Try again, or ask for help.");
    assert_eq!(opening(&app), "");
    assert_eq!(focused(&app), "tile-0-2");
    one_focus(&app, "after a launch that timed out");

    // A launch works again afterwards.
    press(&app, Key::Return);
    assert_eq!(opening(&app), "YouTube");
}

/// "Opening ..." shows from the click, before the daemon has answered, and in
/// Lite mode too; the window's own background is the skin's, never white.
fn opening_covers_the_screen_from_the_click() {
    let replies = Replies::default();
    let app = offline(&replies);
    let background = app.borrow().ui().global::<Tokens>().get_color_background();
    assert_ne!(color_of(background), Rgba8Pixel { r: 255, g: 255, b: 255, a: 255 }, "the window is never white");
    assert_home_frame(&app, "at the start");
    for lite in [false, true] {
        app.borrow_mut().set_display(common::display(lite, 1.0));
        common::settle();
        replies.push("launch", vec![]); // the daemon has not answered yet
        focus(&app, "tile-0-1");
        focus(&app, "tile-0-0");
        press(&app, Key::Return);
        assert_eq!(opening(&app), "Stremio", "lite {lite}");
        assert_opening_frame(&app, &format!("before the daemon answered (lite {lite})"));
        // The mouse: a click anywhere under "Opening ..." starts nothing.
        let ui = app.borrow().ui().clone_strong();
        let at = LogicalPosition::new(200.0, 900.0);
        ui.window().dispatch_event(WindowEvent::PointerMoved { position: at });
        ui.window().dispatch_event(WindowEvent::PointerPressed {
            position: at,
            button: slint::platform::PointerEventButton::Left,
        });
        ui.window().dispatch_event(WindowEvent::PointerReleased {
            position: at,
            button: slint::platform::PointerEventButton::Left,
        });
        common::settle();
        assert_eq!(count(&app, |m| matches!(m, UiMessage::Launch { .. })), if lite { 2 } else { 1 });
        press(&app, Key::Home);
        assert_eq!(opening(&app), "");
        assert_home_frame(&app, &format!("after Home (lite {lite})"));
    }
}

/// How to get somewhere before pressing Home.
type Place = Box<dyn Fn(&AppRc)>;

/// Home from the home screen, deep in Settings, the Opening overlay and the
/// daemon's `input {home}`: home's first item, `home` sent. In every setup
/// step: the wizard's list of steps instead.
fn home_works_from_anywhere() {
    let replies = Replies::default();
    let app = offline(&replies);
    let first = first_item(&app);
    let homes = |app: &AppRc| count(app, |m| matches!(m, UiMessage::Home));
    let mut places: Vec<(String, Place)> = vec![(
        "the home screen".into(),
        Box::new(|app: &AppRc| {
            focus(app, "tile-0-2");
        }),
    )];
    let settings_last = tenfoot_ui::screens::settings::VIEWS.last().copied().unwrap_or("");
    places.push((
        format!("settings ({settings_last})"),
        Box::new(move |app: &AppRc| {
            app.borrow_mut().show_view("settings", settings_last);
            common::settle();
        }),
    ));
    for step in tenfoot_ui::screens::setup::VIEWS {
        places.push((
            format!("setup ({step})"),
            Box::new(move |app: &AppRc| {
                app.borrow_mut().show_view("setup", step);
                common::settle();
            }),
        ));
    }
    places.push((
        "the Opening overlay".into(),
        Box::new(|app: &AppRc| {
            focus(app, "tile-0-1");
            press(app, Key::Return);
            assert_ne!(opening(app), "");
        }),
    ));
    for (name, go) in &places {
        for by_daemon in [false, true] {
            go(&app);
            let before = homes(&app);
            if by_daemon {
                receive(&app, DaemonMessage::Input { action: Action::Home });
            } else {
                press(&app, Key::Home);
            }
            // The setup wizard handles Home itself: its list of steps, first
            // item focused, the wizard open, the daemon not told.
            if name.starts_with("setup") {
                assert_eq!(app.borrow().current_screen(), "setup", "Home in {name} keeps the wizard open");
                assert_eq!(setup_view(&app), "overview", "Home in {name} opens the list of steps");
                assert_eq!(focused(&app), "overview-continue", "Home in {name}");
                assert_eq!(homes(&app), before, "Home in {name} tells the daemon nothing");
                one_focus(&app, &format!("after Home in {name}"));
                app.borrow_mut().go_home(false);
                common::settle();
                continue;
            }
            let a = app.borrow();
            assert_eq!(a.current_screen(), a.home_screen(), "Home from {name}");
            drop(a);
            assert_eq!(focused(&app), first, "Home from {name} lands on the first item");
            assert_eq!(homes(&app), before + 1, "Home from {name} tells the daemon");
            assert_eq!(opening(&app), "", "Home from {name}");
            one_focus(&app, &format!("after Home from {name}"));
        }
    }
}

/// Input capture (the setup wizard's input test): keys and daemon `input`
/// actions are not acted on, letters are not typed; Home still goes home and
/// ends the capture.
fn input_capture_leaves_only_home() {
    let replies = Replies::default();
    let app = offline(&replies);
    focus(&app, "tile-0-1");
    app.borrow_mut().capture_input(true);
    press(&app, Key::RightArrow);
    receive(&app, DaemonMessage::Input { action: Action::Down });
    press(&app, Key::Return);
    assert_eq!(focused(&app), "tile-0-1", "nothing moved while captured");
    assert_eq!(count(&app, |m| matches!(m, UiMessage::Launch { .. })), 0, "OK started nothing");
    press(&app, Key::Home);
    assert_eq!(focused(&app), first_item(&app), "Home works while captured");
    press(&app, Key::RightArrow);
    assert_ne!(focused(&app), first_item(&app), "the capture ended with Home");
    one_focus(&app, "after the capture");
}

fn setup_view(app: &AppRc) -> String {
    app.borrow().ui().global::<SetupState>().get_view().to_string()
}

fn input_tests(app: &AppRc, on: bool) -> usize {
    count(app, |m| matches!(m, UiMessage::Setup { request: SetupRequest::InputTest { on: o }, .. } if *o == on))
}

/// Home inside the setup wizard opens its list of steps with the first item
/// focused (React's onHome), tells the daemon nothing and keeps the wizard
/// open; Home on the list only moves the focus back to its first item; Back
/// returns to the step.
fn setup_home_opens_the_step_list() {
    let replies = Replies::default();
    let app = offline(&replies);
    app.borrow_mut().show_view("setup", "weather");
    common::settle();
    assert_eq!(setup_view(&app), "weather");
    let homes = count(&app, |m| matches!(m, UiMessage::Home));
    press(&app, Key::Home);
    assert_eq!(app.borrow().current_screen(), "setup", "Home keeps the wizard open");
    assert_eq!(setup_view(&app), "overview");
    assert_eq!(focused(&app), "overview-continue");
    assert_eq!(focused(&app), first_item(&app));
    one_focus(&app, "on the list of steps");
    press(&app, Key::DownArrow);
    press(&app, Key::DownArrow);
    assert_ne!(focused(&app), "overview-continue");
    press(&app, Key::Home);
    assert_eq!(setup_view(&app), "overview", "Home on the list stays on it");
    assert_eq!(focused(&app), "overview-continue");
    assert_eq!(count(&app, |m| matches!(m, UiMessage::Home)), homes, "the daemon hears no `home`");
    press(&app, Key::Escape);
    assert_eq!(setup_view(&app), "weather", "Back goes to the step");
    one_focus(&app, "back on the step");
}

/// While the input test listens, the core captures the keys: OK and Back are
/// not acted on (the daemon records them as raw presses), the test moves on
/// with each raw press, a click still stops it, and Home ends it and opens
/// the list of steps.
fn the_input_test_captures_the_keys() {
    let replies = Replies::default();
    let app = offline(&replies);
    app.borrow_mut().show_view("setup", "input");
    common::settle();
    focus(&app, "test-keyboard");
    press(&app, Key::Return);
    let ui = app.borrow().ui().clone_strong();
    let state = ui.global::<SetupState>();
    assert!(state.get_testing(), "the test listens");
    assert_eq!(input_tests(&app, true), 1);
    one_focus(&app, "while the test listens");
    let during = focused(&app);
    press(&app, Key::Return);
    press(&app, Key::Escape);
    press(&app, Key::DownArrow);
    assert!(state.get_testing(), "OK and Back do not stop the test");
    assert_eq!(setup_view(&app), "input", "Back does not leave the step");
    assert_eq!(focused(&app), during);
    assert_eq!(state.get_test_count(), "Button 1 of 7");
    let up =
        RawPress { device_id: "keyboard".into(), button: "key:38".into(), action: Some(Action::Up), released: false };
    receive(&app, DaemonMessage::SetupEvent { event: SetupEvent::RawPress { press: up } });
    assert_eq!(state.get_test_count(), "Button 2 of 7", "a raw press moves the test on");

    // A click stops it; the keys act again.
    app.borrow_mut().click("input-stop");
    common::settle();
    assert!(!state.get_testing());
    assert_eq!(input_tests(&app, false), 1);
    assert_eq!(focused(&app), "test-keyboard");
    press(&app, Key::DownArrow);
    assert_ne!(focused(&app), "test-keyboard", "the arrows move again");

    // Home ends a test: the daemon leaves test mode, the list of steps opens.
    focus(&app, "test-keyboard");
    press(&app, Key::Return);
    assert!(state.get_testing());
    press(&app, Key::Home);
    assert_eq!(setup_view(&app), "overview");
    assert_eq!(input_tests(&app, false), 2);
    assert_eq!(focused(&app), "overview-continue");
    press(&app, Key::DownArrow);
    assert_ne!(focused(&app), "overview-continue", "the capture ended with Home");
    one_focus(&app, "after the input test");
}

/// Types `text` key by key, as a real keyboard does.
fn type_text(app: &AppRc, text: &str) {
    for c in text.chars() {
        let press = if c == ' ' { KeyPress::key(Key::Space) } else { KeyPress::text(&c.to_string()) };
        app.borrow_mut().key(&press);
        common::settle();
    }
}

/// Settings' town field, Themes' code box and setup's Jellyfin address:
/// letters, Space and Backspace type into a focused text field, in place
/// (Space and Backspace are not OK and Back); a letter with another item
/// focused types nothing. OK on the address opens the on-screen keyboard.
fn text_fields_take_typing() {
    let replies = Replies::default();
    let app = offline(&replies);
    app.borrow_mut().show_view("settings", "general");
    common::settle();
    let ui = app.borrow().ui().clone_strong();
    focus(&app, "general-weather-find");
    type_text(&app, "x");
    assert_eq!(ui.global::<SettingsState>().get_town(), "", "no field focused, nothing typed");
    focus(&app, "general-weather-name");
    type_text(&app, "New Yorx");
    press(&app, Key::Backspace);
    type_text(&app, "k");
    assert_eq!(ui.global::<SettingsState>().get_town(), "New York");
    assert_eq!(app.borrow().current_screen(), "settings", "Backspace did not go back");
    assert_eq!(focused(&app), "general-weather-name", "Space did not choose");

    app.borrow_mut().show_view("themes", "share");
    common::settle();
    focus(&app, "themes-code-input");
    type_text(&app, "TVL1-ab");
    press(&app, Key::Backspace);
    assert_eq!(ui.global::<ThemesState>().get_pasted(), "TVL1-a");
    assert_eq!(app.borrow().current_screen(), "themes");
    one_focus(&app, "in the theme code box");

    // Setup's Jellyfin address: the on-screen keyboard and a real one.
    app.borrow_mut().show_view("setup", "apps");
    common::settle();
    app.borrow_mut().click("app-jellyfin");
    common::settle();
    app.borrow_mut().click("apps-next");
    common::settle();
    assert_eq!(app.borrow().ui().global::<SetupState>().get_view(), "signIn");
    focus(&app, "jellyfin-type");
    press(&app, Key::Return);
    assert!(app.borrow().keyboard_open(), "OK opens the core's on-screen keyboard");
    type_text(&app, "192.168.1.20:8096x");
    press(&app, Key::Backspace);
    assert_eq!(app.borrow().keyboard_text(), "192.168.1.20:8096", "Backspace deletes in the keyboard");
    app.borrow_mut().action(Action::Back);
    common::settle();
    assert!(!app.borrow().keyboard_open());
    assert_eq!(focused(&app), "jellyfin-typed", "Back returns to the address field");
    assert!(has_label(&app, "Server address: 192.168.1.20:8096"), "the field keeps the address");
    type_text(&app, "0");
    press(&app, Key::Backspace);
    press(&app, Key::Backspace);
    assert!(has_label(&app, "Server address: 192.168.1.20:809"), "Backspace in the field deletes");
    assert_eq!(focused(&app), "jellyfin-typed");
    one_focus(&app, "in the address field");
}

/// One row and the Dock draw the launcher's notice
/// themselves (above the first dock): the core's overlay stays hidden, so the
/// notice shows once.
fn home_screens_draw_the_notice_once() {
    let replies = Replies::default();
    let app = offline(&replies);
    let ui = app.borrow().ui().clone_strong();
    for shell in ["one-row", "dock", "no-dock", "app-grid"] {
        app.borrow_mut().set_home(shell);
        common::settle();
        receive(&app, DaemonMessage::Notice { message: "YouTube did not open.".into() });
        assert_eq!(notice(&app), "YouTube did not open.");
        assert!(ui.global::<Nav>().get_notice_in_screen(), "{shell} draws the notice itself");
        one_focus(&app, &format!("with a notice on {shell}"));
    }
    app.borrow_mut().set_home(tenfoot_ui::screens::DEFAULT_HOME);
    common::settle();
}

/// A letter on a real keyboard is not an action: the core does not use it
/// (Slint may pass it on) and the focus stays.
fn letters_are_text_not_actions() {
    let replies = Replies::default();
    let app = offline(&replies);
    focus(&app, "tile-0-1");
    let used = app.borrow_mut().key(&KeyPress::text("j"));
    common::settle();
    assert!(!used);
    assert_eq!(focused(&app), "tile-0-1");
    assert!(sent(&app).iter().all(|m| !matches!(m, UiMessage::Launch { .. })));
}

/// A screen taller than the window (Settings, General, at 1.5× text): the
/// items below the fold are listed, Down reaches the last one, and every
/// focused item is scrolled onto the screen.
fn items_below_the_fold_are_reachable() {
    let replies = Replies::default();
    let app = offline(&replies);
    app.borrow_mut().set_display(common::display(false, 1.5));
    app.borrow_mut().show_view("settings", "general");
    common::settle();
    app.borrow_mut().refresh_focus(false);
    let height = common::SIZE.1 as f32;
    let items = app.borrow().items();
    assert!(
        items.iter().any(|i| i.rect.y > height),
        "the test needs a screen taller than the window: {:?}",
        items.iter().map(|i| i.rect.y).collect::<Vec<_>>()
    );
    // The lowest row on the page (Down lands on one of its items, not
    // necessarily the rightmost).
    let bottom = items.iter().map(|i| i.rect.y).fold(f32::MIN, f32::max);
    let last_row: Vec<String> =
        items.iter().filter(|i| (i.rect.y - bottom).abs() < 1.0).map(|i| i.id.clone()).collect();
    for step in 0..items.len() * 2 {
        let a = app.borrow();
        let id = a.focused().unwrap_or_default();
        let item = a.items().into_iter().find(|i| i.id == id).expect("the focused item is listed");
        let (_, cy) = item.rect.center();
        assert!((0.0..=height).contains(&cy), "{id} is off screen after {step} presses of Down");
        drop(a);
        if last_row.contains(&id) {
            break;
        }
        press(&app, Key::DownArrow);
        app.borrow_mut().refresh_focus(false);
    }
    assert!(
        last_row.contains(&focused(&app)),
        "Down reaches the bottom row {last_row:?}, stopped at {}",
        focused(&app)
    );
    one_focus(&app, "at the bottom of a tall screen");
    app.borrow_mut().set_display(common::display(false, 1.0));
}

/// `running {appIds}` marks the tile ("still open"), and the mark goes again.
fn a_running_app_is_marked() {
    let replies = Replies::default();
    let app = offline(&replies);
    focus(&app, "tile-0-1");
    receive(&app, DaemonMessage::Running { app_ids: vec!["roku".into()], background: vec![] });
    assert!(has_label(&app, "The Roku Channel, still open"));
    assert!(has_label(&app, "Stremio"), "other tiles are not marked");
    let rows = app.borrow().ui().global::<HomeData>().get_rows();
    let marked = rows
        .iter()
        .flat_map(|r| r.tiles.iter().collect::<Vec<_>>())
        .filter(|t| t.running)
        .map(|t| t.id.to_string())
        .collect::<Vec<_>>();
    assert_eq!(marked, ["roku"]);
    assert_eq!(focused(&app), "tile-0-1", "the focus stays");
    one_focus(&app, "with a running app");
    receive(&app, DaemonMessage::Running { app_ids: vec![], background: vec![] });
    assert!(has_label(&app, "The Roku Channel"));
    assert!(!has_label(&app, "The Roku Channel, still open"));
}

/// The on-screen Home button carries no focus colour (only the focused item may).
fn the_pointer_home_button_is_not_yellow() {
    let replies = Replies::default();
    let app = offline(&replies);
    app.borrow_mut().show_view("settings", "code");
    common::settle();
    let ui = app.borrow().ui().clone_strong();
    ui.window().dispatch_event(WindowEvent::PointerMoved { position: LogicalPosition::new(4.0, 4.0) });
    common::settle();
    let button = ElementHandle::find_by_accessible_label(&ui, "Home").next().expect("the Home button shows");
    let (p, s) = (button.absolute_position(), button.size());
    let focus_colour = color_of(ui.global::<Tokens>().get_color_focus());
    let f = frame(&app);
    let width = f.pixels.width() as usize;
    let mut yellow = 0;
    for y in p.y as usize..(p.y + s.height) as usize {
        for x in p.x as usize..(p.x + s.width) as usize {
            if f.pixels.as_slice().get(y * width + x) == Some(&focus_colour) {
                yellow += 1;
            }
        }
    }
    assert_eq!(yellow, 0, "the on-screen Home button has {yellow} pixels in the focus color");
}

/// `Nav.notice-in-screen` (a screen drawing notices itself) stays while that
/// screen is on top, even through Home, and is cleared when another screen
/// comes up (whose `init` sets it again if it wants to).
fn a_screens_own_notice_holds_only_while_it_is_on_top() {
    let replies = Replies::default();
    let app = offline(&replies);
    let ui = app.borrow().ui().clone_strong();
    ui.global::<Nav>().set_notice_in_screen(true);
    press(&app, Key::Home);
    assert!(ui.global::<Nav>().get_notice_in_screen(), "Home on the home screen keeps it");
    app.borrow_mut().show_view("settings", "code");
    common::settle();
    assert!(!ui.global::<Nav>().get_notice_in_screen(), "another screen starts without it");
}

// ----- The real daemon next to the window -----

/// The daemon's half: its handlers, its fake desktop, its clock and what it sent.
struct Joined {
    daemon: RefCell<Daemon<FakeDesktop>>,
    out: Receiver<DaemonMessage>,
    heard: RefCell<Vec<DaemonMessage>>,
    inbox: Inbox,
    now: Cell<Millis>,
    root: PathBuf,
}

impl Joined {
    /// Moves every message the daemon sent to the window's inbox.
    fn deliver(&self) {
        for message in self.out.try_iter() {
            self.heard.borrow_mut().push(message.clone());
            self.inbox.borrow_mut().push_back(message);
        }
    }
}

impl Drop for Joined {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

/// The window's link: every message goes straight into the daemon's handler.
struct Bridge {
    joined: Rc<Joined>,
    sent: Vec<UiMessage>,
    heartbeat: bool,
}

impl DaemonLink for Bridge {
    fn send(&mut self, message: &UiMessage) {
        self.sent.push(message.clone());
        let now = self.joined.now.get();
        self.joined.daemon.borrow_mut().handle(Incoming::Ui(message.clone()), now);
        self.joined.deliver();
    }

    fn set_heartbeat(&mut self, on: bool) {
        self.heartbeat = on;
    }

    fn heartbeat(&self) -> bool {
        self.heartbeat
    }

    fn sent(&self) -> Vec<UiMessage> {
        self.sent.clone()
    }
}

fn program(id: &str, name: &str) -> AppEntry {
    AppEntry {
        schema: 1,
        id: id.into(),
        name: name.into(),
        launch: Launch::Program { command: format!("{id}.exe"), args: vec![], working_dir: None },
        icon: Default::default(),
        tile: Default::default(),
        fullscreen: FullscreenMode::Auto,
        keep_open: false,
        start_hidden: false,
    }
}

const UI_WIN: u64 = 1;

fn joined_app() -> (AppRc, Rc<Joined>) {
    let root = std::env::temp_dir().join(format!("tenfoot-behaviour-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let paths = ConfigPaths::new(&root);
    paths.save_app(&program("stremio", "Stremio")).expect("an app file");
    write_json(&paths.rows_file(), &RowsFile::single_row(vec!["stremio".into()])).expect("rows.json");
    let config = Config { active_shell: "one-row".into(), ..Config::default() };
    paths.save_config(&config).expect("config.json");

    let opts = DaemonOptions {
        paths,
        profiles_root: root.join("profiles"),
        ui: UiCommand { program: "tenfoot.exe".into(), args: vec![] },
        browsers: Default::default(),
        too_old: Vec::new(),
        echo_log: false,
    };
    let (tx, out) = channel();
    let mut daemon = Daemon::new(FakeDesktop::new(), opts, tx, Box::new(NoSession), 0);
    // The UI process (started by the daemon on its fake desktop) draws its window.
    let pid = *daemon.desktop().pids(UI_KEY).iter().next().expect("the daemon started the UI");
    let monitor = daemon.desktop().monitor;
    daemon.desktop_mut().open(UI_WIN, pid, "tenfoot.exe").rect = monitor;
    daemon.tick(0);

    let inbox: Inbox = Rc::new(RefCell::new(VecDeque::new()));
    let joined = Rc::new(Joined {
        daemon: RefCell::new(daemon),
        out,
        heard: RefCell::default(),
        inbox: inbox.clone(),
        now: Cell::new(0),
        root: root.clone(),
    });
    // What the daemon said before the window was there is not for it.
    joined.out.try_iter().for_each(drop);
    let link = Box::new(Bridge { joined: joined.clone(), sent: Vec::new(), heartbeat: true });
    let ui = AppWindow::new().expect("the window");
    ui.window().set_size(slint::PhysicalSize::new(common::SIZE.0, common::SIZE.1));
    ui.show().expect("shown");
    let options = Options { config_dir: Some(root), ..Options::default() };
    let app = App::new(ui, options, link, inbox);
    app.borrow_mut().start();
    common::settle();
    (app, joined)
}

/// Lets `ms` pass on the daemon's clock (a tick every 500 ms, the heartbeat
/// every 2 s while the UI sends it), delivering what it says to the window.
fn wait(app: &AppRc, joined: &Joined, ms: Millis) {
    let end = joined.now.get() + ms;
    while joined.now.get() < end {
        let now = joined.now.get() + 500;
        joined.now.set(now);
        if now.is_multiple_of(2_000) && app.borrow().heartbeat() {
            joined.daemon.borrow_mut().handle(Incoming::Ui(UiMessage::Heartbeat { frame_ms: 16.0 }), now);
        }
        joined.daemon.borrow_mut().tick(now);
        joined.deliver();
        app.borrow_mut().pump();
        common::settle();
    }
}

fn heard_state(joined: &Joined, want: &SessionState) -> bool {
    joined.heard.borrow().iter().any(|m| matches!(m, DaemonMessage::State { state } if state == want))
}

fn app_pid(joined: &Joined, app: &str) -> u32 {
    joined.daemon.borrow().desktop().spawned.iter().rev().find(|s| s.app == app).map(|s| s.pid).expect("spawned")
}

/// Order by use (owner, 9 December): a row in most-used order shows the most
/// opened tile first, re-sorts only when home starts from its first item
/// (Home), never while the person is at home, and keeps its own order for
/// ties. launches.json is the daemon's; here it is written as the daemon would.
fn most_used_first_and_only_when_home_starts_again() {
    use launcher_core::apps::{LaunchCounts, RowOrder};
    let (app, joined) = joined_app();
    let paths = ConfigPaths::new(&joined.root);
    paths.save_app(&program("roku", "Roku")).expect("an app file");
    let mut rows = RowsFile::single_row(vec!["stremio".into(), "roku".into()]);
    rows.rows[0].order = RowOrder::MostUsed;
    write_json(&paths.rows_file(), &rows).expect("rows.json");
    let counts = |pairs: &[(&str, u64)]| {
        let mut c = LaunchCounts::default();
        for (id, n) in pairs {
            for _ in 0..*n {
                c.add(id);
            }
        }
        write_json(&paths.launches_file(), &c).expect("launches.json");
    };
    let first_row = || -> Vec<String> {
        let rows = app.borrow().ui().global::<HomeData>().get_rows();
        let row = rows.row_data(0).expect("a row");
        row.tiles.iter().map(|t| t.id.to_string()).filter(|id| id != "settings").collect()
    };
    counts(&[("roku", 3)]);
    receive(&app, DaemonMessage::ConfigChanged { what: launcher_core::protocol::ConfigFile::Rows });
    assert_eq!(first_row(), ["roku", "stremio"], "the most opened first");

    counts(&[("roku", 3), ("stremio", 5)]);
    focus(&app, "tile-0-0");
    press(&app, Key::RightArrow);
    assert_eq!(first_row(), ["roku", "stremio"], "nothing moves while the person is at home");
    // Another file change (a rename in the tile menu) reloads the rows, but a
    // most-used row keeps its order until home starts again (like Recently used).
    receive(&app, DaemonMessage::ConfigChanged { what: launcher_core::protocol::ConfigFile::Rows });
    assert_eq!(first_row(), ["roku", "stremio"], "a reload of the rows leaves the order alone");
    assert_eq!(focused(&app), "tile-0-1", "the focus stays where it was");
    press(&app, Key::Home);
    assert_eq!(first_row(), ["stremio", "roku"], "re-sorted when home starts again");
    assert_eq!(focused(&app), first_item(&app));

    // A tile added while at home goes at the end; the others keep their places.
    paths.save_app(&program("news", "News")).expect("an app file");
    rows.rows[0].apps.push("news".into());
    write_json(&paths.rows_file(), &rows).expect("rows.json");
    counts(&[("roku", 9), ("stremio", 5), ("news", 7)]);
    focus(&app, "tile-0-1");
    receive(&app, DaemonMessage::ConfigChanged { what: launcher_core::protocol::ConfigFile::Rows });
    assert_eq!(first_row(), ["stremio", "roku", "news"], "a new tile is added at the end");
    press(&app, Key::Home);
    assert_eq!(first_row(), ["roku", "news", "stremio"], "and sorted when home starts again");

    counts(&[("roku", 2), ("stremio", 2)]);
    press(&app, Key::Home);
    assert_eq!(first_row(), ["stremio", "roku", "news"], "a tie keeps the row's own order");
    let _ = std::fs::remove_dir_all(&joined.root);
}

/// The automatic Recently used row (rows.json `recentlyUsed`, launches.json
/// `recent`): first at home, newest first, at most 8; it re-sorts only when
/// home starts again, like most used.
fn recently_used_first_and_only_when_home_starts_again() {
    use launcher_core::apps::LaunchCounts;
    let (app, joined) = joined_app();
    let paths = ConfigPaths::new(&joined.root);
    paths.save_app(&program("roku", "Roku")).expect("an app file");
    let mut rows = RowsFile::single_row(vec!["stremio".into(), "roku".into()]);
    write_json(&paths.rows_file(), &rows).expect("rows.json");
    let opened = |ids: &[&str]| {
        let mut c = LaunchCounts::default();
        for id in ids {
            c.add(id);
        }
        write_json(&paths.launches_file(), &c).expect("launches.json");
    };
    let row = |at: usize| -> (String, Vec<String>) {
        let rows = app.borrow().ui().global::<HomeData>().get_rows();
        let row = rows.row_data(at).expect("a row");
        (row.title.to_string(), row.tiles.iter().map(|t| t.id.to_string()).filter(|id| id != "settings").collect())
    };
    opened(&["stremio", "roku"]);
    receive(&app, DaemonMessage::ConfigChanged { what: ConfigFile::Rows });
    assert_eq!(row(0).0, "Watch", "off by default: no Recently used row");

    rows.recently_used = true;
    write_json(&paths.rows_file(), &rows).expect("rows.json");
    receive(&app, DaemonMessage::ConfigChanged { what: ConfigFile::Rows });
    assert_eq!(row(0), ("Recently used".to_string(), vec!["roku".to_string(), "stremio".to_string()]), "newest first");
    assert_eq!(row(1), ("Watch".to_string(), vec!["stremio".to_string(), "roku".to_string()]), "the rows follow");

    opened(&["roku", "stremio"]);
    focus(&app, "tile-0-1");
    press(&app, Key::RightArrow);
    assert_eq!(row(0).1, ["roku", "stremio"], "nothing moves while the person is at home");
    // Another file change (a rename in the tile menu) reloads the rows, but
    // Recently used keeps its order until home starts again.
    receive(&app, DaemonMessage::ConfigChanged { what: ConfigFile::Rows });
    assert_eq!(row(0).1, ["roku", "stremio"], "a reload of the rows leaves Recently used alone");
    press(&app, Key::Home);
    assert_eq!(row(0).1, ["stremio", "roku"], "re-sorted when home starts again");
    assert_eq!(focused(&app), first_item(&app));

    let many: Vec<String> = (0..10).map(|i| format!("app-{i}")).collect();
    for id in &many {
        paths.save_app(&program(id, id)).expect("an app file");
    }
    rows.rows[0].apps.extend(many.iter().cloned());
    write_json(&paths.rows_file(), &rows).expect("rows.json");
    opened(&many.iter().map(String::as_str).collect::<Vec<_>>());
    press(&app, Key::Home);
    assert_eq!(row(0).1.len(), 8, "the last 8 apps opened");
    assert_eq!(row(0).1[0], "app-9");
    let _ = std::fs::remove_dir_all(&joined.root);
}

fn joined_add_launch_and_return() {
    let (app, joined) = joined_app();
    let paths = ConfigPaths::new(&joined.root);
    assert!(heard_state(&joined, &SessionState::Home), "the daemon went home when the UI said ready");
    assert!(has_label(&app, "Stremio"), "the tile from rows.json is on screen");
    assert!(!has_label(&app, "News"));
    one_focus(&app, "at the start (joined)");

    // Add an app: the UI sends saveApp ...
    app.borrow_mut().send(UiMessage::SaveApp { app: Box::new(program("news", "News")) });
    common::settle();
    // ... the daemon writes the app file and its place in rows.json ...
    assert!(paths.app_file("news").is_file(), "apps/news.json is written");
    let rows: RowsFile = read_json(&paths.rows_file()).expect("rows.json reads").expect("rows.json");
    assert_eq!(rows.rows[0].apps, ["stremio", "news"]);
    // ... says configChanged ...
    assert!(joined.heard.borrow().contains(&DaemonMessage::ConfigChanged { what: ConfigFile::Apps }));
    // ... and the UI reads the rows again: the tile is in its rows and on screen.
    let in_rows = app
        .borrow()
        .ui()
        .global::<HomeData>()
        .get_rows()
        .iter()
        .any(|r| r.tiles.iter().any(|t| t.id == "news" && t.name == "News"));
    assert!(in_rows, "the new tile is in the UI's rows");
    assert!(has_label(&app, "News"), "the new tile is on screen");
    assert!(app.borrow().items().iter().any(|i| i.id == "tile-0-1"), "the new tile can take the focus");
    one_focus(&app, "after adding an app (joined)");

    // Launch it: Opening ..., the app's window appears, the UI hides.
    focus(&app, "tile-0-1");
    press(&app, Key::Return);
    assert!(sent(&app).contains(&UiMessage::Launch { app_id: "news".into() }));
    assert!(heard_state(&joined, &SessionState::Launching { app_id: "news".into() }));
    assert_eq!(opening(&app), "News");
    assert_opening_frame(&app, "while News starts (joined)");
    let pid = app_pid(&joined, "news");
    joined.daemon.borrow_mut().desktop_mut().open_sized(50, pid, "news.exe", 1920, 1080);
    wait(&app, &joined, 1_000);
    assert!(heard_state(&joined, &SessionState::App { app_ids: vec!["news".into()] }));
    assert!(!app.borrow().visible() && !app.borrow().heartbeat(), "hidden and quiet while News is in front");

    // It ends by itself: home comes back with its tile focused.
    joined.daemon.borrow_mut().desktop_mut().end_tree("news", 0);
    wait(&app, &joined, 1_500);
    assert!(
        joined.heard.borrow().iter().any(|m| matches!(m, DaemonMessage::AppExited { app_id, .. } if app_id == "news"))
    );
    assert!(app.borrow().visible() && app.borrow().heartbeat());
    assert_eq!(opening(&app), "");
    assert_eq!(focused(&app), "tile-0-1", "the tile that was opened has the focus");
    assert_home_frame(&app, "back from News (joined)");
    one_focus(&app, "back from News (joined)");

    // Launch Stremio and press Home inside it (the remote's Home goes to the daemon).
    let first = first_item(&app);
    focus(&app, "tile-0-0");
    press(&app, Key::Return);
    let pid = app_pid(&joined, "stremio");
    joined.daemon.borrow_mut().desktop_mut().open_sized(51, pid, "stremio.exe", 1920, 1080);
    wait(&app, &joined, 1_000);
    assert!(!app.borrow().visible());
    let now = joined.now.get();
    joined.daemon.borrow_mut().handle(Incoming::Input(Action::Home), now);
    joined.deliver();
    app.borrow_mut().pump();
    common::settle();
    assert!(heard_state(&joined, &SessionState::Returning));
    assert!(app.borrow().visible(), "home shows as soon as the daemon is on its way back");
    // The fake app does not close by itself: the daemon ends it and goes home.
    wait(&app, &joined, FORCE_HOME_AFTER + 1_000);
    let last_state = joined.heard.borrow().iter().rev().find_map(|m| match m {
        DaemonMessage::State { state } => Some(state.clone()),
        _ => None,
    });
    assert_eq!(last_state, Some(SessionState::Home));
    assert_eq!(focused(&app), first, "Home inside an app lands on the app just used, the first here");
    one_focus(&app, "after Home inside Stremio (joined)");
}

/// A list screen's header stays put while its rows scroll (audit of 20
/// December): from the last row back to the first, the page scrolls back up
/// so the first row and its ring are on screen; on Back, in the fixed header,
/// the rows show from the top.
#[test]
fn a_scrolled_page_comes_back_up_and_its_header_stays() {
    common::init();
    let app = common::app();
    let rings = |app: &AppRc| ElementHandle::find_by_element_id(app.borrow().ui(), "FocusRing::ring").count();
    let scroll = |app: &AppRc| app.borrow().ui().global::<tenfoot_ui::Focus>().get_scroll_y();
    for (screen, view, back, first) in [
        ("themes", "", "themes-back", "themes-shell-one-row"),
        ("settings", "general", "settings-back", "general-autolaunch"),
    ] {
        common::show(&app, screen, view, common::display(false, 1.0));
        // The lowest row of the page (not the Settings rail beside it).
        let items = app.borrow().items();
        let rows = items.into_iter().filter(|i| i.id != back && !i.id.starts_with("settings-"));
        let last = rows.max_by(|a, b| a.rect.y.total_cmp(&b.rect.y)).expect("rows").id;
        assert!(common::focus(&app, &last), "{screen}: {last}");
        assert!(scroll(&app) > 0.0, "{screen}: the last row scrolls the page");
        assert!(common::focus(&app, first), "{screen}: {first}");
        assert_eq!(rings(&app), 1, "{screen}: one ring on {first}");
        let y = app.borrow().items().into_iter().find(|i| i.id == first).expect("the first row").rect.y;
        assert!(y >= 0.0, "{screen}: {first} is back on screen ({y})");
        if screen == "settings" {
            assert!(common::focus(&app, &last));
            assert!(common::focus(&app, back), "{screen}: Back");
            assert!(scroll(&app) < 1.0, "{screen}: on Back, in the fixed header, the rows show from the top");
            assert_eq!(rings(&app), 1, "{screen}: one ring on Back");
            assert!(common::focus(&app, first), "{screen}: {first} again from Back");
        }
    }
}
