//! Held keys and a resting mouse (reviews of 18 December 2026: emil-design-eng
//! #1-#3, apple-design #1). A held arrow on a keyboard or remote steps at the
//! gamepad's pace, not at the system's key repeat; OK and Back act once per
//! press; rows keep still under a mouse that rests on a lower row, until a
//! click brings it into place. Input is driven from inside the program.
//!
//!   cargo test -p tenfoot-ui --test held_keys

mod common;

use launcher_core::protocol::UiMessage;
use slint::platform::{Key, PointerEventButton, WindowEvent};
use slint::{ComponentHandle, LogicalPosition};
use tenfoot_ui::Focus;
use tenfoot_ui::app::AppRc;
use tenfoot_ui::core::input::KeyPress;

#[test]
fn held_keys() {
    common::init();
    let app = common::one_row_app();
    a_held_arrow_does_not_race_ahead(&app);
    a_held_back_closes_one_screen(&app);
    rows_keep_still_under_a_resting_mouse(&app);
}

fn focused(app: &AppRc) -> String {
    app.borrow().focused().unwrap_or_default()
}

fn center_of(app: &AppRc, id: &str) -> Option<LogicalPosition> {
    let item = app.borrow().items().into_iter().find(|i| i.id == id)?;
    let (x, y) = item.rect.center();
    Some(LogicalPosition::new(x, y))
}

fn dispatch(app: &AppRc, event: WindowEvent) {
    let ui = app.borrow().ui().clone_strong();
    ui.window().dispatch_event(event);
    common::settle();
}

/// Windows repeats a held key about every 33 ms; the first steps inside the
/// gamepad's 400 ms delay are dropped, so the focus moves once.
fn a_held_arrow_does_not_race_ahead(app: &AppRc) {
    common::show(app, "one-row", "", common::display(false, 1.0));
    let start = focused(app);
    app.borrow_mut().key(&KeyPress::key(Key::RightArrow));
    let after_press = focused(app);
    assert_ne!(after_press, start, "the press moves at once");
    for _ in 0..5 {
        assert!(app.borrow_mut().key(&KeyPress::key(Key::RightArrow).repeated()), "the repeat is still ours");
    }
    common::settle();
    assert_eq!(focused(app), after_press, "repeats inside the delay do not move the focus");
}

/// A slow press on Back: its repeats do not step out of another screen.
fn a_held_back_closes_one_screen(app: &AppRc) {
    common::show(app, "settings", "code", common::display(false, 1.0));
    for _ in 0..5 {
        app.borrow_mut().key(&KeyPress::key(Key::Escape).repeated());
    }
    common::settle();
    assert_eq!(app.borrow().current_screen(), "settings", "a repeated Back does nothing");
    app.borrow_mut().key(&KeyPress::key(Key::Escape));
    common::settle();
    assert_eq!(app.borrow().current_screen(), "one-row", "the press closes Settings");
}

/// Hovering a tile on the row below focuses it but does not glide the rows
/// under the pointer; a click then brings that row into place and opens it.
fn rows_keep_still_under_a_resting_mouse(app: &AppRc) {
    // More rows than the screen holds, on the home screen that shows them all.
    let sample = tenfoot_ui::data::sample_rows().remove(0);
    let rows = (0..12).map(|n| {
        let mut row = sample.clone();
        row.id = format!("row-{n}");
        row.tiles.iter_mut().for_each(|t| t.id += &format!("-{n}"));
        row
    });
    app.borrow_mut().set_rows_for_test(rows.collect());
    common::show(app, "app-grid", "", common::display(false, 1.0));
    let first_row = focused(app);
    let row_of = |id: &str| id.split('-').nth(1).map(str::to_owned);
    let items = app.borrow().items();
    let Some(lower) = items
        .iter()
        .filter(|i| i.id.starts_with("tile-") && row_of(&i.id) != row_of(&first_row))
        .filter(|i| i.rect.center().1 < common::SIZE.1 as f32)
        .max_by(|a, b| a.rect.center().1.total_cmp(&b.rect.center().1))
        .map(|i| i.id.clone())
    else {
        panic!("no tile on a lower row shows on the home screen");
    };
    let at = center_of(app, &lower).expect("the lower tile");
    dispatch(app, WindowEvent::PointerMoved { position: at });
    app.borrow_mut().refresh_focus(false);
    assert_eq!(focused(app), lower, "hover focuses the tile");
    let ui = app.borrow().ui().clone_strong();
    assert!(ui.global::<Focus>().get_resting(), "the mouse rests");
    let still = center_of(app, &lower).expect("the lower tile");
    assert!((still.y - at.y).abs() < 1.0, "the rows stayed under the pointer ({} -> {})", at.y, still.y);
    // A small movement over the same tile changes nothing.
    dispatch(app, WindowEvent::PointerMoved { position: LogicalPosition::new(at.x + 2.0, at.y + 2.0) });
    assert_eq!(focused(app), lower, "the focus stays on the tile under the pointer");

    // A key ends the rest: the rows glide to the focused row.
    app.borrow_mut().key(&KeyPress::key(Key::LeftArrow));
    common::settle();
    assert!(!ui.global::<Focus>().get_resting(), "a key ends the rest");
    app.borrow_mut().refresh_focus(false);
    let moved = center_of(app, &lower).map(|p| p.y).expect("the lower tile");
    assert!((moved - at.y).abs() >= 1.0, "after a key the focused row comes into place ({} -> {moved})", at.y);

    // The click chooses the tile under the pointer and ends the rest.
    common::show(app, "app-grid", "", common::display(false, 1.0));
    let at = center_of(app, &lower).expect("the lower tile");
    let launches = |app: &AppRc| app.borrow().sent().iter().filter(|m| matches!(m, UiMessage::Launch { .. })).count();
    let before = launches(app);
    dispatch(app, WindowEvent::PointerMoved { position: at });
    assert!(ui.global::<Focus>().get_resting(), "the mouse rests again");
    dispatch(app, WindowEvent::PointerPressed { position: at, button: PointerEventButton::Left });
    dispatch(app, WindowEvent::PointerReleased { position: at, button: PointerEventButton::Left });
    assert!(!ui.global::<Focus>().get_resting(), "a click ends the rest");
    let chosen = launches(app) == before + 1 || app.borrow().current_screen() != "app-grid";
    assert!(chosen, "the click chose {lower}");
    app.borrow_mut().key(&KeyPress::key(Key::Home));
    common::settle();
}
