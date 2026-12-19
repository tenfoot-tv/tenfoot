//! The network chip and the network screen (owner's request, 7 December
//! 2026), on the offline link: its sample networks stand in for the daemon's
//! `wifi` answers (`Upstairs` takes the password "correct horse"). Joining is
//! only ever tested like this, never on a real adapter.
//!
//! Input is driven from inside the program; nothing reaches the desktop.
//!
//!   cargo test -p tenfoot-ui --test network

mod common;

use i_slint_backend_testing::ElementHandle;
use launcher_core::protocol::{Action, ConnectionKind, DaemonMessage, NetworkStatus, UiMessage, WifiRequest};
use slint::{ComponentHandle, Model};
use tenfoot_ui::app::AppRc;
use tenfoot_ui::core::input::KeyPress;
use tenfoot_ui::core::keyboard::KeyAct;
use tenfoot_ui::link::offline::SAMPLE_PASSWORD;
use tenfoot_ui::{HomeData, NetworkState};

#[test]
fn network() {
    common::init();
    let app = common::app();
    the_chip_follows_the_network_message(&app);
    ok_on_the_chip_opens_the_screen(&app, "living-room", "living-room-network");
    ok_on_the_chip_opens_the_screen(&app, "one-row", "living-room-network");
    app.borrow_mut().set_home("living-room");
    common::settle();
    opening_scans_and_lists_strongest_first(&app);
    a_password_is_typed_then_sent(&app);
    a_wrong_password_says_so(&app);
    a_saved_network_joins_without_a_password(&app);
    forgetting_asks_for_the_code(&app);
    settings_lists_the_network_screen(&app);
    no_wifi_says_so_plainly(&app);
}

// ----- Helpers -----

fn act(app: &AppRc, action: Action) {
    app.borrow_mut().action(action);
    common::settle();
}

fn focus(app: &AppRc, id: &str) {
    assert!(app.borrow_mut().focus(id) || app.borrow().focused().as_deref() == Some(id), "{id} can take the focus");
    common::settle();
}

fn focused(app: &AppRc) -> String {
    app.borrow().focused().unwrap_or_default()
}

fn sent(app: &AppRc) -> Vec<UiMessage> {
    app.borrow().sent()
}

fn wifi_sent(app: &AppRc) -> Vec<WifiRequest> {
    sent(app)
        .into_iter()
        .filter_map(|m| match m {
            UiMessage::Wifi(w) => Some(w),
            _ => None,
        })
        .collect()
}

fn has_label(app: &AppRc, label: &str) -> bool {
    ElementHandle::find_by_accessible_label(app.borrow().ui(), label).next().is_some()
}

fn state_message(app: &AppRc) -> (String, bool) {
    let a = app.borrow();
    let s = a.ui().global::<NetworkState>();
    (s.get_message().to_string(), s.get_message_warning())
}

/// The Network screen's headline: the `network` status in words.
fn headline(app: &AppRc) -> String {
    app.borrow().ui().global::<NetworkState>().get_headline().to_string()
}

fn row_names(app: &AppRc) -> Vec<String> {
    let a = app.borrow();
    a.ui().global::<NetworkState>().get_rows().iter().map(|r| r.ssid.to_string()).collect()
}

fn status(kind: ConnectionKind, internet: bool, wifi_adapter: bool) -> NetworkStatus {
    let wifi = kind == ConnectionKind::Wifi;
    NetworkStatus { kind, internet, ssid: wifi.then(|| "Home-5G".into()), signal: wifi.then_some(70), wifi_adapter }
}

fn receive_status(app: &AppRc, s: NetworkStatus) {
    app.borrow_mut().receive(DaemonMessage::Network { status: s });
    common::settle();
}

fn open_network(app: &AppRc) {
    app.borrow_mut().show_view("network", "");
    common::settle();
}

/// Types on a real keyboard into the open on-screen keyboard, then OK on Done.
fn type_and_done(app: &AppRc, text: &str) {
    for c in text.chars() {
        app.borrow_mut().key(&KeyPress::text(&c.to_string()));
    }
    let done = app.borrow().keyboard().keys().into_iter().find(|k| k.act == KeyAct::Done).expect("Done").id;
    app.borrow_mut().click(&done);
    common::settle();
}

/// Joining a new network asks for the settings code first (1234 offline;
/// `codeAsks.wifiChanges` is on by default); the code counts for the visit.
fn type_the_code(app: &AppRc) {
    assert_eq!(app.borrow().ui().global::<NetworkState>().get_view(), "code", "joining a new network asks");
    for d in [Action::Digit1, Action::Digit2, Action::Digit3, Action::Digit4] {
        act(app, d);
    }
}

// ----- Scenarios -----

