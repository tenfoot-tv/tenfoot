//! What a screen reader is told on the screens added on 11 December 2026
//! (CONTRIBUTING.md rule 8, the accessibility review): a pair of choices says
//! chosen or not on both, an item that can't be used now says so, a line of
//! notes is text rather than a button, and Themes' status line is read aloud
//! when it changes. Read from Slint's item tree, as the focus walk does.
//!
//!   cargo test -p tenfoot-ui --test a11y_screens

mod common;

use std::ops::ControlFlow;

use i_slint_core::accessibility::AccessibleStringProperty;
use i_slint_core::item_tree::ItemRc;
use i_slint_core::items::AccessibleRole;
use i_slint_core::window::WindowInner;
use slint::{ComponentHandle, ModelRc, SharedString, VecModel};
use tenfoot_ui::app::AppRc;
use tenfoot_ui::{ComputerState, NowPlaying, ThemesState, UpdatesState};

#[test]
fn a11y_screens() {
    common::init();
    let app = common::app();
    the_row_order_says_both_states(&app);
    a_button_that_waits_says_unavailable(&app);
    notes_are_text_not_buttons(&app);
    the_picture_status_is_read_aloud(&app);
    the_song_progress_is_said(&app);
    the_rail_marks_only_the_open_section(&app);
}

/// The design audit (12 December): on the list of sections the rail said
/// "General, you are here" because General had the focus. You are on the
/// overview, so nothing is marked; in a section, that section is.
fn the_rail_marks_only_the_open_section(app: &AppRc) {
    let here = |app: &AppRc| said(app, |_, label| label.ends_with(", you are here")).map(|s| s.label);
    app.borrow_mut().show_view("settings", "list");
    common::settle();
    assert!(common::focus(app, "settings-general"));
    common::settle();
    assert_eq!(here(app), None, "the overview marks no section");
    app.borrow_mut().show_view("settings", "general");
    common::settle();
    assert_eq!(here(app).as_deref(), Some("General, you are here"));
}

/// What a screen reader gets for one element: its role and one property.
struct Said {
    role: AccessibleRole,
    label: String,
    checkable: String,
    checked: String,
    enabled: String,
    live: String,
    value: String,
}

/// The first element whose accessible id (focus id) or label matches.
fn said(app: &AppRc, matches: impl Fn(&str, &str) -> bool) -> Option<Said> {
    let a = app.borrow();
    let root = ItemRc::new_root(WindowInner::from_pub(a.ui().window()).component());
    let prop = |item: &ItemRc, p| item.accessible_string_property(p).unwrap_or_default().to_string();
    root.visit_descendants(|item| {
        let id = prop(item, AccessibleStringProperty::Id);
        let label = prop(item, AccessibleStringProperty::Label);
        if matches(&id, &label) {
            return ControlFlow::Break(Said {
                role: item.accessible_role(),
                label,
                checkable: prop(item, AccessibleStringProperty::Checkable),
                checked: prop(item, AccessibleStringProperty::Checked),
                enabled: prop(item, AccessibleStringProperty::Enabled),
                live: prop(item, AccessibleStringProperty::LiveRegion),
                value: prop(item, AccessibleStringProperty::Value),
            });
        }
        ControlFlow::Continue(())
    })
}

fn by_id(app: &AppRc, id: &str) -> Said {
    said(app, |i, _| i == id).unwrap_or_else(|| panic!("{id} is on the screen"))
}

fn the_row_order_says_both_states(app: &AppRc) {
    app.borrow_mut().show_view("icons", "row");
    common::settle();
    let own = by_id(app, "icons-row-order-own");
    let used = by_id(app, "icons-row-order-used");
    assert_eq!(own.checkable, "true", "In your own order is a choice");
    assert_eq!(used.checkable, "true", "Most used first is a choice, also when not chosen");
    assert_ne!(own.checked, used.checked, "one of the two is chosen: {} / {}", own.checked, used.checked);
}

fn a_button_that_waits_says_unavailable(app: &AppRc) {
    app.borrow_mut().show_view("settings", "computer");
    common::settle();
    let ui = app.borrow().ui().clone_strong();
    ui.global::<ComputerState>().set_idle(true);
    common::settle();
    assert_eq!(by_id(app, "computer-check").enabled, "true", "Check again can be used");
    ui.global::<ComputerState>().set_idle(false);
    common::settle();
    let check = by_id(app, "computer-check");
    assert_eq!(check.enabled, "false", "while an install runs, Check again says it is unavailable");
    assert_eq!(check.role, AccessibleRole::Button);
    ui.global::<ComputerState>().set_idle(true);
    common::settle();
}

fn notes_are_text_not_buttons(app: &AppRc) {
    app.borrow_mut().show_view("settings", "whats-new");
    common::settle();
    let ui = app.borrow().ui().clone_strong();
    let lines: Vec<SharedString> = vec!["Rows your way.".into(), "A Recently used row.".into()];
    ui.global::<UpdatesState>().set_this_lines(ModelRc::new(VecModel::from(lines)));
    common::settle();
    let line = by_id(app, "whatsnew-this-0");
    assert_eq!(line.role, AccessibleRole::Text, "a line of notes is read as text");
    assert!(line.label.starts_with("Rows your way."), "it says the line: {}", line.label);
    assert!(common::focus(app, "whatsnew-this-1"), "the lines still take the focus, so the remote scrolls");
}

fn the_picture_status_is_read_aloud(app: &AppRc) {
    app.borrow_mut().show_view("themes", "");
    common::settle();
    let ui = app.borrow().ui().clone_strong();
    let words = "One moment: your color change is still being saved.";
    ui.global::<ThemesState>().set_picture_status(words.into());
    common::settle();
    let status = said(app, |_, label| label == words).expect("the status line is on the screen");
    assert_eq!(status.role, AccessibleRole::Text);
    assert_eq!(status.live, "polite", "a change of status is read aloud");
    ui.global::<ThemesState>().set_picture_status("".into());
    common::settle();
}

fn the_song_progress_is_said(app: &AppRc) {
    common::show(app, "lavender", "now-playing", common::display(false, 1.0));
    let ui = app.borrow().ui().clone_strong();
    let song = ui.global::<NowPlaying>();
    song.set_playing(false);
    song.set_since_ms(0);
    song.set_position_ms(60_000);
    song.set_duration_ms(200_000);
    common::settle();
    let words = "How far the song has played";
    let line = said(app, |_, label| label == words).expect("Lavender's progress line is on the screen");
    assert_eq!(line.role, AccessibleRole::ProgressIndicator, "the progress line is a progress indicator");
    assert_eq!(line.value, "30%", "it says how far: {}", line.value);
}
