mod common;
use common::seven::{choose, save};
use launcher_core::protocol::{DaemonMessage, UiMessage};
use slint::{ComponentHandle, Model};
use tenfoot_ui::SettingsState;

#[test]
fn phone() {
    common::init();
    let app = common::app();
    for home in tenfoot_ui::screens::REGISTRY.iter().filter(|d| d.home) {
        common::set_under(home.id);
        common::show(&app, "settings", "general", common::display(false, 1.0));
        choose(&app, "general-phone");
        choose(&app, "phone-switch");
        assert!(app.borrow().sent().contains(&UiMessage::PhoneRemote { on: true }));
        app.borrow_mut()
            .receive(DaemonMessage::PhoneRemote { url: "http://192.168.1.20:49155/0341".into(), code: "0341".into() });
        common::settle();
        assert_eq!(app.borrow().ui().global::<SettingsState>().get_phone_cells().row_count(), 625);
        save(&app, &format!("phone-{}", home.id));
        choose(&app, "phone-switch");
        assert!(app.borrow().sent().contains(&UiMessage::PhoneRemote { on: false }));
        app.borrow_mut().receive(DaemonMessage::PhoneRemote { url: String::new(), code: String::new() });
        common::settle();
        choose(&app, "phone-back");
    }
    use tenfoot_ui::core::keyboard::{TextMode, TextRequest};
    app.borrow_mut().request_text_for_test(TextRequest {
        key: "phone-name".into(),
        mode: TextMode::Text,
        title: "Name".into(),
        initial: String::new(),
        max_len: None,
    });
    common::settle();
    app.borrow_mut().receive(DaemonMessage::PhoneText { text: "Movie night".into() });
    common::settle();
    assert_eq!(app.borrow().keyboard_text(), "Movie night");
}
