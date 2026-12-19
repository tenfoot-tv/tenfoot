//! Saturday item 10: your own picture as the background, in Themes, with the
//! remote only. The offline link lists sample folders (nothing on disk is
//! read) and answers `theme wallpaper` as the daemon does.
//!
//!   cargo test -p tenfoot-ui --test themes_picture

mod common;

use launcher_core::icons::requests::IconsReply;
use launcher_core::protocol::{Action, DaemonMessage, ThemeRequest, UiMessage};
use slint::{ComponentHandle, Model};
use tenfoot_ui::app::AppRc;
use tenfoot_ui::{PickerState, ThemesState};

#[test]
fn themes_picture() {
    common::init();
    own_picture_chosen_with_the_remote();
    unsaved_colours_are_never_thrown_away();
    other_answers_arrive_while_a_folder_is_awaited();
}

fn act(app: &AppRc, action: Action) {
    app.borrow_mut().action(action);
    common::settle();
}

fn choose(app: &AppRc, id: &str) {
    assert!(common::focus(app, id), "{id} can take the focus");
    common::settle();
    act(app, Action::Ok);
}

fn focused(app: &AppRc) -> String {
    app.borrow().focused().unwrap_or_default()
}

fn entries(app: &AppRc) -> Vec<String> {
    let list = app.borrow().ui().global::<PickerState>().get_browser().entries;
    list.iter().map(|e| e.name.to_string()).collect()
}

fn wallpapers_sent(app: &AppRc) -> Vec<Option<String>> {
    app.borrow()
        .sent()
        .into_iter()
        .filter_map(|m| match m {
            UiMessage::Theme(ThemeRequest::Wallpaper { file }) => Some(file),
            _ => None,
        })
        .collect()
}

fn own_picture_chosen_with_the_remote() {
    let app = common::app();
    app.borrow_mut().show_view("themes", "");
    common::settle();
    let ui = app.borrow().ui().clone_strong();
    let state = || ui.global::<ThemesState>();
    assert!(!state().get_own_picture());

    // The places first: a folder and a USB stick.
    choose(&app, "themes-own-picture");
    assert!(app.borrow().picker_open());
    assert_eq!(entries(&app), ["Pictures", "USB stick (E:)"]);
    assert_eq!(focused(&app), "pick-entry-0");

    // Back leaves the picker, not the screen.
    act(&app, Action::Back);
    assert!(!app.borrow().picker_open());
    assert_eq!(app.borrow().current_screen(), "themes");
    assert_eq!(focused(&app), "themes-own-picture");

    // Into the USB stick: Up comes first, then its folder and picture.
    choose(&app, "themes-own-picture");
    choose(&app, "pick-entry-1");
    assert_eq!(focused(&app), "pick-up");
    assert_eq!(entries(&app), ["Holiday", "beach.jpg"]);
    choose(&app, "pick-up");
    assert_eq!(entries(&app).len(), 2, "back at the places");
    choose(&app, "pick-entry-1");

    // The picture: sent to the daemon, and in use.
    choose(&app, "pick-entry-1");
    assert_eq!(wallpapers_sent(&app), [Some(r"E:\beach.jpg".to_string())]);
    assert!(!app.borrow().picker_open());
    assert!(state().get_own_picture(), "the daemon's answer shows the picture is in use");
    assert_eq!(state().get_picture_status(), "Your picture is the background now.");
    assert_eq!(focused(&app), "themes-own-picture");

    // And back to the look's own picture.
    choose(&app, "themes-look-picture");
    assert_eq!(wallpapers_sent(&app).last(), Some(&None));
    assert!(!state().get_own_picture());
    assert_eq!(state().get_picture_status(), "The look’s own picture is back.");
}

/// Review #9, with colours applied at once (owner, 12 December 2026): a new
/// picture saves the look in use, so while a colour change is still on its
/// way it waits, with a plain line, and nothing is sent; once the change is
/// in, the picker opens.
fn unsaved_colours_are_never_thrown_away() {
    let replies = tenfoot_ui::link::offline::Replies::default();
    let app = tenfoot_ui::offline_app_with(Default::default(), common::SIZE, replies.clone()).expect("the window");
    common::settle();
    app.borrow_mut().show_view("themes", "");
    common::settle();
    let ui = app.borrow().ui().clone_strong();
    let state = || ui.global::<ThemesState>();
    replies.push("theme", vec![]);
    choose(&app, "themes-role-text");
    choose(&app, "themes-swatch-8");
    let before = wallpapers_sent(&app).len();
    choose(&app, "themes-own-picture");
    assert!(!app.borrow().picker_open(), "the picker stays shut");
    assert_eq!(state().get_picture_status(), "One moment: your color change is still being saved.");
    assert_eq!(focused(&app), "themes-own-picture");
    assert_eq!(wallpapers_sent(&app).len(), before, "nothing sent");

    // The change is in (the daemon answers with the colours sent): the picker opens.
    let sent = app
        .borrow()
        .sent()
        .into_iter()
        .filter_map(|m| match m {
            UiMessage::Theme(ThemeRequest::Save { skin }) => Some(*skin),
            _ => None,
        })
        .next_back()
        .expect("the color change");
    app.borrow_mut().receive(DaemonMessage::Skin {
        shell: sent.shell.clone(),
        skin: Some(Box::new(sent)),
        safe: false,
    });
    common::settle();
    choose(&app, "themes-own-picture");
    assert!(app.borrow().picker_open());
}

/// Review #10: while the file picker waits for a folder, only the folder
/// answer is the picker's; any other answer (here the theme code asked for
/// just before) is still handled by the screen.
fn other_answers_arrive_while_a_folder_is_awaited() {
    let replies = tenfoot_ui::link::offline::Replies::default();
    let app = tenfoot_ui::offline_app_with(Default::default(), common::SIZE, replies.clone()).expect("the window");
    common::settle();
    app.borrow_mut().show_view("themes", "");
    common::settle();
    let ui = app.borrow().ui().clone_strong();
    let state = || ui.global::<ThemesState>();

    // The theme code is asked for, and its answer is late ...
    replies.push("theme", vec![]);
    choose(&app, "themes-export");
    assert_eq!(app.borrow().sent().last(), Some(&UiMessage::Theme(ThemeRequest::Export)));
    // ... then the file picker asks for the places, and that answer is late too.
    replies.push("icons", vec![]);
    choose(&app, "themes-own-picture");
    assert!(app.borrow().picker_open(), "the picker is open, waiting");
    assert!(matches!(app.borrow().sent().last(), Some(UiMessage::Icons { .. })));

    // The theme code arrives first: the screen shows it.
    app.borrow_mut().receive(DaemonMessage::ThemeCode { code: "ABCD-EFGH".into() });
    common::settle();
    assert_eq!(state().get_code(), "ABCD-EFGH", "the code is shown, not swallowed by the waiting picker");

    // Then the folder: the picker shows it.
    let folder = tenfoot_ui::core::browser::sample_folder(launcher_core::icons::requests::BrowseWant::Picture, None);
    let reply =
        IconsReply::Folder { path: folder.path, parent: folder.parent, entries: folder.entries, more: folder.more };
    app.borrow_mut().receive(DaemonMessage::Icons { reply });
    common::settle();
    assert_eq!(entries(&app), ["Pictures", "USB stick (E:)"]);
    assert_eq!(focused(&app), "pick-entry-0");
}
