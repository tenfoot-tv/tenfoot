mod common;
use common::seven::{choose, save};
use launcher_core::protocol::{Action, DaemonMessage, PairedPhone, PhoneAsk, PhoneField, PhoneKey, UiMessage};
use slint::{ComponentHandle, Model};
use tenfoot_ui::SettingsState;
use tenfoot_ui::core::keyboard::{TextMode, TextRequest};

#[test]
fn phone() {
    common::init();
    let app = common::app();
    for home in tenfoot_ui::screens::REGISTRY.iter().filter(|d| d.home) {
        common::set_under(home.id);
        common::show(&app, "settings", "general", common::display(false, 1.0));
        choose(&app, "general-phone");
        assert_eq!(app.borrow().focused().as_deref(), Some("phone-back"));
        choose(&app, "phone-switch");
        assert!(app.borrow().sent().contains(&UiMessage::PhoneRemote { on: true }));
        app.borrow_mut()
            .receive(DaemonMessage::PhoneRemote { url: "http://192.168.1.20:49155/0341".into(), code: "0341".into() });
        common::settle();
        assert_eq!(app.borrow().ui().global::<SettingsState>().get_phone_cells().row_count(), 625);
        assert_eq!(app.borrow().ui().global::<SettingsState>().get_phone_code(), "0341");
        save(&app, &format!("phone-{}", home.id));
        app.borrow_mut().action(launcher_core::protocol::Action::Right);
        common::settle();
        assert_eq!(app.borrow().focused().as_deref(), Some("phone-back"));
        app.borrow_mut().action(launcher_core::protocol::Action::Left);
        common::settle();
        assert_eq!(app.borrow().focused().as_deref(), Some("phone-switch"));
        // A long private address, TV overscan and the intermediate text sizes
        // can wrap differently from the four saved pictures.
        let ui = app.borrow().ui().clone_strong();
        app.borrow_mut().receive(DaemonMessage::PhoneRemote {
            url: "http://192.168.255.254:65535/0341".into(),
            code: "0341".into(),
        });
        let mut failures = Vec::new();
        for (w, h, pixels) in [(640, 480, 80), (720, 480, 0), (1280, 720, 0), (2560, 1080, 0), (3840, 2160, 0)] {
            ui.window().set_size(slint::PhysicalSize::new(w, h));
            app.borrow_mut().receive(DaemonMessage::ScreenInset { pixels });
            common::settle();
            for scale in [1.0, 1.25, 1.5, 1.75, 2.0] {
                app.borrow_mut().set_display(common::display(false, scale));
                common::settle();
                app.borrow_mut().refresh_focus(false);
                common::seven::phone_bounds(&app, &format!("{} {w}x{h} {scale}x", home.id), &mut failures);
            }
        }
        assert!(failures.is_empty(), "{}", failures.join("\n"));
        ui.window().set_size(slint::PhysicalSize::new(common::SIZE.0, common::SIZE.1));
        common::settle();
        app.borrow_mut().set_display(common::display(false, 1.0));
        common::settle();
        choose(&app, "phone-switch");
        assert!(app.borrow().sent().contains(&UiMessage::PhoneRemote { on: false }));
        app.borrow_mut().receive(DaemonMessage::PhoneRemote { url: String::new(), code: String::new() });
        common::settle();
        app.borrow_mut().action(launcher_core::protocol::Action::Back);
        common::settle();
        assert_eq!(app.borrow().focused().as_deref(), Some("general-phone"));
    }
}

fn ask(app: &tenfoot_ui::app::AppRc, key: &str, mode: TextMode, initial: &str) {
    app.borrow_mut().request_text_for_test(TextRequest {
        key: key.into(),
        mode,
        title: format!("Title of {key}"),
        initial: initial.into(),
        max_len: None,
    });
    common::settle();
}

fn hear(app: &tenfoot_ui::app::AppRc, message: DaemonMessage) {
    app.borrow_mut().receive(message);
    common::settle();
}