/// The daemon's `network` message changes the chip's icon, words and spoken label.
fn the_chip_follows_the_network_message(app: &AppRc) {
    let chip = |app: &AppRc| {
        let a = app.borrow();
        let h = a.ui().global::<HomeData>();
        (
            h.get_network_icon(),
            h.get_network_text().to_string(),
            h.get_network_label().to_string(),
            h.get_network_warning(),
        )
    };
    receive_status(app, status(ConnectionKind::Wired, true, true));
    let (wired_icon, text, label, warning) = chip(app);
    assert_eq!((text.as_str(), label.as_str(), warning), ("", "Network: connected by cable", false));
    assert!(has_label(app, "Network: connected by cable"), "a screen reader hears it");

    receive_status(app, status(ConnectionKind::Wifi, true, true));
    let (wifi_icon, text, label, warning) = chip(app);
    assert_eq!((text.as_str(), label.as_str(), warning), ("", "Network: connected to Home-5G", false));
    assert!(wifi_icon != wired_icon, "the Wi-Fi bars replace the cable");

    receive_status(app, status(ConnectionKind::Wifi, false, true));
    let (_, text, label, warning) = chip(app);
    assert_eq!(
        (text.as_str(), label.as_str(), warning),
        ("No internet", "Network: connected to Home-5G, no internet", true)
    );

    receive_status(app, status(ConnectionKind::None, false, true));
    let (offline_icon, text, label, warning) = chip(app);
    assert_eq!((text.as_str(), label.as_str(), warning), ("Not connected", "Network: not connected", true));
    assert!(offline_icon != wifi_icon && offline_icon != wired_icon, "the offline icon");

    receive_status(app, status(ConnectionKind::Wired, true, true));
}

/// OK on the chip opens the network screen; Back comes home (to the first
/// item, as after every screen the core closes).
fn ok_on_the_chip_opens_the_screen(app: &AppRc, shell: &str, chip: &str) {
    app.borrow_mut().set_home(shell);
    common::settle();
    app.borrow_mut().go_home(false);
    common::settle();
    focus(app, chip);
    act(app, Action::Ok);
    assert_eq!(app.borrow().current_screen(), "network", "{shell}: OK on the chip");
    assert_eq!(focused(app), "network-back", "{shell}: the Back button first");
    act(app, Action::Back);
    assert_eq!(app.borrow().current_screen(), shell, "{shell}: Back");
    let first = app.borrow().items().first().map(|i| i.id.clone()).unwrap_or_default();
    assert_eq!(focused(app), first, "{shell}: one item focused at home");
}

fn opening_scans_and_lists_strongest_first(app: &AppRc) {
    let before = wifi_sent(app).len();
    open_network(app);
    assert_eq!(wifi_sent(app)[before..], [WifiRequest::Scan], "opening scans");
    assert_eq!(row_names(app), ["Home-5G", "Upstairs", "Cafe-Guest", "Neighbour-2.4"]);
    assert!(!app.borrow().ui().global::<NetworkState>().get_scanning());
    assert!(has_label(app, "Connected by cable. The internet works."));
    assert!(has_label(app, "Upstairs, fair signal. Needs a password"));
    focus(app, "network-scan");
    act(app, Action::Ok);
    assert_eq!(wifi_sent(app).last(), Some(&WifiRequest::Scan), "Scan again");
}

fn a_password_is_typed_then_sent(app: &AppRc) {
    open_network(app);
    focus(app, "network-row-1");
    act(app, Action::Ok);
    type_the_code(app);
    assert!(app.borrow().keyboard_open(), "a new secured network asks for its password");
    type_and_done(app, SAMPLE_PASSWORD);
    assert_eq!(
        wifi_sent(app).last(),
        Some(&WifiRequest::Connect { ssid: "Upstairs".into(), password: Some(SAMPLE_PASSWORD.into()) })
    );
    assert_eq!(state_message(app), ("Connected to Upstairs.".into(), false));
    // The offline link sends the new status as the daemon does, so the headline follows.
    assert_eq!(headline(app), "Connected to Upstairs");
    let a = app.borrow();
    let rows = a.ui().global::<NetworkState>().get_rows();
    assert!(rows.row_data(1).is_some_and(|r| r.connected && r.detail == "Connected"));
    drop(a);
    assert_eq!(focused(app), "network-row-1");
    // Joining it again is a plain answer, not a second connect.
    let before = wifi_sent(app).len();
    act(app, Action::Ok);
    assert_eq!(wifi_sent(app).len(), before);
    assert_eq!(state_message(app).0, "This PC is already connected to Upstairs.");
}

