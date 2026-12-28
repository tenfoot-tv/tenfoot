//! A finger on a phone's screen: pages and rows follow it, the focus stays, and a key brings the focus back into view.

mod common;

use tenfoot_ui::Focus;
use tenfoot_ui::app::{AppRc, Options};
use tenfoot_ui::core::pull::Axis;
use tenfoot_ui::core::walk;

use launcher_core::protocol::Action;
use slint::ComponentHandle;

const PHONE: (u32, u32) = (390, 844);

fn phone(screen: &str, view: &str) -> AppRc {
    let app = tenfoot_ui::offline_app(Options { own_row: true, ..Options::default() }, PHONE).expect("the window");
    common::show(&app, screen, view, common::display(false, 1.0));
    common::settle();
    app
}

fn at(app: &AppRc, id: &str) -> (f32, f32) {
    let app = app.borrow();
    let item = walk::focusable_items(app.ui()).into_iter().find(|i| i.id == id).unwrap_or_else(|| panic!("no {id}"));
    (item.rect.x, item.rect.y)
}

#[test]
fn a_page_follows_the_finger_and_a_key_brings_the_focus_back() {
    common::init();
    let app = phone("settings", "list");
    let scroll = |app: &AppRc| app.borrow().ui().global::<Focus>().get_scroll_y();
    app.borrow_mut().touched(true);
    assert!(app.borrow_mut().pull_start(Axis::Y, 200.0, 500.0));
    assert!(!app.borrow_mut().pull_by(-5.0), "it is at the top");
    let focused = app.borrow().ui().global::<Focus>().get_focused();
    assert!(app.borrow_mut().pull_by(137.0));
    assert_eq!(scroll(&app), 137.0);
    while app.borrow_mut().pull_by(400.0) {}
    let end = scroll(&app);
    assert!(end > 400.0, "{end}");
    app.borrow_mut().pull_end();
    common::settle();
    assert_eq!(scroll(&app), end, "it stays where the finger left it");
    assert_eq!(app.borrow().ui().global::<Focus>().get_focused(), focused);
    app.borrow_mut().action(Action::Down);
    common::settle();
    assert!(scroll(&app) < end);
}

#[test]
fn a_row_follows_the_finger_on_every_home_screen_that_slides() {
    common::init();
    for screen in ["living-room", "one-row", "pop-sticker", "rainy-window", "split-horizon", "nebula"] {
        let app = phone(screen, "");
        let mut rows = tenfoot_ui::data::sample_rows();
        let tiles = rows[0].tiles.clone();
        rows[0].tiles.extend(tiles.iter().cycle().take(12).cloned());
        app.borrow_mut().set_rows_for_test(rows);
        common::settle();
        let (x, y) = at(&app, "tile-0-1");
        app.borrow_mut().touched(true);
        assert!(app.borrow_mut().pull_start(Axis::X, x + 10.0, y + 10.0), "{screen}");
        assert!(app.borrow_mut().pull_by(30.0), "{screen}");
        common::settle();
        assert!(app.borrow_mut().pull_by(20.0), "{screen}");
        common::settle();
        let now = at(&app, "tile-0-1");
        assert!((x - now.0 - 50.0).abs() < 1.0 && (y - now.1).abs() < 1.0, "{screen}: {x},{y} went to {now:?}");
        app.borrow_mut().pull_end();
        common::settle();
        assert!((at(&app, "tile-0-1").0 - now.0).abs() < 1.0, "{screen}: it stays where the finger left it");
    }
}

#[test]
fn a_finger_that_rests_on_a_tile_moves_nothing() {
    common::init();
    let app = phone("living-room", "");
    let focused = |app: &AppRc| app.borrow().ui().global::<Focus>().get_focused();
    let before = focused(&app);
    app.borrow_mut().touched(true);
    app.borrow_mut().hover("tile-1-0");
    assert_eq!(focused(&app), before);
    app.borrow_mut().touched(false);
    app.borrow_mut().hover("tile-1-0");
    assert_eq!(focused(&app), "tile-1-0");
}

/// The browser's page passes this on to a screen reader (launcher/web/page/daemon/reader.js).
#[test]
fn a_screen_says_what_is_on_it() {
    use tenfoot_ui::core::walk::Kind;
    common::init();
    let app = phone("living-room", "");
    let told = app.borrow().told();
    let focused = told.items.iter().find(|i| i.id == told.focused).expect("the focused item");
    assert_eq!((focused.kind, focused.enabled), (Kind::Button, true));
    assert!(!focused.label.is_empty());
    for item in &told.items {
        assert!(!item.label.is_empty() && !item.label.starts_with("tenfoot-"), "{item:?}");
    }
    let app = phone("settings", "general");
    assert!(app.borrow().told().items.iter().any(|i| i.checked == Some(true)));
}