/// The last field the phone page was told about.
fn told(app: &tenfoot_ui::app::AppRc) -> Option<Option<PhoneField>> {
    let sent = app.borrow().sent();
    sent.iter().rev().find_map(|m| if let UiMessage::PhoneField { field } = m { Some(field.clone()) } else { None })
}

#[test]
fn typing_on_the_phone() {
    common::init();
    let app = common::app();
    common::show(&app, "settings", "general", common::display(false, 1.0));

    // Off: the page is told nothing, and text with no open field goes nowhere.
    ask(&app, "row", TextMode::Text, "Mov");
    assert_eq!(told(&app), None);

    // On: the open field and its text; then each change, from the phone or the TV.
    hear(&app, DaemonMessage::PhonePaired { on: true, listening: true, phones: vec![] });
    let field = |text: &str| {
        Some(PhoneField { key: "row".into(), title: "Title of row".into(), text: text.into(), secret: false })
    };
    assert_eq!(told(&app), Some(field("Mov")));
    hear(&app, DaemonMessage::PhoneText { text: "Movie night".into() });
    assert_eq!(app.borrow().keyboard_text(), "Movie night", "the whole text, not added to the old one");
    assert_eq!(told(&app), Some(field("Movie night")));
    hear(&app, DaemonMessage::PhoneText { text: String::new() });
    assert_eq!(app.borrow().keyboard_text(), "", "Clear");

    // Done closes the keyboard, and the page goes back to the remote.
    hear(&app, DaemonMessage::PhoneKey { key: PhoneKey::Done });
    assert!(!app.borrow().keyboard_open());
    assert_eq!(told(&app), Some(None));
    hear(&app, DaemonMessage::PhoneText { text: "lost".into() });
    hear(&app, DaemonMessage::PhoneKey { key: PhoneKey::Done });
    hear(&app, DaemonMessage::PhoneKey { key: PhoneKey::Type });
    assert!(!app.borrow().keyboard_open(), "no text field has the focus");

    // A password stays on the TV: its text is not sent and not taken.
    ask(&app, "wifi", TextMode::Password, "hunter2");
    let secret = PhoneField { key: "wifi".into(), title: "Title of wifi".into(), text: String::new(), secret: true };
    assert_eq!(told(&app), Some(Some(secret)));
    hear(&app, DaemonMessage::PhoneText { text: "from the phone".into() });
    assert_eq!(app.borrow().keyboard_text(), "hunter2");
}

/// An app chosen on the phone opens as OK on its tile would; one with no tile does not.
#[test]
fn opening_an_app_from_the_phone() {
    common::init();
    let app = common::app();
    common::show(&app, "settings", "general", common::display(false, 1.0));
    let launched = |app: &tenfoot_ui::app::AppRc| {
        app.borrow().sent().iter().filter(|m| matches!(m, UiMessage::Launch { .. })).cloned().collect::<Vec<_>>()
    };
    hear(&app, DaemonMessage::PhoneOpen { app_id: "no-such-app".into() });
    assert_eq!(launched(&app), []);
    let id = "youtube";
    hear(&app, DaemonMessage::PhoneOpen { app_id: id.into() });
    assert_eq!(launched(&app), [UiMessage::Launch { app_id: id.into() }]);
}

fn paired(on: bool, names: &[&str]) -> DaemonMessage {
    let phones = names.iter().enumerate().map(|(i, n)| PairedPhone { id: format!("id{i}"), name: (*n).into() });
    DaemonMessage::PhonePaired { on, listening: on && !names.is_empty(), phones: phones.collect() }
}

