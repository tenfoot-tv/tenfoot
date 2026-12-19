//! The UI settings the daemon stores (`uiSettings`): the on-screen keyboard
//! choice and the home-screen widgets, driven like the remote (the core's own
//! actions) and a real keyboard (`App::key`), on the offline link, which
//! answers as the daemon does.
//!
//! - The keyboard choice in the setup wizard (Look step) and in Settings: all
//!   three values, each sent to the daemon and shown as chosen; turned back on
//!   from "off" with remote keys only, a few presses from the top of Settings.
//! - What each value does on a text field: the Tenfoot keyboard opens; "off"
//!   types in place with a hint on how to turn a keyboard back on; "system"
//!   asks the daemon for the Windows keyboard (`systemKeyboard`) and types in
//!   place; a real keyboard types into a focused field with any value.
//! - Widgets: on, off and moved in Settings, sent to the daemon and drawn in
//!   the home screen's slots; the defaults are the home screens of before.
//! - "Show what's playing": off by default, turned on and off in the widgets
//!   view; the daemon's `nowPlaying` then shows the card on the Living Room
//!   and One row homes (and Lavender's banner), whose buttons send `media`.
//!
//! Input is driven from inside the program; nothing reaches the desktop, and
//! the Windows keyboard is never shown (the offline link only records it).
//!
//!   cargo test -p tenfoot-ui --test ui_settings

mod common;

use launcher_core::config::{OnScreenKeyboard, WidgetPlacement};
use launcher_core::protocol::{Action, DaemonMessage, MediaRequest, NowPlaying, UiMessage};
use slint::ComponentHandle;
use slint::platform::Key;
use tenfoot_ui::app::AppRc;
use tenfoot_ui::core::input::KeyPress;
use tenfoot_ui::core::keyboard::{self, KeyAct};
use tenfoot_ui::{Keyboard, LivingRoomState, OneRowState, SettingsState, SetupState, ThemesState};

#[test]
fn ui_settings() {
    common::init();
    keyboard_choice_in_settings();
    keyboard_choice_in_setup();
    each_choice_on_a_text_field();
    off_and_a_real_keyboard();
    back_on_with_the_remote_only();
    widget_defaults_are_the_old_home_screens();
    widgets_on_off_and_moved();
    now_playing_switch_and_card();
    close_tenfoot_from_general();
    shared_pc_or_tv_box_and_go_to_the_desktop();
    the_weather_widget_leads_to_the_town();
    a_ready_update_is_told_once();
    an_older_install_is_told_about_the_screen_mode_once();
    setup_offers_brave_beside_edge();
    whats_new_in_updates();
    setup_asks_about_the_daily_update_check();
    a_failed_town_search_says_why();
}

// ----- Helpers -----

/// Lets `ms` of mock time pass, a second at a time (timers fire once per step).
fn wait(ms: u64) {
    for _ in 0..ms / 1_000 {
        i_slint_backend_testing::mock_elapsed_time(std::time::Duration::from_millis(1_000));
        slint::platform::update_timers_and_animations();
    }
}

fn act(app: &AppRc, action: Action) {
    app.borrow_mut().action(action);
    common::settle();
}

fn press(app: &AppRc, key: Key) {
    app.borrow_mut().key(&KeyPress::key(key));
    common::settle();
}

fn type_text(app: &AppRc, text: &str) {
    for c in text.chars() {
        let press = if c == ' ' { KeyPress::key(Key::Space) } else { KeyPress::text(&c.to_string()) };
        app.borrow_mut().key(&press);
        common::settle();
    }
}

fn focus(app: &AppRc, id: &str) {
    assert!(common::focus(app, id), "{id} can take the focus");
    common::settle();
}

fn focused(app: &AppRc) -> String {
    app.borrow().focused().unwrap_or_default()
}

/// Chooses an item as the remote does: focus, then OK.
fn choose(app: &AppRc, id: &str) {
    focus(app, id);
    act(app, Action::Ok);
}

fn sent(app: &AppRc) -> Vec<UiMessage> {
    app.borrow().sent()
}

fn sent_keyboard(app: &AppRc) -> Vec<OnScreenKeyboard> {
    sent(app)
        .into_iter()
        .filter_map(|m| match m {
            UiMessage::UiSettings { on_screen_keyboard, .. } => on_screen_keyboard,
            _ => None,
        })
        .collect()
}

fn system_keyboard(app: &AppRc) -> Vec<bool> {
    sent(app)
        .into_iter()
        .filter_map(|m| match m {
            UiMessage::SystemKeyboard { show } => Some(show),
            _ => None,
        })
        .collect()
}

/// Exactly one item focused, the same in Slint and the core.
fn one_focus(app: &AppRc, when: &str) {
    app.borrow_mut().refresh_focus(false);
    let a = app.borrow();
    let focused = a.focused().unwrap_or_else(|| panic!("nothing focused {when}"));
    assert!(a.items().iter().any(|i| i.id == focused), "the focused item {focused} is not on screen {when}");
}