fn a_wrong_password_says_so(app: &AppRc) {
    open_network(app);
    // A fresh list: the offline link remembers the join above, so forget it first.
    app.borrow_mut().send(UiMessage::Wifi(WifiRequest::Forget { ssid: "Upstairs".into() }));
    open_network(app);
    focus(app, "network-row-1");
    act(app, Action::Ok);
    type_the_code(app);
    assert!(app.borrow().keyboard_open());
    type_and_done(app, "wrong one");
    assert_eq!(state_message(app), ("The password is not right. Try again.".into(), true));
    // The keyboard opens again with what was typed, to fix it.
    act(app, Action::Ok);
    assert_eq!(app.borrow().keyboard_text(), "wrong one");
    act(app, Action::Back);
}

fn a_saved_network_joins_without_a_password(app: &AppRc) {
    open_network(app);
    focus(app, "network-row-0");
    act(app, Action::Ok);
    assert!(!app.borrow().keyboard_open(), "a saved network needs no password");
    assert_eq!(wifi_sent(app).last(), Some(&WifiRequest::Connect { ssid: "Home-5G".into(), password: None }));
    assert_eq!(state_message(app).0, "Connected to Home-5G.");
}

/// Forget asks first (the password must be typed again to rejoin), the
/// focus on Keep it; then, offline mode having a settings code (1234, as
/// Settings), it asks for the code.
fn forgetting_asks_for_the_code(app: &AppRc) {
    open_network(app);
    focus(app, "network-forget-0");
    let view = || app.borrow().ui().global::<NetworkState>().get_view().to_string();
    let before = wifi_sent(app).len();
    act(app, Action::Ok);
    assert_eq!((view().as_str(), focused(app).as_str()), ("forget", "network-forget-no"), "the safe answer");
    assert!(has_label(app, "Forget Home-5G?"), "the question names the network");
    act(app, Action::Ok);
    assert_eq!((view().as_str(), focused(app).as_str()), ("list", "network-forget-0"), "Keep it goes back");
    act(app, Action::Ok);
    act(app, Action::Back);
    assert_eq!((view().as_str(), focused(app).as_str()), ("list", "network-forget-0"), "Back keeps it too");
    assert_eq!(app.borrow().current_screen(), "network");
    assert_eq!(wifi_sent(app).len(), before, "nothing was forgotten");
    act(app, Action::Ok);
    focus(app, "network-forget-yes");
    act(app, Action::Ok);
    assert_eq!(view(), "code");
    assert_eq!(focused(app), "network-code-1");
    // Back leaves the code and comes back to Forget.
    act(app, Action::Back);
    assert_eq!((view().as_str(), focused(app).as_str()), ("list", "network-forget-0"));
    assert_eq!(app.borrow().current_screen(), "network");
    act(app, Action::Ok);
    focus(app, "network-forget-yes");
    act(app, Action::Ok);
    let before = wifi_sent(app).len();
    for d in [Action::Digit1, Action::Digit2, Action::Digit3, Action::Digit5] {
        act(app, d);
    }
    let code_message = app.borrow().ui().global::<NetworkState>().get_code_message().to_string();
    assert_eq!(code_message, "That code is not right. Please try again.");
    assert_eq!(wifi_sent(app).len(), before, "a wrong code forgets nothing");
    for d in ["network-code-1", "network-code-2", "network-code-3", "network-code-4"] {
        app.borrow_mut().click(d);
        common::settle();
    }
    assert_eq!(view(), "list");
    assert_eq!(wifi_sent(app).last(), Some(&WifiRequest::Forget { ssid: "Home-5G".into() }));
    assert_eq!(state_message(app).0, "This PC has forgotten Home-5G.");
    assert_eq!(headline(app), "Connected by cable", "forgetting the joined network leaves Wi-Fi");
}

fn settings_lists_the_network_screen(app: &AppRc) {
    app.borrow_mut().show_view("settings", "list");
    common::settle();
    focus(app, "settings-network");
    act(app, Action::Ok);
    assert_eq!(app.borrow().current_screen(), "network");
    act(app, Action::Back);
    assert_eq!(app.borrow().current_screen(), "settings");
}

fn no_wifi_says_so_plainly(app: &AppRc) {
    receive_status(app, status(ConnectionKind::Wired, true, false));
    let before = wifi_sent(app).len();
    open_network(app);
    assert_eq!(wifi_sent(app).len(), before, "no scan without Wi-Fi");
    assert!(!app.borrow().ui().global::<NetworkState>().get_has_adapter());
    assert!(row_names(app).is_empty());
    assert!(has_label(app, "This PC has no Wi-Fi, so it can only connect with a network cable."));
    assert!(!app.borrow().items().iter().any(|i| i.id == "network-scan"), "no Scan button");
    receive_status(app, status(ConnectionKind::Wired, true, true));
}