/// The question a phone puts to the TV, on every home screen: No has the
/// focus, Back is no, and only Allow lets it in.
#[test]
fn letting_a_phone_connect_by_itself() {
    common::init();
    let app = common::app();
    let answered = |id: u32, allow: bool| app.borrow().sent().contains(&UiMessage::PhoneAnswer { id, allow });
    let asks = |id: u32| {
        let ask = PhoneAsk { id, name: "Pixel 9 Pro".into(), number: "158 368".into() };
        hear(&app, DaemonMessage::PhoneAsk { ask: Some(ask) });
    };
    for (n, home) in (0_u32..).zip(tenfoot_ui::screens::REGISTRY.iter().filter(|d| d.home)) {
        let n = n * 10;
        common::set_under(home.id);
        common::show(&app, "settings", "general", common::display(false, 1.0));
        // Nobody asked for a phone here, so the TV says no and shows nothing.
        asks(n);
        assert!(answered(n, false));
        assert_eq!(app.borrow().ui().global::<SettingsState>().get_view(), "general");

        choose(&app, "general-phone");
        asks(n + 1);
        assert_eq!(app.borrow().focused().as_deref(), Some("phone-no"));
        save(&app, &format!("phones-ask-{}", home.id));
        app.borrow_mut().action(Action::Back);
        common::settle();
        assert!(answered(n + 1, false) && !answered(n + 1, true));
        assert_eq!(app.borrow().focused().as_deref(), Some("phone-back"));

        asks(n + 2);
        choose(&app, "phone-yes");
        assert!(answered(n + 2, true));

        // The phone hung up, or a minute went by.
        asks(n + 3);
        hear(&app, DaemonMessage::PhoneAsk { ask: None });
        assert_eq!(app.borrow().focused().as_deref(), Some("phone-back"));
        assert!(!answered(n + 3, true));
        app.borrow_mut().action(Action::Back);
        common::settle();
        assert_eq!(app.borrow().focused().as_deref(), Some("general-phone"));
    }
}

/// The list of phones: the switch forgets none of them, and Forget asks first.
#[test]
fn paired_phones_are_listed_and_can_be_forgotten() {
    common::init();
    let app = common::app();
    let forgot = || app.borrow().sent().iter().filter(|m| matches!(m, UiMessage::PhoneForget { .. })).count();
    for (n, home) in tenfoot_ui::screens::REGISTRY.iter().filter(|d| d.home).enumerate() {
        common::set_under(home.id);
        common::show(&app, "settings", "general", common::display(false, 1.0));
        hear(&app, paired(true, &[]));
        choose(&app, "general-phone");
        assert!(!common::focus(&app, "phones-open"), "no phones, no row");
        let phones = ["Pixel 9 Pro", "Samsung Galaxy Tab S10 Ultra 5G", "Fairphone"];
        hear(&app, paired(true, &phones));
        assert!(common::focus(&app, "phones-open"));
        save(&app, &format!("phone-paired-{}", home.id));
        choose(&app, "phones-open");
        save(&app, &format!("phones-list-{}", home.id));

        choose(&app, "phones-switch");
        assert!(app.borrow().sent().contains(&UiMessage::PhoneByItself { on: false }));
        hear(&app, paired(false, &phones));
        assert_eq!(app.borrow().focused().as_deref(), Some("phones-switch"), "the focus stays");
        save(&app, &format!("phones-off-{}", home.id));

        choose(&app, "phones-forget-1");
        assert_eq!(app.borrow().focused().as_deref(), Some("phone-no"));
        save(&app, &format!("phones-forget-{}", home.id));
        choose(&app, "phone-no");
        assert_eq!(forgot(), n);
        choose(&app, "phones-forget-1");
        choose(&app, "phone-yes");
        assert_eq!(forgot(), n + 1);
        assert!(app.borrow().sent().contains(&UiMessage::PhoneForget { id: "id1".into() }));
        hear(&app, paired(false, &["Pixel 9 Pro"]));
        assert_eq!(app.borrow().focused().as_deref(), Some("phones-back"));
        app.borrow_mut().action(Action::Back);
        common::settle();
        assert_eq!(app.borrow().focused().as_deref(), Some("phones-open"), "off, but still there to turn on");
    }
}