fn set_keyboard_in_settings(app: &AppRc, value: &str) {
    app.borrow_mut().show_view("settings", "list");
    common::settle();
    choose(app, &format!("settings-keyboard-{value}"));
}

fn hint(app: &AppRc) -> String {
    app.borrow().ui().global::<Keyboard>().get_typing_hint().to_string()
}

/// With `TENFOOT_UI_SETTINGS_SHOTS` set, saves the window as
/// `shots/slint/ui-settings-<name>.png` (the typing bar is not a view of its own).
fn shot(app: &AppRc, name: &str) {
    if std::env::var_os("TENFOOT_UI_SETTINGS_SHOTS").is_none() {
        return;
    }
    let out = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../shots/slint");
    std::fs::create_dir_all(&out).expect("shots/slint");
    let buf = app.borrow().ui().window().take_snapshot().expect("a snapshot");
    let file = std::fs::File::create(out.join(format!("ui-settings-{name}.png"))).expect("the picture");
    let mut enc = png::Encoder::new(std::io::BufWriter::new(file), buf.width(), buf.height());
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header().and_then(|mut w| w.write_image_data(buf.as_bytes())).expect("the picture is saved");
}

fn has_label(app: &AppRc, label: &str) -> bool {
    i_slint_backend_testing::ElementHandle::find_by_accessible_label(app.borrow().ui(), label).next().is_some()
}

// ----- The keyboard choice -----

fn keyboard_choice_in_settings() {
    let app = common::app();
    let ui = app.borrow().ui().clone_strong();
    for (setting, value, _) in keyboard::CHOICES.iter().rev() {
        set_keyboard_in_settings(&app, value);
        assert_eq!(sent_keyboard(&app).last(), Some(setting), "Settings sends {value}");
        assert_eq!(ui.global::<SettingsState>().get_keyboard(), *value, "{value} shows as chosen");
        assert_eq!(focused(&app), format!("settings-keyboard-{value}"), "the focus stays on the choice");
        one_focus(&app, &format!("after choosing {value}"));
    }
    // The arrows only move between the options: nothing is sent.
    let before = sent_keyboard(&app).len();
    focus(&app, "settings-keyboard-tenfoot");
    act(&app, Action::Right);
    act(&app, Action::Right);
    act(&app, Action::Left);
    assert_eq!(sent_keyboard(&app).len(), before, "moving over the options changes nothing");
}

fn keyboard_choice_in_setup() {
    let app = common::app();
    let ui = app.borrow().ui().clone_strong();
    app.borrow_mut().show_view("setup", "look");
    common::settle();
    assert_eq!(ui.global::<SetupState>().get_view(), "look");
    assert_eq!(ui.global::<SetupState>().get_keyboard(), "tenfoot", "Tenfoot keyboard by default");
    for (setting, value, _) in keyboard::CHOICES.iter().rev() {
        choose(&app, &format!("keyboard-{value}"));
        assert_eq!(sent_keyboard(&app).last(), Some(setting), "the wizard sends {value}");
        assert_eq!(ui.global::<SetupState>().get_keyboard(), *value, "{value} shows as chosen");
        one_focus(&app, &format!("after choosing {value} in setup"));
    }
    // The remote reaches it from the top of the step with Down only.
    focus(&app, "look-living-room");
    let mut presses = 0;
    while !focused(&app).starts_with("keyboard-") && presses < 12 {
        act(&app, Action::Down);
        presses += 1;
    }
    assert!(focused(&app).starts_with("keyboard-"), "Down reaches the keyboard choice (at {})", focused(&app));
    // The actions stand at the bottom right with Next first: one more Down is Next.
    act(&app, Action::Down);
    assert_eq!(focused(&app), "look-next", "Down from the step's last choice is Next");
}

