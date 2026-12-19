mod common;
use common::seven::{choose, save};
use launcher_core::protocol::{Action, DaemonMessage, UiMessage};
use slint::ComponentHandle;

#[test]
fn wake() {
    common::init();
    let app = common::app();
    for home in tenfoot_ui::screens::REGISTRY.iter().filter(|d| d.home) {
        common::set_under(home.id);
        common::show(&app, "settings", "general", common::display(false, 1.0));
        app.borrow_mut().receive(DaemonMessage::HomeAfterWake { on: true });
        common::settle();
        choose(&app, "general-wake");
        assert!(app.borrow().sent().contains(&UiMessage::HomeAfterWake { on: false }));
        app.borrow_mut().receive(DaemonMessage::HomeAfterWake { on: false });
        common::settle();
        assert!(!app.borrow().ui().global::<tenfoot_ui::SettingsState>().get_wake());
        save(&app, &format!("wake-{}", home.id));
        app.borrow_mut().action(Action::Back);
        common::settle();
        assert_eq!(app.borrow().focused().as_deref(), Some("settings-general"));
        app.borrow_mut().receive(DaemonMessage::Input { action: Action::Home });
        common::settle();
        assert_eq!(app.borrow().current_screen(), home.id);
    }
}
