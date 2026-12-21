mod common;
use common::seven::{choose, save};
use launcher_core::protocol::{Action, UiMessage};
use slint::ComponentHandle;
use tenfoot_ui::Tokens;

#[test]
fn fit() {
    common::init();
    let app = common::app();
    for home in tenfoot_ui::screens::REGISTRY.iter().filter(|d| d.home) {
        common::set_under(home.id);
        common::show(&app, "themes", "", common::display(false, 1.0));
        choose(&app, "themes-fit");
        for _ in 0..10 {
            app.borrow_mut().action(Action::Right);
        }
        common::settle();
        let inset = || app.borrow().ui().global::<Tokens>().get_screen_inset();
        assert!(inset() > 0.0);
        assert_eq!(app.borrow().ui().global::<tenfoot_ui::Focus>().get_scroll_y(), 0.0);
        save(&app, &format!("fit-{}", home.id));
        app.borrow_mut().action(Action::Back);
        common::settle();
        assert_eq!(inset(), 0.0);
        assert_eq!(app.borrow().focused().as_deref(), Some("themes-fit"));
        choose(&app, "themes-fit");
        app.borrow_mut().action(Action::Down);
        let first = inset();
        app.borrow_mut().action(Action::Up);
        assert_eq!(inset(), 0.0);
        app.borrow_mut().action(Action::Left);
        assert_eq!(inset(), 0.0);
        app.borrow_mut().action(Action::Down);
        assert_eq!(inset(), first);
        common::settle();
        choose(&app, "fit-save");
        assert!(app.borrow().sent().contains(&UiMessage::ScreenInset { pixels: inset() as u32 }));
        common::show(&app, home.id, "", common::display(false, 1.0));
        save(&app, &format!("inset-{}", home.id));
        app.borrow_mut().receive(launcher_core::protocol::DaemonMessage::ScreenInset { pixels: 0 });
    }
}