fn each_choice_on_a_text_field() {
    let app = common::app();
    let ui = app.borrow().ui().clone_strong();

    // Tenfoot: OK on the town field opens the on-screen keyboard.
    set_keyboard_in_settings(&app, "tenfoot");
    app.borrow_mut().show_view("settings", "general");
    common::settle();
    choose(&app, "general-weather-name");
    assert!(app.borrow().keyboard_open(), "the Tenfoot keyboard opens");
    assert!(app.borrow().typing().is_none());
    act(&app, Action::Back);
    assert!(!app.borrow().keyboard_open());
    assert_eq!(focused(&app), "general-weather-name", "Back returns to the field");

    // Off: OK types in place; the bar says how to turn a keyboard back on.
    set_keyboard_in_settings(&app, "off");
    app.borrow_mut().show_view("settings", "general");
    common::settle();
    choose(&app, "general-weather-name");
    assert!(!app.borrow().keyboard_open(), "no on-screen keyboard with off");
    assert!(app.borrow().typing().is_some(), "the field takes typing");
    assert!(ui.global::<Keyboard>().get_typing(), "the typing bar shows");
    assert_eq!(hint(&app), keyboard::OFF_HINT);
    assert!(hint(&app).contains("Settings, On-screen keyboard"), "the hint says where to turn it on");
    type_text(&app, "Bern");
    assert_eq!(ui.global::<SettingsState>().get_town(), "Bern");
    shot(&app, "typing-off-1x");
    app.borrow_mut().set_display(common::display(true, 1.5));
    common::settle();
    shot(&app, "typing-off-lite-1.5x");
    app.borrow_mut().set_display(common::display(false, 1.0));
    common::settle();
    press(&app, Key::Return);
    assert!(app.borrow().typing().is_none(), "Enter ends typing");
    assert!(!ui.global::<Keyboard>().get_typing());
    assert!(system_keyboard(&app).is_empty(), "off never asks for the Windows keyboard");
    one_focus(&app, "after typing in place");

    // System: the daemon is asked to show the Windows keyboard, then to hide it.
    set_keyboard_in_settings(&app, "system");
    app.borrow_mut().show_view("settings", "general");
    common::settle();
    choose(&app, "general-weather-name");
    assert_eq!(system_keyboard(&app), vec![true], "systemKeyboard {{show: true}} is sent");
    assert!(!app.borrow().keyboard_open());
    assert_eq!(hint(&app), keyboard::SYSTEM_HINT);
    type_text(&app, "x");
    assert_eq!(ui.global::<SettingsState>().get_town(), "x", "General starts with an empty town");
    act(&app, Action::Back);
    assert_eq!(system_keyboard(&app), vec![true, false], "Back hides it again");
    assert!(app.borrow().typing().is_none());
    assert_eq!(focused(&app), "general-weather-name");

    // The theme code box and the Jellyfin address ask the same way.
    app.borrow_mut().show_view("themes", "share");
    common::settle();
    choose(&app, "themes-code-input");
    assert_eq!(app.borrow().typing().map(|t| t.0), Some("themes-code-input".to_string()));
    act(&app, Action::Back);
    assert_eq!(system_keyboard(&app), vec![true, false, true, false]);
}

fn off_and_a_real_keyboard() {
    let app = common::app();
    let ui = app.borrow().ui().clone_strong();
    set_keyboard_in_settings(&app, "off");

    // A key on a focused field types at once (no OK first); the bar shows
    // the plain hint, since a real keyboard is in use.
    app.borrow_mut().show_view("themes", "share");
    common::settle();
    focus(&app, "themes-code-input");
    type_text(&app, "TVL1-ab");
    press(&app, Key::Backspace);
    assert_eq!(ui.global::<ThemesState>().get_pasted(), "TVL1-a");
    assert_eq!(hint(&app), keyboard::TYPING_HINT);
    assert_eq!(app.borrow().current_screen(), "themes", "Backspace did not go back");
    act(&app, Action::Back);
    assert!(app.borrow().typing().is_none(), "Back stops typing");
    assert_eq!(ui.global::<ThemesState>().get_pasted(), "TVL1-a", "and keeps the text");
    assert_eq!(app.borrow().current_screen(), "themes", "the first Back only stops typing");

    // A key on any other item types nothing.
    focus(&app, "themes-paste");
    type_text(&app, "q");
    assert!(app.borrow().typing().is_none());

    // Setup's Jellyfin address, with no on-screen keyboard.
    app.borrow_mut().show_view("setup", "apps");
    common::settle();
    app.borrow_mut().click("app-jellyfin");
    common::settle();
    app.borrow_mut().click("apps-next");
    common::settle();
    assert_eq!(ui.global::<SetupState>().get_view(), "signIn");
    choose(&app, "jellyfin-type");
    assert_eq!(focused(&app), "jellyfin-typed", "the address field takes the focus");
    assert!(!app.borrow().keyboard_open());
    assert_eq!(hint(&app), keyboard::OFF_HINT);
    type_text(&app, "192.168.1.20:8096");
    let label = "Server address: 192.168.1.20:8096";
    assert!(has_label(&app, label), "the field shows the address");
    shot(&app, "jellyfin-typing-off-1x");
    one_focus(&app, "typing the address");
    act(&app, Action::Back);
    assert!(app.borrow().typing().is_none());
    assert!(has_label(&app, label), "Back keeps the address");
}

