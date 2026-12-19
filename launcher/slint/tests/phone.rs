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
