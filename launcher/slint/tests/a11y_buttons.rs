//! Every item a screen reader calls a button does something when chosen
//! (CONTRIBUTING.md rule 8): a line of text that only takes the focus so the remote
//! can scroll is read as text, not as a button that does nothing. Each
//! registered view is shown, and each enabled button on it is chosen as a
//! screen reader's "activate" does (a click on it), in a fresh copy of the
//! view; something must change: the screen, the focus,
//! the items, a message to the daemon, the keyboard, or what the screen says.
//! App tiles are left to the behaviour tests (choosing one opens the app), and
//! a code's Delete or Clear with nothing typed rightly does nothing.
//!
//!   cargo test -p tenfoot-ui --test a11y_buttons
//!
//! All of it takes a quarter of an hour; TENFOOT_ONLY=music walks one screen.

mod common;

use std::ops::ControlFlow;

use i_slint_core::accessibility::AccessibleStringProperty;
use i_slint_core::item_tree::ItemRc;
use i_slint_core::items::AccessibleRole;
use i_slint_core::window::WindowInner;
use launcher_core::protocol::{DaemonMessage, SessionState};
use slint::ComponentHandle;
use tenfoot_ui::Nav;
use tenfoot_ui::app::AppRc;

#[test]
fn a11y_buttons() {
    common::init();
    let app = common::app();
    let mut failures = Vec::new();
    let mut checked = 0;
    let only = std::env::var("TENFOOT_ONLY").unwrap_or_default();
    for (screen, view) in common::views().into_iter().filter(|(s, _)| only.is_empty() || *s == only) {
        let name = common::label(screen, view);
        show(&app, screen, view);
        for id in buttons(&app) {
            show(&app, screen, view);
            fresh(&app);
            if !common::focus(&app, &id) {
                continue;
            }
            checked += 1;
            let before = state(&app);
            app.borrow_mut().click(&id);
            common::settle();
            app.borrow_mut().pump();
            app.borrow_mut().refresh_focus(false);
            if state(&app) == before {
                failures.push(format!("{name}: {id} is said as a button but choosing it does nothing"));
            }
        }
    }
    assert!(
        checked > 100 || !only.is_empty() && checked > 0,
        "only {checked} buttons were chosen: the walk lost its way"
    );
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

fn show(app: &AppRc, screen: &str, view: &str) {
    common::show(app, screen, view, common::display(false, 1.0));
}

/// The button before leaves nothing behind: an app it was opening makes the
/// next OK wait, and its notice would hide that the same one came again.
fn fresh(app: &AppRc) {
    app.borrow_mut().receive(DaemonMessage::State { state: SessionState::Home });
    app.borrow().ui().global::<Nav>().set_notice("".into());
    common::settle();
}

/// The ids of the enabled, unchosen buttons the focus can reach.
fn buttons(app: &AppRc) -> Vec<String> {
    let reachable: Vec<String> = app.borrow().items().into_iter().map(|i| i.id).collect();
    let a = app.borrow();
    let root = ItemRc::new_root(WindowInner::from_pub(a.ui().window()).component());
    let prop = |item: &ItemRc, p| item.accessible_string_property(p).unwrap_or_default().to_string();
    let mut out = Vec::new();
    let _ = root.visit_descendants(|item| {
        let id = prop(item, AccessibleStringProperty::Id);
        if item.accessible_role() == AccessibleRole::Button
            && reachable.contains(&id)
            && prop(item, AccessibleStringProperty::Enabled) != "false"
            && prop(item, AccessibleStringProperty::Checked) != "true"
            && !id.starts_with("tile-")
            && !id.ends_with("-delete")
            && !id.ends_with("-clear")
            && !out.contains(&id)
        {
            out.push(id);
        }
        ControlFlow::<()>::Continue(())
    });
    out
}

/// What the viewer and the daemon could notice.
#[derive(PartialEq, Debug)]
struct State {
    screen: &'static str,
    focused: Option<String>,
    items: Vec<String>,
    sent: usize,
    keyboard: bool,
    said: Vec<String>,
}

fn state(app: &AppRc) -> State {
    let a = app.borrow();
    let root = ItemRc::new_root(WindowInner::from_pub(a.ui().window()).component());
    let prop = |item: &ItemRc, p| item.accessible_string_property(p).unwrap_or_default().to_string();
    let mut said = Vec::new();
    let _ = root.visit_descendants(|item| {
        if item.accessible_role() != AccessibleRole::None {
            said.push(format!(
                "{}|{}|{}|{}",
                prop(item, AccessibleStringProperty::Label),
                prop(item, AccessibleStringProperty::Value),
                prop(item, AccessibleStringProperty::Checked),
                prop(item, AccessibleStringProperty::Enabled)
            ));
        }
        ControlFlow::<()>::Continue(())
    });
    State {
        screen: a.current_screen(),
        focused: a.focused(),
        items: a.items().into_iter().map(|i| i.id).collect(),
        sent: a.sent().len(),
        keyboard: a.keyboard_open(),
        said,
    }
}