fn back_on_with_the_remote_only() {
    let app = common::app();
    let ui = app.borrow().ui().clone_strong();
    set_keyboard_in_settings(&app, "off");
    // From the top of Settings: Down to the row, Left to Tenfoot, OK.
    app.borrow_mut().show_view("settings", "list");
    common::settle();
    let first = app.borrow().items().iter().find(|i| i.id != "settings-back").map(|i| i.id.clone()).unwrap();
    focus(&app, &first);
    let mut presses = 0;
    while !focused(&app).starts_with("settings-keyboard-") && presses < 6 {
        act(&app, Action::Down);
        presses += 1;
    }
    while focused(&app) != "settings-keyboard-tenfoot" && presses < 10 {
        act(&app, if ui.global::<tenfoot_ui::Tokens>().get_large_text() { Action::Up } else { Action::Left });
        presses += 1;
    }
    act(&app, Action::Ok);
    presses += 1;
    assert!(presses <= 6, "{presses} presses from the top of Settings");
    assert_eq!(sent_keyboard(&app).last(), Some(&OnScreenKeyboard::Tenfoot));
    app.borrow_mut().show_view("settings", "general");
    common::settle();
    choose(&app, "general-weather-name");
    assert!(app.borrow().keyboard_open(), "the Tenfoot keyboard is back");
    // Done on the keyboard, with the remote.
    let done = app.borrow().keyboard().keys().into_iter().find(|k| k.act == KeyAct::Done).expect("Done").id;
    focus(&app, &done);
    act(&app, Action::Ok);
    assert!(!app.borrow().keyboard_open());
}

// ----- Widgets -----

fn slots(app: &AppRc, shell: &str) -> [String; 4] {
    let ui = app.borrow().ui().clone_strong();
    if shell == "living-room" {
        let s = ui.global::<LivingRoomState>();
        [s.get_slot_main(), s.get_slot_under(), s.get_slot_chips(), s.get_slot_side()].map(|s| s.to_string())
    } else if shell == "one-row" {
        let s = ui.global::<OneRowState>();
        [s.get_slot_main(), s.get_slot_under(), s.get_slot_chips(), s.get_slot_side()].map(|s| s.to_string())
    } else {
        panic!("{shell} has no Living Room slots")
    }
}

const DEFAULTS: [&str; 4] = ["clock", "date", "network", "weather"];

/// Every built-in home shell with the Living Room's widget slots (Lavender
/// has its own four places on its top line).
const HOME_SHELLS: [&str; 2] = ["living-room", "one-row"];

fn widget_defaults_are_the_old_home_screens() {
    let app = common::app();
    for shell in HOME_SHELLS {
        app.borrow_mut().set_home(shell);
        common::settle();
        assert_eq!(slots(&app, shell), DEFAULTS.map(String::from), "{shell} shows what it showed before");
    }
    // The Slint defaults are the same (the frame before the first `show`).
    let ui = app.borrow().ui().clone_strong();
    let lr = ui.global::<LivingRoomState>();
    let defaults = [lr.get_slot_main(), lr.get_slot_under(), lr.get_slot_chips(), lr.get_slot_side()];
    assert_eq!(defaults.map(|s| s.to_string()), DEFAULTS.map(String::from));
}

fn last_widgets(app: &AppRc, shell: &str) -> Vec<WidgetPlacement> {
    sent(app)
        .into_iter()
        .rev()
        .find_map(|m| match m {
            UiMessage::UiSettings { home_widgets: Some(w), .. } => w.get(shell).cloned(),
            _ => None,
        })
        .expect("widgets sent")
}

fn placed(app: &AppRc, shell: &str, widget: &str) -> (String, bool) {
    let p = last_widgets(app, shell).into_iter().find(|p| p.widget == widget).expect("the widget");
    (p.slot, p.on)
}

fn widgets_on_off_and_moved() {
    let app = common::app();
    let ui = app.borrow().ui().clone_strong();
    for shell in HOME_SHELLS {
        app.borrow_mut().set_home(shell);
        common::settle();
        app.borrow_mut().show_view("settings", "widgets");
        common::settle();
        let status = || ui.global::<SettingsState>().get_widgets_status().to_string();

        // Off.
        choose(&app, "widgets-on-clock");
        assert_eq!(placed(&app, shell, "clock"), ("main".into(), false), "{shell}: the clock is off");
        assert_eq!(slots(&app, shell)[0], "", "{shell}: its place is empty");
        assert_eq!(status(), "Clock: off.");
        one_focus(&app, "after turning the clock off");

        // A taken place says so and changes nothing.
        let before = sent(&app).len();
        choose(&app, "widgets-place-weather-under");
        assert_eq!(sent(&app).len(), before, "{shell}: no move to a taken place");
        assert!(status().starts_with("The Date is already in that place"), "{shell}: {}", status());

        // Moved to the free place.
        choose(&app, "widgets-place-weather-main");
        assert_eq!(placed(&app, shell, "weather"), ("main".into(), true));
        assert_eq!(slots(&app, shell), ["weather", "date", "network", ""].map(String::from), "{shell}");

        // On again: the clock takes the first free place.
        choose(&app, "widgets-on-clock");
        assert_eq!(placed(&app, shell, "clock"), ("side".into(), true));
        assert_eq!(slots(&app, shell), ["weather", "date", "network", "clock"].map(String::from), "{shell}");

        // Back to the defaults by hand, so the next shell starts the same.
        choose(&app, "widgets-on-clock");
        choose(&app, "widgets-place-weather-side");
        choose(&app, "widgets-on-clock");
        assert_eq!(slots(&app, shell), DEFAULTS.map(String::from), "{shell}: back as it was");
        one_focus(&app, &format!("after the widgets of {shell}"));
    }
}

