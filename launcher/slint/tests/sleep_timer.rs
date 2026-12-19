mod common;
use common::seven::{choose, save};
use launcher_core::protocol::{DaemonMessage, UiMessage};
use slint::ComponentHandle;

#[test]
fn timer() {
    common::init();
    let app = common::app();
    for home in tenfoot_ui::screens::REGISTRY.iter().filter(|d| d.home) {
        common::set_under(home.id);
        common::show(&app, "settings", "exit", common::display(false, 1.0));
        choose(&app, "general-timer");
        save(&app, &format!("timer-{}", home.id));
        choose(&app, "timer-30");
        assert!(app.borrow().sent().contains(&UiMessage::SleepTimer { minutes: Some(30) }));
        common::show(&app, home.id, "", common::display(false, 1.0));
        let before = app.borrow().ui().window().take_snapshot().unwrap();
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
        app.borrow_mut().receive(DaemonMessage::SleepTimer { ends_at: Some(now + 720) });
        // Compare at one instant so animated backgrounds do not count as part of the note.
        assert_eq!(app.borrow().ui().global::<tenfoot_ui::Nav>().get_sleep_minutes(), 12);
        let after = app.borrow().ui().window().take_snapshot().unwrap();
        let changed = before.as_slice().iter().zip(after.as_slice()).filter(|(a, b)| a != b).count();
        assert!(changed > 0 && changed < before.as_slice().len() / 10, "{}", home.id);
        save(&app, &format!("sleep-{}", home.id));
        app.borrow_mut().receive(DaemonMessage::SleepTimer { ends_at: None });
    }
}
