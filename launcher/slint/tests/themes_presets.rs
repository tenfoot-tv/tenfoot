//! Ready-made colours (plan, "More themes"): three sets per home screen in
//! Themes, chosen with one press, saved like the colour editor's Save
//! (`theme save`, the daemon writes it, like any colour change); the set in use shows as chosen and
//! "Reset" brings the screen's own colours back. Offline link, remote only.
//!
//!   cargo test -p tenfoot-ui --test themes_presets

mod common;

use launcher_core::protocol::{Action, DaemonMessage, ThemeRequest, UiMessage};
use launcher_core::skin::SkinV1;
use slint::{ComponentHandle, Model};
use tenfoot_ui::ThemesState;
use tenfoot_ui::app::AppRc;
use tenfoot_ui::link::offline::Replies;

#[test]
fn themes_presets() {
    common::init();
    a_set_is_chosen_with_one_press();
    each_screen_has_its_own_sets();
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

fn saved(app: &AppRc) -> Vec<SkinV1> {
    app.borrow()
        .sent()
        .into_iter()
        .filter_map(|m| match m {
            UiMessage::Theme(ThemeRequest::Save { skin }) => Some(*skin),
            _ => None,
        })
        .collect()
}

fn sets(app: &AppRc) -> Vec<String> {
    let list = app.borrow().ui().global::<ThemesState>().get_presets();
    list.iter().map(|c| format!("{} {}", c.value, c.label)).collect()
}

fn chosen(app: &AppRc) -> String {
    app.borrow().ui().global::<ThemesState>().get_preset().to_string()
}

fn open(app: &AppRc) {
    app.borrow_mut().show_view("themes", "");
    common::settle();
}

fn a_set_is_chosen_with_one_press() {
    let app = common::app();
    open(&app);
    assert_eq!(sets(&app), ["midnight Midnight", "ember Ember", "high-contrast High contrast"]);
    assert_eq!(chosen(&app), "", "the screen's own colors are no set");

    choose(&app, "themes-preset-ember");
    let sent = saved(&app);
    assert_eq!(sent.len(), 1, "one press saves");
    assert_eq!(sent[0].name, "Dock: Ember");
    assert_eq!(sent[0].colors.background.as_str(), "#1a100b");
    assert_eq!(chosen(&app), "ember", "the daemon's answer shows it chosen");
    assert_eq!(focused(&app), "themes-preset-ember", "the focus stays on it");
    let preview = app.borrow().ui().global::<ThemesState>().get_caption().to_string();
    assert!(!preview.contains("not saved"), "{preview}");

    // Reset brings the screen's own colours back: no set is chosen.
    choose(&app, "themes-reset");
    assert!(app.borrow().sent().iter().any(|m| matches!(m, UiMessage::Theme(ThemeRequest::ResetShell { .. }))));
    assert_eq!(chosen(&app), "");
}

fn each_screen_has_its_own_sets() {
    let app = common::app();
    app.borrow_mut().set_home("lavender");
    common::settle();
    open(&app);
    assert_eq!(sets(&app), ["deep-violet Deep violet", "rose-dusk Rose dusk", "high-contrast High contrast"]);
    choose(&app, "themes-preset-rose-dusk");
    let sent = saved(&app);
    assert_eq!(sent.last().map(|s| s.shell.as_str()), Some("lavender"));
    assert_eq!(sent.last().map(|s| s.name.as_str()), Some("Lavender: Rose dusk"));
    assert_eq!(chosen(&app), "rose-dusk");

    // Split, Pop Sticker, Rainy Window, Split Horizon, Discover Rail, Crossbar and Nebula: their own colours stay the default, the sets are options.
    for (shell, name, want, pick, saved_as) in [
        (
            "split",
            "Split",
            &["deep-sea Deep sea", "golden-hour Golden hour", "high-contrast High contrast"][..],
            "golden-hour",
            "Split: Golden hour",
        ),
        (
            "pop-sticker",
            "Pop Sticker",
            &["bubblegum Bubblegum", "mint-paper Mint paper", "high-contrast High contrast"][..],
            "mint-paper",
            "Pop Sticker: Mint paper",
        ),
        (
            "rainy-window",
            "Rainy Window",
            &["lamplight Lamplight", "blue-hour Blue hour", "high-contrast High contrast"][..],
            "blue-hour",
            "Rainy Window: Blue hour",
        ),
        (
            "split-horizon",
            "Split Horizon",
            &["evergreen Evergreen", "charcoal Charcoal", "high-contrast High contrast"][..],
            "charcoal",
            "Split Horizon: Charcoal",
        ),
        (
            "discover-rail",
            "Discover Rail",
            &["midnight-tide Midnight", "warm-ember Ember", "high-contrast High contrast"][..],
            "warm-ember",
            "Discover Rail: Ember",
        ),
        (
            "crossbar",
            "Crossbar",
            &[
                "ember Ember",
                "gold Gold",
                "moss Moss",
                "lagoon Lagoon",
                "ocean Ocean",
                "slate Slate",
                "rose Rose",
                "graphite Graphite",
                "high-contrast High contrast",
            ][..],
            "ocean",
            "Crossbar: Ocean",
        ),
        (
            "nebula",
            "Nebula",
            &["green-lights Green lights", "violet-sky Violet sky", "high-contrast High contrast"][..],
            "violet-sky",
            "Nebula: Violet sky",
        ),
        (
            "blue-bar",
            "Blue Bar",
            &[
                "soft-blue Soft blue",
                "silver-bar Silver",
                "emerald-bar Emerald",
                "ruby-bar Ruby",
                "violet-bar Violet",
                "amber-bar Amber",
                "high-contrast High contrast",
            ][..],
            "silver-bar",
            "Blue Bar: Silver",
        ),
        (
            "estuary",
            "Estuary",
            &["estuary-charcoal Charcoal", "estuary-green Green", "high-contrast High contrast"][..],
            "estuary-green",
            "Estuary: Green",
        ),
    ] {
        let app = common::app();
        app.borrow_mut().set_home(shell);
        common::settle();
        open(&app);
        assert_eq!(sets(&app), want, "{name}");
        assert_eq!(chosen(&app), "", "{name}: its own colors are no set");
        choose(&app, &format!("themes-preset-{pick}"));
        let sent = saved(&app);
        assert_eq!(sent.last().map(|s| s.shell.as_str()), Some(shell));
        assert_eq!(sent.last().map(|s| s.name.as_str()), Some(saved_as));
        assert_eq!(chosen(&app), pick, "{name}");
    }
}

// ----- Colours apply at once, with an Undo (owner, 12 December 2026) -----

const CHANGED: &str = "Colors changed. Undo puts them back.";
const UNDONE: &str = "Your colors are back to how they were.";
const SAFE: &str = "Colors can be changed once safe mode ends.";
const NEW_LOOK: &str = "The new look is in use, with its own colors, settings and widgets.";

fn status(app: &AppRc) -> String {
    app.borrow().ui().global::<ThemesState>().get_status().to_string()
}

fn can_undo(app: &AppRc) -> bool {
    app.borrow().ui().global::<ThemesState>().get_can_undo()
}

/// The text role's colour as the editor shows it.
fn shown_text_colour(app: &AppRc) -> String {
    let rows = app.borrow().ui().global::<ThemesState>().get_role_rows();
    let item = rows.iter().flat_map(|r| r.items.iter().collect::<Vec<_>>()).find(|i| i.key == "text").expect("text");
    format!("{:?}", item.colour)
}

fn themes_with(replies: &Replies) -> AppRc {
    common::init();
    let app = tenfoot_ui::offline_app_with(Default::default(), common::SIZE, replies.clone()).expect("the window");
    common::settle();
    open(&app);
    app
}

/// A colour picked is sent at once and used once the daemon has it; there is
/// no Save button.
#[test]
fn a_colour_is_used_as_soon_as_it_is_picked() {
    let app = themes_with(&Replies::default());
    let items: Vec<String> = app.borrow().items().into_iter().map(|i| i.id).collect();
    assert!(!items.iter().any(|id| id == "themes-save"), "no Save button: {items:?}");
    assert!(!can_undo(&app), "nothing to undo yet");
    choose(&app, "themes-role-text");
    choose(&app, "themes-swatch-8");
    assert_eq!(saved(&app).len(), 1, "sent as it was picked");
    assert_eq!(status(&app), CHANGED);
    assert!(can_undo(&app));
}

/// Undo brings back the colours Themes opened with, after any number of changes.
#[test]
fn undo_brings_back_the_colours_themes_opened_with() {
    let app = themes_with(&Replies::default());
    let opened = shown_text_colour(&app);
    choose(&app, "themes-role-text");
    choose(&app, "themes-swatch-8");
    choose(&app, "themes-lighter");
    choose(&app, "themes-role-background");
    choose(&app, "themes-swatch-3");
    choose(&app, "themes-undo");
    // The look's own colours: `theme reset` brings them back (no copy saved).
    assert!(app.borrow().sent().iter().any(|m| matches!(m, UiMessage::Theme(ThemeRequest::Reset))));
    assert_eq!(shown_text_colour(&app), opened, "the opening colors");
    assert_eq!(status(&app), UNDONE);
    assert!(!can_undo(&app), "nothing left to undo");
    assert_ne!(focused(&app), "", "the focus stays on the screen");
}

/// Quick presses do not flood the daemon: while one change waits for its
/// answer, only the latest colours go next, once that answer is in.
#[test]
fn quick_changes_send_the_latest_after_each_answer() {
    let replies = Replies::default();
    let app = themes_with(&replies);
    replies.push("theme", vec![]);
    choose(&app, "themes-role-text");
    choose(&app, "themes-swatch-8");
    let first = saved(&app);
    assert_eq!(first.len(), 1);
    let picked = shown_text_colour(&app);
    choose(&app, "themes-lighter");
    choose(&app, "themes-lighter");
    assert_eq!(saved(&app).len(), 1, "nothing more while the first waits");
    assert_ne!(shown_text_colour(&app), picked, "the editor shows the latest pick");
    // The first answer arrives: the latest colours go next (one more message).
    let sent = first[0].clone();
    app.borrow_mut().receive(DaemonMessage::Skin {
        shell: sent.shell.clone(),
        skin: Some(Box::new(sent)),
        safe: false,
    });
    common::settle();
    let all = saved(&app);
    assert_eq!(all.len(), 2, "the latest colors, once");
    assert_ne!(all[1].colors, all[0].colors);
    assert_eq!(status(&app), CHANGED);
}

/// The link dropped while a change waited: the change is lost and the
/// screen shows the colours in use, not the lost ones.
#[test]
fn a_change_lost_with_the_link_shows_the_colours_in_use() {
    let replies = Replies::default();
    let app = themes_with(&replies);
    let in_use = shown_text_colour(&app);
    replies.push("theme", vec![]);
    choose(&app, "themes-role-text");
    choose(&app, "themes-swatch-8");
    app.borrow_mut().link_lost();
    common::settle();
    app.borrow_mut().receive(DaemonMessage::Skin { shell: "dock".into(), skin: None, safe: false });
    common::settle();
    assert!(status(&app).starts_with("That change was not made"), "{}", status(&app));
    assert_eq!(shown_text_colour(&app), in_use, "the colors in use, not the lost ones");
}

/// A skin that is not the one sent (a reconnect, another change) does not
/// answer the change; the one sent does.
#[test]
fn only_the_colours_sent_answer_a_change() {
    let replies = Replies::default();
    let app = themes_with(&replies);
    replies.push("theme", vec![]);
    choose(&app, "themes-role-text");
    choose(&app, "themes-swatch-8");
    app.borrow_mut().receive(DaemonMessage::Skin { shell: "dock".into(), skin: None, safe: false });
    common::settle();
    assert_ne!(status(&app), CHANGED, "not the answer");
    let sent = saved(&app).pop().expect("the change");
    app.borrow_mut().receive(DaemonMessage::Skin {
        shell: sent.shell.clone(),
        skin: Some(Box::new(sent)),
        safe: false,
    });
    common::settle();
    assert_eq!(status(&app), CHANGED);
}

/// A refused change shows the daemon's words and the colours in use.
#[test]
fn a_refused_change_shows_the_colours_in_use() {
    let replies = Replies::default();
    let app = themes_with(&replies);
    let in_use = shown_text_colour(&app);
    replies.push("theme", vec![DaemonMessage::ThemeError { message: "The colors could not be saved.".into() }]);
    choose(&app, "themes-role-text");
    choose(&app, "themes-swatch-8");
    assert_eq!(status(&app), "The colors could not be saved.");
    assert_eq!(shown_text_colour(&app), in_use);
}

/// Safe theme mode shows its own look whatever is saved, so colours cannot
/// be changed there (the editor would show the safe colours, not the saved
/// ones): a pick says so and sends nothing, and there is nothing to undo.
#[test]
fn colours_wait_for_safe_theme_mode_to_end() {
    let app = themes_with(&Replies::default());
    app.borrow_mut().receive(DaemonMessage::Skin { shell: "dock".into(), skin: None, safe: true });
    common::settle();
    choose(&app, "themes-role-text");
    choose(&app, "themes-swatch-8");
    choose(&app, "themes-preset-ember");
    assert!(saved(&app).is_empty(), "nothing is sent in safe theme mode");
    assert_eq!(status(&app), SAFE);
    assert!(!can_undo(&app));
}

/// Review, 12 December 2026: a pick made while the look's own picture comes
/// back keeps the new picture and its highlight colour (only the picked
/// colour is the person's change).
#[test]
fn a_pick_never_undoes_a_new_picture() {
    let replies = Replies::default();
    let app = themes_with(&replies);
    // The person's own picture is in use.
    let mut own = launcher_core::theme::safe_skin("dock");
    let looks_own = own.wallpaper.reference.clone();
    own.name = "Dock (my colors)".into();
    own.wallpaper.reference = "user:holiday.jpg".into();
    app.borrow_mut().receive(DaemonMessage::Skin {
        shell: "dock".into(),
        skin: Some(Box::new(own.clone())),
        safe: false,
    });
    common::settle();
    replies.push("theme", vec![]);
    choose(&app, "themes-look-picture");
    choose(&app, "themes-role-text");
    choose(&app, "themes-swatch-8");
    assert!(saved(&app).is_empty(), "the pick waits for the picture");
    // The picture's answer: the look's own picture and an auto-picked highlight.
    let mut pictured = own.clone();
    pictured.wallpaper.reference = looks_own.clone();
    pictured.colors.accent = launcher_core::skin::HexColor::parse("#ff8800").unwrap();
    app.borrow_mut().receive(DaemonMessage::Skin {
        shell: "dock".into(),
        skin: Some(Box::new(pictured.clone())),
        safe: false,
    });
    common::settle();
    let sent = saved(&app).pop().expect("the pick goes after the picture");
    assert_eq!(sent.wallpaper.reference, looks_own, "the new picture stays");
    assert_eq!(sent.colors.accent, pictured.colors.accent, "its highlight stays");
    assert_ne!(sent.colors.text, pictured.colors.text, "the picked color is in");
}

/// A pick made while a theme code is made goes once the code is in.
#[test]
fn a_pick_waiting_for_another_answer_is_sent_after_it() {
    let replies = Replies::default();
    let app = themes_with(&replies);
    replies.push("theme", vec![]);
    choose(&app, "themes-export");
    choose(&app, "themes-role-text");
    choose(&app, "themes-swatch-8");
    assert!(saved(&app).is_empty(), "the pick waits for the code");
    app.borrow_mut().receive(DaemonMessage::ThemeCode { code: "TVL2-ABCD".into() });
    common::settle();
    assert_eq!(saved(&app).len(), 1, "the pick goes once the code is in");
}

/// A look chosen while a colour change waits goes after it: the change's
/// answer is not taken for the new look's, and Undo works on the new look.
#[test]
fn a_look_chosen_during_a_change_goes_after_it() {
    let replies = Replies::default();
    let app = themes_with(&replies);
    replies.push("theme", vec![]);
    choose(&app, "themes-role-text");
    choose(&app, "themes-swatch-8");
    let shell_sent =
        |app: &AppRc| app.borrow().sent().iter().any(|m| matches!(m, UiMessage::Theme(ThemeRequest::Shell { .. })));
    choose(&app, "themes-shell-lavender");
    assert!(!shell_sent(&app), "the look waits for the change");
    let sent = saved(&app).pop().expect("the change");
    app.borrow_mut().receive(DaemonMessage::Skin {
        shell: sent.shell.clone(),
        skin: Some(Box::new(sent)),
        safe: false,
    });
    common::settle();
    assert!(shell_sent(&app), "the look goes after the change's answer");
    assert_eq!(status(&app), NEW_LOOK, "said once the new look is in");
    assert_eq!(app.borrow().home_screen(), "lavender");
    choose(&app, "themes-role-text");
    choose(&app, "themes-swatch-8");
    assert!(can_undo(&app), "Undo works on the new look");
}

/// Leaving Themes while a pick waits: it is still sent once the change in
/// flight is answered (the person saw it).
#[test]
fn a_pick_waiting_when_themes_is_left_is_still_sent() {
    let replies = Replies::default();
    let app = themes_with(&replies);
    replies.push("theme", vec![]);
    choose(&app, "themes-role-text");
    choose(&app, "themes-swatch-8");
    choose(&app, "themes-lighter");
    let first = saved(&app);
    assert_eq!(first.len(), 1);
    app.borrow_mut().show_view("settings", "");
    common::settle();
    let sent = first[0].clone();
    app.borrow_mut().receive(DaemonMessage::Skin {
        shell: sent.shell.clone(),
        skin: Some(Box::new(sent)),
        safe: false,
    });
    common::settle();
    assert_eq!(saved(&app).len(), 2, "the waiting pick still goes");
}

/// A screen reader hears every confirmation: two changes in a row do not
/// show the same words, so the second is announced too.
#[test]
fn every_change_is_said() {
    let app = themes_with(&Replies::default());
    choose(&app, "themes-role-text");
    choose(&app, "themes-swatch-8");
    let first = status(&app);
    choose(&app, "themes-lighter");
    let second = status(&app);
    assert!(first.starts_with("Colors changed") && second.starts_with("Colors changed"), "{first} / {second}");
    assert_ne!(first, second, "the second change is announced too");
}

/// Undo when Themes opened on the look's own colours goes back to them
/// (`theme reset`), instead of saving a copy named "(my colors)".
#[test]
fn undo_to_the_looks_own_colours_saves_no_copy() {
    let app = themes_with(&Replies::default());
    choose(&app, "themes-role-text");
    choose(&app, "themes-swatch-8");
    let saves = saved(&app).len();
    choose(&app, "themes-undo");
    assert_eq!(saved(&app).len(), saves, "no copy of the look's own colors is saved");
    assert!(app.borrow().sent().iter().any(|m| matches!(m, UiMessage::Theme(ThemeRequest::Reset))));
    assert_eq!(status(&app), UNDONE);
    assert!(!can_undo(&app));
}

/// One text size (owner, 12 December 2026): Themes has no text size of its
/// own, and a theme that still carries one (an older file or code) does not
/// change how big the text is: only Settings, General does.
#[test]
fn a_theme_has_no_text_size_of_its_own() {
    common::init();
    let app = tenfoot_ui::offline_app(Default::default(), common::SIZE).expect("the window");
    common::settle();
    open(&app);
    let items: Vec<String> = app.borrow().items().into_iter().map(|i| i.id).collect();
    assert!(!items.iter().any(|id| id.starts_with("themes-text-")), "no text size in Themes: {items:?}");

    let scale = || app.borrow().ui().global::<tenfoot_ui::Tokens>().get_text_scale();
    let before = scale();
    let mut big = launcher_core::theme::safe_skin("dock");
    big.text_scale = 1.5;
    app.borrow_mut().receive(DaemonMessage::Skin { shell: "dock".into(), skin: Some(Box::new(big)), safe: false });
    common::settle();
    assert_eq!(scale(), before, "the theme's own size is not applied");
}