// ----- Now playing -----

fn sent_now_playing(app: &AppRc) -> Vec<bool> {
    sent(app)
        .into_iter()
        .filter_map(|m| match m {
            UiMessage::UiSettings { show_now_playing, .. } => show_now_playing,
            _ => None,
        })
        .collect()
}

fn media(app: &AppRc) -> Vec<MediaRequest> {
    sent(app)
        .into_iter()
        .filter_map(|m| match m {
            UiMessage::Media(r) => Some(r),
            _ => None,
        })
        .collect()
}

fn now_playing_switch_and_card() {
    let app = common::app();
    let ui = app.borrow().ui().clone_strong();
    let card = || ui.global::<tenfoot_ui::NowPlaying>();
    let song = NowPlaying {
        title: Some("Stillwater Tides".into()),
        artist: Some("The Harbour Lights".into()),
        playing: true,
        can_play_pause: true,
        can_next: true,
        ..NowPlaying::default()
    };

    // Off by default: what plays is not shown.
    app.borrow_mut().set_home("living-room");
    common::settle();
    app.borrow_mut().receive(DaemonMessage::NowPlaying { session: Some(song.clone()) });
    common::settle();
    assert!(!card().get_shown(), "off by default");

    // On in Settings, Home screen widgets.
    app.borrow_mut().show_view("settings", "widgets");
    common::settle();
    assert!(!ui.global::<SettingsState>().get_show_now_playing());
    choose(&app, "widgets-now-playing");
    assert_eq!(sent_now_playing(&app), vec![true]);
    assert!(ui.global::<SettingsState>().get_show_now_playing(), "the switch shows on");
    one_focus(&app, "after the switch");

    for shell in ["living-room", "one-row"] {
        app.borrow_mut().set_home(shell);
        common::settle();
        app.borrow_mut().show_view(shell, "");
        common::settle();
        assert!(card().get_shown(), "{shell}: the card shows");
        assert_eq!(card().get_title(), "Stillwater Tides");
        assert_eq!(card().get_spoken(), "Stillwater Tides by The Harbour Lights");
        assert!(card().get_playing());
        assert!(!card().get_can_previous(), "only the buttons the app allows");
        assert!(!common::focus(&app, "now-playing-previous"), "{shell}: no Previous button");
        let before = media(&app).len();
        choose(&app, "now-playing-play-pause");
        choose(&app, "now-playing-next");
        assert_eq!(media(&app)[before..], [MediaRequest::PlayPause, MediaRequest::Next], "{shell}");
        // Home from the card goes to the first app, as on every screen.
        act(&app, Action::Home);
        assert!(focused(&app).starts_with("tile-"), "{shell}: Home went to {}", focused(&app));
        // Nothing plays any more: the card goes and the focus stays on screen.
        choose(&app, "now-playing-next");
        app.borrow_mut().receive(DaemonMessage::NowPlaying { session: None });
        common::settle();
        assert!(!card().get_shown(), "{shell}: nothing plays");
        one_focus(&app, &format!("{shell}: after the card went"));
        app.borrow_mut().receive(DaemonMessage::NowPlaying { session: Some(song.clone()) });
        common::settle();
    }

    // Lavender's banner follows the same card.
    app.borrow_mut().set_home("lavender");
    common::settle();
    let lavender = ui.global::<tenfoot_ui::LavenderState>();
    assert!(lavender.get_playing_shown());
    assert_eq!(lavender.get_playing_title(), "Stillwater Tides");
    assert!(lavender.get_playing_progress() < 0.0, "no position: no progress line");
    let before = media(&app).len();
    choose(&app, "lavender-player-pause");
    assert_eq!(media(&app)[before..], [MediaRequest::PlayPause]);

    // The song's position: 1 min into 3 min 20 s, said just now. Playing,
    // the line moves on with the clock.
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as u64;
    let placed =
        NowPlaying { position_ms: Some(60_000), duration_ms: Some(200_000), position_at: Some(now), ..song.clone() };
    app.borrow_mut().receive(DaemonMessage::NowPlaying { session: Some(placed.clone()) });
    common::settle();
    let near = |want: f32, why: &str| {
        let got = lavender.get_playing_progress();
        assert!((got - want).abs() < 0.002, "{why}: {got}, not {want}");
    };
    near(0.3, "where the player said");
    wait(3_000);
    near(0.315, "3 s later");
    // Paused: the line stays where the player left it.
    let paused = NowPlaying { playing: false, position_ms: Some(63_000), ..placed.clone() };
    app.borrow_mut().receive(DaemonMessage::NowPlaying { session: Some(paused) });
    common::settle();
    near(0.315, "paused");
    wait(5_000);
    near(0.315, "still paused");
    // Near the end the line fills and stops there.
    let ending = NowPlaying { position_ms: Some(199_000), position_at: None, ..placed.clone() };
    app.borrow_mut().receive(DaemonMessage::NowPlaying { session: Some(ending) });
    common::settle();
    wait(5_000);
    near(1.0, "the end");
    // The player gives no position any more: no line.
    app.borrow_mut().receive(DaemonMessage::NowPlaying { session: Some(song.clone()) });
    common::settle();
    assert!(lavender.get_playing_progress() < 0.0, "no position: no line");

    // Guide's and Split's lines follow the same position (the owner's designs
    // draw one); Guide also says the times.
    for shell in ["guide", "split"] {
        app.borrow_mut().set_home(shell);
        common::settle();
        app.borrow_mut().show_view(shell, "");
        common::settle();
        let progress = || match shell {
            "guide" => ui.global::<tenfoot_ui::GuideState>().get_progress(),
            _ => ui.global::<tenfoot_ui::SplitState>().get_playing_progress(),
        };
        let near = |want: f32, why: &str| {
            let got = progress();
            assert!((got - want).abs() < 0.002, "{shell}, {why}: {got}, not {want}");
        };
        assert!(progress() < 0.0, "{shell}: no position, no line");
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as u64;
        let placed = NowPlaying {
            position_ms: Some(60_000),
            duration_ms: Some(200_000),
            position_at: Some(now),
            ..song.clone()
        };
        app.borrow_mut().receive(DaemonMessage::NowPlaying { session: Some(placed.clone()) });
        common::settle();
        near(0.3, "where the player said");
        if shell == "guide" {
            let g = ui.global::<tenfoot_ui::GuideState>();
            assert_eq!((g.get_elapsed().as_str(), g.get_length().as_str()), ("1:00", "3:20"));
        }
        wait(3_000);
        near(0.315, "3 s later");
        if shell == "guide" {
            assert_eq!(ui.global::<tenfoot_ui::GuideState>().get_elapsed(), "1:03", "the time moves with the line");
        }
        let paused = NowPlaying { playing: false, position_ms: Some(63_000), ..placed.clone() };
        app.borrow_mut().receive(DaemonMessage::NowPlaying { session: Some(paused) });
        common::settle();
        wait(5_000);
        near(0.315, "paused");
        app.borrow_mut().receive(DaemonMessage::NowPlaying { session: Some(song.clone()) });
        common::settle();
        assert!(progress() < 0.0, "{shell}: no position any more, no line");
    }

    // Off again: the card goes.
    app.borrow_mut().set_home("living-room");
    common::settle();
    app.borrow_mut().show_view("settings", "widgets");
    common::settle();
    choose(&app, "widgets-now-playing");
    assert_eq!(sent_now_playing(&app), vec![true, false]);
    assert!(!card().get_shown(), "off: the card goes");
    one_focus(&app, "after turning it off");
}

