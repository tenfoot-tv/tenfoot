mod common;
use common::seven::{choose, save};
use launcher_core::protocol::{Action, DaemonMessage, FilesRequest, UiMessage};
use tenfoot_ui::link::offline::Replies;

#[test]
fn film() {
    common::init();
    let replies = Replies::default();
    let app = tenfoot_ui::offline_app_with(Default::default(), common::SIZE, replies.clone()).unwrap();
    let path = r"E:\Holiday\Road trip.mkv".to_string();
    for home in tenfoot_ui::screens::REGISTRY.iter().filter(|d| d.home) {
        common::set_under(home.id);
        common::show(&app, "files", "folder", common::display(false, 1.0));
        // A canceled lookup must not start a film when its answer arrives late.
        replies.push("filmPosition", vec![]);
        choose(&app, "files-entry-8");
        app.borrow_mut().action(Action::Back);
        app.borrow_mut().receive(DaemonMessage::FilmPosition { path: path.clone(), seconds: 0 });
        common::settle();
        assert!(!app.borrow().sent().iter().any(|m| matches!(m, UiMessage::Files(FilesRequest::Open { .. }))));
        let ask = || {
            replies.push("filmPosition", vec![DaemonMessage::FilmPosition { path: path.clone(), seconds: 2530 }]);
            choose(&app, "files-entry-8");
            assert_eq!(app.borrow().focused().as_deref(), Some("film-resume"));
        };
        ask();
        save(&app, &format!("film-{}", home.id));
        app.borrow_mut().action(Action::Back);
        common::settle();
        assert_eq!(app.borrow().focused().as_deref(), Some("files-entry-8"));
    }
    replies.push("filmPosition", vec![DaemonMessage::FilmPosition { path: path.clone(), seconds: 2530 }]);
    choose(&app, "files-entry-8");
    choose(&app, "film-start");
    assert!(app.borrow().sent().contains(&UiMessage::Files(FilesRequest::Open { path: path.clone() })));

    let app = tenfoot_ui::offline_app_with(Default::default(), common::SIZE, replies.clone()).unwrap();
    common::show(&app, "files", "folder", common::display(false, 1.0));
    replies.push("filmPosition", vec![DaemonMessage::FilmPosition { path: path.clone(), seconds: 2530 }]);
    choose(&app, "files-entry-8");
    choose(&app, "film-resume");
    assert!(app.borrow().sent().contains(&UiMessage::ResumeFilm { path, seconds: 2530 }));
}
