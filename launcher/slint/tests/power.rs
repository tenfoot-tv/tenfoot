mod common;

use common::seven::{choose, save};
use launcher_core::protocol::{Action, PowerAction, UiMessage};

#[test]
fn power() {
    common::init();
    let app = common::app();
    // Enter through the actual buttons, including the existing Settings gate.
    for (home, button) in [("blue-bar", "blue-bar-power"), ("estuary", "estuary-power")] {
        common::set_under(home);
        common::show(&app, home, "", common::display(false, 1.0));
        choose(&app, button);
        for digit in [Action::Digit1, Action::Digit2, Action::Digit3, Action::Digit4] {
            app.borrow_mut().action(digit);
            common::settle();
        }
        assert_eq!(app.borrow().focused().as_deref(), Some("power-cancel"));
        choose(&app, "power-cancel");
        assert_eq!(app.borrow().current_screen(), home);
        assert_eq!(app.borrow().focused().as_deref(), Some(button));
    }
    for home in tenfoot_ui::screens::REGISTRY.iter().filter(|d| d.home) {
        common::set_under(home.id);
        common::show(&app, "settings", "general", common::display(false, 1.0));
        choose(&app, "power-open");
        choose(&app, "power-cancel");
        assert_eq!(app.borrow().focused().as_deref(), Some("power-open"));
        common::show(&app, "settings", "exit", common::display(false, 1.0));
        assert_eq!(app.borrow().focused().as_deref(), Some("power-cancel"), "{}", home.id);
        save(&app, &format!("power-{}", home.id));
        choose(&app, "power-off");
        assert_eq!(app.borrow().focused().as_deref(), Some("power-cancel"));
        save(&app, &format!("confirm-{}", home.id));
        app.borrow_mut().action(Action::Back);
        common::settle();
        choose(&app, "power-restart");
        choose(&app, "power-cancel");
        assert!(!app.borrow().sent().iter().any(|m| matches!(m, UiMessage::Power(_))));
    }
    for (id, action) in [
        ("power-close", PowerAction::Close),
        ("power-sleep", PowerAction::Sleep),
        ("power-restart", PowerAction::Restart),
        ("power-off", PowerAction::ShutDown),
    ] {
        common::show(&app, "settings", "exit", common::display(true, 1.5));
        choose(&app, id);
        assert_eq!(app.borrow().focused().as_deref(), Some("power-cancel"));
        choose(&app, "power-confirm");
        assert!(app.borrow().sent().contains(&UiMessage::Power(action)));
    }
}