// ----- Close Tenfoot (Settings > General) -----

fn close_tenfoot_from_general() {
    let app = common::app();
    app.borrow_mut().show_view("settings", "general");
    common::settle();
    focus(&app, "general-exit");
    assert_eq!(focused(&app), "general-exit", "the Close Tenfoot button is reachable");
    let view = || app.borrow().ui().global::<SettingsState>().get_view().to_string();
    let exits = || sent(&app).iter().filter(|m| matches!(m, UiMessage::ExitToDesktop)).count();
    // It asks first (a remote cannot open Tenfoot again), the focus on the
    // safe answer; Keep Tenfoot open and Back close nothing.
    act(&app, Action::Ok);
    assert_eq!((view(), focused(&app)), ("close-tenfoot".into(), "general-exit-no".into()), "the safe answer");
    act(&app, Action::Ok);
    assert_eq!((view(), focused(&app)), ("general".into(), "general-exit".into()), "Keep Tenfoot open goes back");
    act(&app, Action::Ok);
    act(&app, Action::Back);
    assert_eq!((view(), focused(&app)), ("general".into(), "general-exit".into()), "Back keeps it open too");
    assert_eq!(app.borrow().current_screen(), "settings");
    assert_eq!(exits(), 0, "nothing was closed");
    act(&app, Action::Ok);
    focus(&app, "general-exit-yes");
    act(&app, Action::Ok);
    assert_eq!(exits(), 1, "Close Tenfoot asks the daemon to close Tenfoot");
}

// ----- Shared PC or TV box, and going to the desktop (Saturday list items 1 and 3) -----

