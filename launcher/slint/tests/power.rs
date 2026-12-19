mod common;

use common::seven::{choose, save};
use launcher_core::protocol::{Action, PowerAction, UiMessage};

#[test]
fn power() {
    common::init();
    let app = common::app();
    for home in tenfoot_ui::screens::REGISTRY.iter().filter(|d| d.home) {
        common::set_under(home.id);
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
    for (id, action) in [("power-close", PowerAction::Close), ("power-sleep", PowerAction::Sleep),
        ("power-restart", PowerAction::Restart), ("power-off", PowerAction::ShutDown)] {
        common::show(&app, "settings", "exit", common::display(true, 1.5));
        choose(&app, id);
        choose(&app, "power-confirm");
        assert!(app.borrow().sent().contains(&UiMessage::Power(action)));
    }
}