fn shared_pc_or_tv_box_and_go_to_the_desktop() {
    use launcher_core::config::ScreenMode;
    let app = common::app();
    app.borrow_mut().show_view("settings", "general");
    common::settle();
    let ui = app.borrow().ui().clone_strong();
    let s = || ui.global::<SettingsState>().get_screen_mode().to_string();
    assert_eq!(s(), "sharedPc", "not chosen yet: Shared PC");
    choose(&app, "general-screen-tvBox");
    assert!(sent(&app).iter().any(|m| matches!(m, UiMessage::ScreenMode { mode: ScreenMode::TvBox })));
    assert_eq!(s(), "tvBox", "the daemon's answer shows it chosen");
    choose(&app, "general-screen-sharedPc");
    assert_eq!(s(), "sharedPc");
    choose(&app, "general-desktop");
    assert!(sent(&app).iter().any(|m| matches!(m, UiMessage::GoToDesktop)), "steps aside, does not close");
    assert!(!sent(&app).iter().any(|m| matches!(m, UiMessage::ExitToDesktop)));
}

/// Saturday item 11: the brother looked for the weather's town in the
/// widgets view; its Weather section has a way to General's town field.
fn the_weather_widget_leads_to_the_town() {
    let app = common::app();
    app.borrow_mut().show_view("settings", "widgets");
    common::settle();
    choose(&app, "widgets-weather-town");
    assert_eq!(focused(&app), "general-weather-name", "General opens on the town field");
    act(&app, Action::Back);
    assert_eq!(focused(&app), "settings-general", "Back goes to the list, as from General");
}

/// Saturday item 12 (the brother did not know 0.1.4 existed): a downloaded
/// update is told in a short notice, once per version, nothing installed.
fn a_ready_update_is_told_once() {
    use launcher_core::protocol::{UpdateState, UpdateStatus};
    let app = common::app();
    let status = |state| DaemonMessage::UpdateStatus {
        status: UpdateStatus {
            current: "0.1.4".into(),
            previous: None,
            automatic: true,
            last_check: None,
            can_update: true,
            state,
            notes: None,
            updated_from: None,
        },
    };
    let notice = || app.borrow().ui().global::<tenfoot_ui::Nav>().get_notice().to_string();
    let clear = || app.borrow().ui().global::<tenfoot_ui::Nav>().set_notice("".into());
    app.borrow_mut().receive(status(UpdateState::Checking));
    assert_eq!(notice(), "", "nothing while checking");
    app.borrow_mut().receive(status(UpdateState::Ready { version: "0.1.5".into() }));
    common::settle();
    assert_eq!(notice(), "Tenfoot 0.1.5 is ready. Install it in Settings, Updates.");
    clear();
    app.borrow_mut().receive(status(UpdateState::Ready { version: "0.1.5".into() }));
    assert_eq!(notice(), "", "once per version");
    app.borrow_mut().receive(status(UpdateState::Ready { version: "0.1.6".into() }));
    assert!(notice().contains("0.1.6"), "a newer one is told again");
    assert!(!sent(&app).iter().any(|m| matches!(m, UiMessage::Update(_))), "nothing installs by itself");
}

/// Saturday item 12, "What's new, when you want it": Updates has a row that
/// opens the notes of this version and of the one on offer; Back returns.
fn whats_new_in_updates() {
    use launcher_core::protocol::UpdateRequest;
    use slint::Model;
    use tenfoot_ui::UpdatesState;
    use tenfoot_ui::link::offline::SAMPLE_UPDATE_NOTES;
    let app = common::app();
    app.borrow_mut().show_view("settings", "updates");
    common::settle();
    let lines = |m: slint::ModelRc<slint::SharedString>| m.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    let row = || app.borrow().ui().global::<UpdatesState>().get_whats_new().to_string();
    let this = || lines(app.borrow().ui().global::<UpdatesState>().get_this_lines());
    let offer = || lines(app.borrow().ui().global::<UpdatesState>().get_offer_lines());
    // Before a check: this version's notes only (the sample daemon is 0.1.0).
    assert_eq!(row(), "What's new");
    assert!(!this().is_empty(), "CHANGELOG.md has notes for 0.1.0");
    assert!(offer().is_empty());
    choose(&app, "updates-check");
    common::settle();
    assert_eq!(app.borrow().ui().global::<UpdatesState>().get_ready(), "0.2.0");
    assert_eq!(offer(), SAMPLE_UPDATE_NOTES.lines().collect::<Vec<_>>());
    choose(&app, "updates-whats-new");
    assert_eq!(app.borrow().ui().global::<SettingsState>().get_view(), "whats-new");
    assert!(has_label(&app, "Rows your way: add, remove and move rows."), "the offered notes are on screen");
    one_focus(&app, "in What's new");
    focus(&app, "whatsnew-offer-2");
    focus(&app, "whatsnew-this-0");
    shot(&app, "whats-new");
    assert!(
        !sent(&app).iter().any(|m| matches!(m, UiMessage::Update(UpdateRequest::Install))),
        "reading installs nothing"
    );
    act(&app, Action::Back);
    assert_eq!(app.borrow().ui().global::<SettingsState>().get_view(), "updates");
    assert_eq!(focused(&app), "updates-whats-new", "Back lands on the row");
    act(&app, Action::Back);
    assert_eq!(focused(&app), "settings-updates");
}

/// Saturday item 12: Setup's start-up step asks about the daily check.
fn setup_asks_about_the_daily_update_check() {
    use launcher_core::protocol::UpdateRequest;
    use slint::Model;
    let app = common::app();
    app.borrow_mut().show_view("setup", "startup");
    common::settle();
    let state = || {
        let rows = app.borrow().ui().global::<SetupState>().get_rows();
        let row = rows.iter().find(|r| r.name == "Check for Tenfoot updates every day").expect("the row");
        row.state.to_string()
    };
    let before = state();
    choose(&app, "startup-updates");
    let sent_settings: Vec<bool> = sent(&app)
        .into_iter()
        .filter_map(|m| match m {
            UiMessage::Update(UpdateRequest::Settings { automatic }) => Some(automatic),
            _ => None,
        })
        .collect();
    assert_eq!(sent_settings.len(), 1);
    let after = state();
    assert_ne!(before, after, "the daemon's answer shows the new state");
    assert_eq!(after, if sent_settings[0] { "On" } else { "Off" });
    // Saturday item 1: the shared PC / TV box choice is asked here too.
    choose(&app, "startup-tvbox");
    assert!(sent(&app).contains(&UiMessage::ScreenMode { mode: launcher_core::config::ScreenMode::TvBox }));
}

/// Saturday item 1: an install from before the Shared PC / TV box choice is
/// told about it once; Shared PC is stored so it is not told again.
fn an_older_install_is_told_about_the_screen_mode_once() {
    use launcher_core::config::ScreenMode;
    let app = common::app();
    let settings = |mode| DaemonMessage::UiSettings {
        on_screen_keyboard: Default::default(),
        home_widgets: Default::default(),
        code_asks: Default::default(),
        show_now_playing: false,
        ui_sounds: false,
        screen_mode: mode,
    };
    let notice = || app.borrow().ui().global::<tenfoot_ui::Nav>().get_notice().to_string();
    app.borrow_mut().receive(settings(Some(ScreenMode::SharedPc)));
    assert_eq!(notice(), "", "chosen already: nothing said");
    app.borrow_mut().receive(settings(None));
    assert!(notice().contains("Settings, General"), "{}", notice());
    assert!(sent(&app).contains(&UiMessage::ScreenMode { mode: ScreenMode::SharedPc }));
}

/// Brother, 9 December: Brave is offered whenever it is missing, not only
/// when there is no browser at all (Edge is on every Windows).
fn setup_offers_brave_beside_edge() {
    use launcher_core::protocol::{InstallChoice, SetupRequest};
    use slint::Model;
    let app = common::app();
    app.borrow_mut().show_view("setup", "system");
    for _ in 0..20 {
        common::settle();
    }
    let actions = || {
        let rows = app.borrow().ui().global::<SetupState>().get_rows();
        let row = rows.iter().find(|r| r.name.contains("browser")).expect("the browser row");
        row.actions.iter().map(|a| (a.id.to_string(), a.text.to_string())).collect::<Vec<_>>()
    };
    let got = actions();
    assert!(got.iter().any(|(id, text)| id == "install-helium" && text.contains("blocks ads")), "{got:?}");
    choose(&app, "install-helium");
    assert!(
        sent(&app).iter().any(|m| matches!(
            m,
            UiMessage::Setup { request: SetupRequest::Install { installer: InstallChoice::Helium }, .. }
        )),
        "Helium's installer is asked for"
    );
}

// ----- Weather -----

/// Brother, 9 December 2026: a town search that fails left "Looking…" on
/// screen for good; the reason went to a general notice. The weather status
/// says it instead, and a notice about something else leaves it alone.
fn a_failed_town_search_says_why() {
    let app = common::app();
    let ui = app.borrow().ui().clone_strong();
    set_keyboard_in_settings(&app, "off");
    app.borrow_mut().show_view("settings", "general");
    common::settle();
    choose(&app, "general-weather-name");
    type_text(&app, "Nowhere");
    press(&app, Key::Return);
    choose(&app, "general-weather-find");
    assert_eq!(ui.global::<SettingsState>().get_weather_status(), "Looking…");

    let failed = "The place could not be found: no place called \"Nowhere\" was found.";
    app.borrow_mut().receive(DaemonMessage::Notice { message: failed.into() });
    common::settle();
    assert_eq!(ui.global::<SettingsState>().get_weather_status(), failed);

    app.borrow_mut().receive(DaemonMessage::Notice { message: "Something else.".into() });
    common::settle();
    assert_eq!(ui.global::<SettingsState>().get_weather_status(), failed, "only the search's answer");
}
