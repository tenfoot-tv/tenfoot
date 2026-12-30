//! Races and glitches, each a named scenario on the model daemon of
//! tests/random (it answers like launcherd and loses what is sent while the
//! pipe is down): Home while an app starts, OK twice, OK on a second tile,
//! messages out of order, the pipe dropping mid-launch, rows removed under the
//! focus, a skin change mid-animation, text size changed deep in Settings,
//! the setup wizard with a daemon that never answers, a notice under
//! "Opening ...", voice results at odd moments. After each: one item focused, one ring, on screen, and the
//! rules of tests/random's `check`.
//!
//!   cargo test -p tenfoot-ui --test races

mod common;
mod random;

use std::time::Duration;

use i_slint_backend_testing::{ElementHandle, ElementQuery, mock_elapsed_time};
use launcher_core::protocol::{ConfigFile, DaemonMessage, SessionState, UiMessage};
use random::{Did, Rig};
use slint::ComponentHandle;
use slint::platform::Key;
use tenfoot_ui::Nav;
use tenfoot_ui::app::Options;
use tenfoot_ui::core::input::KeyPress;

#[test]
fn races() {
    common::init();
    home_while_an_app_starts();
    ok_twice_quickly_starts_one_app();
    ok_on_another_tile_while_one_starts();
    app_exited_before_state_app();
    a_later_video_never_shows_an_old_name();
    launch_failed_after_state_app();
    the_pipe_drops_mid_launch_and_comes_back();
    ok_with_no_daemon_says_so();
    the_pipe_drops_while_an_app_is_in_front();
    the_daemon_restarts_while_an_app_starts();
    config_changed_removes_the_focused_tile_and_its_row();
    the_tile_of_an_app_that_ended_is_gone();
    lavender_rows_rewritten_under_an_app_deep_in_a_long_row();
    pointer_home_ends_a_button_capture();
    a_skin_change_mid_animation();
    text_size_changes_deep_in_settings();
    setup_with_a_daemon_that_never_answers();
    a_notice_while_opening_is_up();
    the_app_library_list_changes_under_the_focus();
    a_button_capture_with_late_and_stray_messages();
    voice_results_at_odd_moments();
}

// ----- Helpers -----

fn rig() -> Rig {
    Rig::new(0, Options::default())
}

fn press(rig: &Rig, key: Key) {
    rig.app.borrow_mut().key(&KeyPress::key(key));
}

fn settle(rig: &Rig) {
    rig.settled();
}

fn ok(rig: &Rig, when: &str) {
    if let Err(e) = random::check(rig, &Did::default()) {
        panic!("{when}: {e} {}", random::context(rig));
    }
}

fn focused(rig: &Rig) -> String {
    rig.app.borrow().focused().unwrap_or_default()
}

fn focus(rig: &Rig, id: &str) {
    assert!(rig.app.borrow_mut().focus(id), "{id} can take the focus");
    settle(rig);
}

fn opening(rig: &Rig) -> String {
    rig.app.borrow().ui().global::<Nav>().get_opening().to_string()
}

fn notice(rig: &Rig) -> String {
    rig.app.borrow().ui().global::<Nav>().get_notice().to_string()
}

fn launches(rig: &Rig) -> usize {
    rig.model.borrow().sent.iter().filter(|m| matches!(m, UiMessage::Launch { .. })).count()
}

fn first_item(rig: &Rig) -> String {
    rig.app.borrow().items().first().map(|i| i.id.clone()).unwrap_or_default()
}

/// The first app tile of the sample-sized rows (row 0: app-0, app-1, app-2, Settings).
const TILE: &str = "tile-0-1";
const OTHER: &str = "tile-0-2";

// ----- Scenarios -----

/// Home after OK, before the daemon's `launching` arrived (it arrives late,
/// then the daemon closes the app): home, its first item, no overlay.
fn home_while_an_app_starts() {
    let r = rig();
    focus(&r, TILE);
    // The daemon is slow: nothing reaches the window until Home was pressed.
    r.model.borrow_mut().disconnect();
    press(&r, Key::Return);
    assert_ne!(opening(&r), "", "Opening ... from the click");
    press(&r, Key::Home);
    assert_eq!(opening(&r), "", "Home takes Opening ... away at once");
    // The late answers: launching, then the close Home asked for.
    r.model.borrow_mut().connected = true;
    r.model.borrow_mut().go(SessionState::Launching { app_id: "app-1".into() });
    r.app.borrow_mut().pump();
    r.model.borrow_mut().home_pressed();
    r.app.borrow_mut().pump();
    settle(&r);
    assert_eq!(opening(&r), "");
    assert_eq!(focused(&r), first_item(&r), "Home's rule: the first item");
    ok(&r, "after Home while an app started");
}

fn ok_twice_quickly_starts_one_app() {
    let r = rig();
    focus(&r, TILE);
    press(&r, Key::Return);
    press(&r, Key::Return);
    r.app.borrow_mut().key(&KeyPress::text(" "));
    settle(&r);
    assert_eq!(launches(&r), 1, "one launch for OK pressed three times");
    ok(&r, "after OK twice");
}

fn ok_on_another_tile_while_one_starts() {
    let r = rig();
    focus(&r, TILE);
    press(&r, Key::Return);
    press(&r, Key::RightArrow);
    press(&r, Key::Return);
    // The mouse too: a click on the other tile under the overlay.
    let other = r.app.borrow().items().into_iter().find(|i| i.id == OTHER).map(|i| i.rect.center());
    if let Some((x, y)) = other {
        let ui = r.app.borrow().ui().clone_strong();
        let at = slint::LogicalPosition::new(x, y);
        let left = slint::platform::PointerEventButton::Left;
        ui.window().dispatch_event(slint::platform::WindowEvent::PointerMoved { position: at });
        ui.window().dispatch_event(slint::platform::WindowEvent::PointerPressed { position: at, button: left });
        ui.window().dispatch_event(slint::platform::WindowEvent::PointerReleased { position: at, button: left });
    }
    settle(&r);
    assert_eq!(launches(&r), 1, "nothing else starts while one app starts");
    assert_eq!(focused(&r), TILE, "the focus stays on the tile that is starting");
    ok(&r, "after OK on another tile");
}

/// `appExited` before `state app` (the app died as its window appeared), then
/// returning and home: the focus is back on its tile, the window shown.
fn app_exited_before_state_app() {
    let r = rig();
    focus(&r, TILE);
    press(&r, Key::Return);
    let m = DaemonMessage::AppExited { app_id: "app-1".into(), code: Some(3) };
    r.model.borrow().say(m);
    r.app.borrow_mut().pump();
    assert_ne!(opening(&r), "", "still Opening ... until the daemon is on its way back");
    r.model.borrow_mut().go(SessionState::Returning);
    r.model.borrow_mut().go(SessionState::Home);
    r.app.borrow_mut().pump();
    settle(&r);
    assert_eq!(focused(&r), TILE, "the tile that ended has the focus");
    ok(&r, "after appExited before app");
}

/// A video's name is for that video only: after it ends, a video started from
/// elsewhere (launcherctl) never says the old file's name.
fn a_later_video_never_shows_an_old_name() {
    let r = rig();
    let path = r"C:\Videos\Holiday.mp4".into();
    r.app.borrow_mut().send(UiMessage::Files(launcher_core::protocol::FilesRequest::Open { path }));
    assert!(opening(&r).contains("Holiday"), "{}", opening(&r));
    r.model.borrow_mut().go(SessionState::Launching { app_id: launcher_core::protocol::VIDEO_APP.into() });
    let m = DaemonMessage::AppExited { app_id: launcher_core::protocol::VIDEO_APP.into(), code: Some(0) };
    r.model.borrow().say(m);
    r.model.borrow_mut().go(SessionState::Returning);
    r.model.borrow_mut().go(SessionState::Home);
    r.app.borrow_mut().pump();
    settle(&r);
    assert_eq!(opening(&r), "", "back home");
    r.model.borrow_mut().go(SessionState::Launching { app_id: launcher_core::protocol::VIDEO_APP.into() });
    r.app.borrow_mut().pump();
    assert!(!opening(&r).contains("Holiday"), "{}", opening(&r));
    ok(&r, "after a second video");
}

/// `launchFailed` after `state app`: a plain notice, and back on the tile.
fn launch_failed_after_state_app() {
    let r = rig();
    focus(&r, TILE);
    press(&r, Key::Return);
    r.model.borrow_mut().app_appears();
    r.app.borrow_mut().pump();
    assert!(!r.app.borrow().visible());
    let m = DaemonMessage::LaunchFailed { app_id: "app-1".into(), message: "It stopped.".into() };
    r.model.borrow().say(m);
    r.model.borrow_mut().go(SessionState::Returning);
    r.model.borrow_mut().go(SessionState::Home);
    r.app.borrow_mut().pump();
    settle(&r);
    assert_eq!(notice(&r), "It stopped.");
    assert_eq!(focused(&r), TILE);
    ok(&r, "after launchFailed after app");
}

/// OK just as the pipe drops, before the window hears of it: the launch is
/// lost (the pipe link drops what was sent without a daemon). When the pipe
/// is back, the daemon says `home`: the window must not stay on "Opening ..."
/// for ever.
fn the_pipe_drops_mid_launch_and_comes_back() {
    let r = rig();
    focus(&r, TILE);
    r.model.borrow_mut().disconnect();
    press(&r, Key::Return);
    assert_ne!(opening(&r), "");
    tenfoot_ui::app::link_changed(false);
    tenfoot_ui::app::link_changed(true);
    r.model.borrow_mut().reconnect();
    r.app.borrow_mut().pump();
    settle(&r);
    assert!(r.model.borrow().lost.iter().any(|m| matches!(m, UiMessage::Launch { .. })), "the launch was lost");
    assert!(
        r.model.borrow().sent.iter().filter(|m| matches!(m, UiMessage::Ready { .. })).count() >= 1,
        "ready went to the daemon"
    );
    assert_eq!(opening(&r), "", "no Opening ... after the daemon said home");
    assert_eq!(focused(&r), TILE, "back on the tile that did not open");
    ok(&r, "after the pipe dropped mid-launch");
    // A launch works again.
    press(&r, Key::Return);
    settle(&r);
    assert_eq!(r.model.borrow().state, SessionState::Launching { app_id: "app-1".into() });
    ok(&r, "launching again after the pipe came back");
}

/// OK while the window knows the daemon is gone (worst-case finding,
/// docs/testing.md): nobody can start the app, so no "Opening ..." that would
/// wait for ever, but a notice that says why; the focus stays on the tile.
fn ok_with_no_daemon_says_so() {
    let r = rig();
    focus(&r, TILE);
    r.model.borrow_mut().disconnect();
    tenfoot_ui::app::link_changed(false);
    press(&r, Key::Return);
    settle(&r);
    assert_eq!(opening(&r), "", "no Opening ... with nobody to open the app");
    assert_eq!(notice(&r), tenfoot_ui::app::NO_DAEMON_NOTICE);
    assert_eq!(focused(&r), TILE);
    assert!(
        !r.model.borrow().lost.iter().any(|m| matches!(m, UiMessage::Launch { .. })),
        "no launch sent into the void"
    );
    ok(&r, "after OK with no daemon");
    // The daemon is back: a launch works again.
    tenfoot_ui::app::link_changed(true);
    r.model.borrow_mut().reconnect();
    r.app.borrow_mut().pump();
    settle(&r);
    press(&r, Key::Return);
    settle(&r);
    assert_eq!(r.model.borrow().state, SessionState::Launching { app_id: "app-1".into() });
    ok(&r, "launching after the daemon came back");
}

/// The pipe drops while an app is in front and the app ends meanwhile: on
/// reconnection the daemon says `home`; the window shows, the heartbeat runs.
fn the_pipe_drops_while_an_app_is_in_front() {
    let r = rig();
    focus(&r, TILE);
    press(&r, Key::Return);
    r.model.borrow_mut().app_appears();
    r.app.borrow_mut().pump();
    settle(&r);
    assert!(!r.app.borrow().visible() && !r.app.borrow().heartbeat());
    r.model.borrow_mut().disconnect();
    tenfoot_ui::app::link_changed(false);
    r.model.borrow_mut().state = SessionState::Home;
    tenfoot_ui::app::link_changed(true);
    r.model.borrow_mut().reconnect();
    r.app.borrow_mut().pump();
    settle(&r);
    assert!(r.app.borrow().visible() && r.app.borrow().heartbeat());
    ok(&r, "after the pipe came back with the app gone");
}

fn the_daemon_restarts_while_an_app_starts() {
    let r = rig();
    focus(&r, TILE);
    press(&r, Key::Return);
    r.model.borrow_mut().disconnect();
    tenfoot_ui::app::link_changed(false);
    r.model.borrow_mut().state = SessionState::Booting;
    tenfoot_ui::app::link_changed(true);
    r.model.borrow_mut().reconnect();
    r.app.borrow_mut().pump();
    settle(&r);
    assert_eq!(r.model.borrow().state, SessionState::Home, "the new daemon went home on ready");
    ok(&r, "after the daemon restarted mid-launch");
}

/// The focused tile's app is removed, then its whole row, then every app.
fn config_changed_removes_the_focused_tile_and_its_row() {
    let r = Rig::new(4, Options::default()); // three rows of two
    focus(&r, "tile-2-1");
    // Rows 0-2 of two each -> one row of forty (row 2 gone).
    for (set, when) in [(2, "the focused row removed"), (0, "the focused tile removed"), (1, "every app removed")] {
        random::write_rows(&r.root, set);
        r.model.borrow().say(DaemonMessage::ConfigChanged { what: ConfigFile::Apps });
        r.app.borrow_mut().pump();
        settle(&r);
        ok(&r, when);
    }
    // Only Settings is left, and it works.
    assert_eq!(r.app.borrow().items().iter().filter(|i| i.id.starts_with("tile-")).count(), 1, "the Settings tile");
    ok(&r, "with no apps at all");
}

/// The row is reordered under the focus (Recently used, another device, a
/// late answer): the focus stays on the same app, so OK opens what the viewer
/// chose, not whatever slid into its place.
// Off until each home screen can say which app its focused tile shows: a
// lookup by row number goes wrong where a screen leaves out empty rows or
// repeats an app in Recently used (review of 20 December; backlog, Housekeeping).
#[allow(dead_code)]
fn a_row_reordered_under_the_focus_keeps_its_app() {
    let r = Rig::new(0, Options::default()); // one row: app-0, app-1, app-2
    focus(&r, TILE); // app-1
    let paths = launcher_core::config::ConfigPaths::new(&r.root);
    let mut rows: launcher_core::apps::RowsFile =
        launcher_core::config::read_json(&paths.rows_file()).expect("rows.json").expect("rows.json exists");
    rows.rows[0].apps = vec!["app-2".into(), "app-0".into(), "app-1".into()];
    launcher_core::config::write_json(&paths.rows_file(), &rows).expect("rows.json");
    r.model.borrow().say(DaemonMessage::ConfigChanged { what: ConfigFile::Apps });
    r.app.borrow_mut().pump();
    settle(&r);
    ok(&r, "after the row was reordered");
    press(&r, Key::Return);
    let launched = r.model.borrow().sent.iter().rev().find_map(|m| match m {
        UiMessage::Launch { app_id } => Some(app_id.clone()),
        _ => None,
    });
    assert_eq!(launched.as_deref(), Some("app-1"), "OK opens the app that had the focus");
}

/// An app ends by itself after its tile was removed while it ran (code-
/// quality review #8): the focus goes to the first item, as Home's rule,
/// not wherever the lost tile's place happened to be.
fn the_tile_of_an_app_that_ended_is_gone() {
    let r = Rig::new(4, Options::default()); // three rows of two
    focus(&r, "tile-2-1");
    press(&r, Key::Return);
    settle(&r);
    r.model.borrow_mut().app_appears();
    r.app.borrow_mut().pump();
    settle(&r);
    random::write_rows(&r.root, 0); // one row of three: row 2 is gone
    r.model.borrow().say(DaemonMessage::ConfigChanged { what: ConfigFile::Apps });
    r.app.borrow_mut().pump();
    settle(&r);
    r.model.borrow_mut().app_ends();
    r.app.borrow_mut().pump();
    settle(&r);
    assert_eq!(focused(&r), first_item(&r), "the first item, the tile being gone");
    ok(&r, "after an app whose tile is gone ended");
}

/// Lavender, the focus deep in a long row, and the rows rewritten (the soak
/// found it after a reconnection on a shell since removed): the row's apps are
/// made again, the focused one already focused, and the row must still scroll
/// to it.
fn lavender_rows_rewritten_under_an_app_deep_in_a_long_row() {
    let r = Rig::new(2, Options::default()); // forty apps in one row
    r.model.borrow().say(DaemonMessage::Skin { shell: "lavender".into(), skin: None, safe: false });
    r.app.borrow_mut().pump();
    settle(&r);
    focus(&r, "tile-0-20");
    ok(&r, "deep in Lavender's long row");
    random::write_rows(&r.root, 2);
    r.model.borrow().say(DaemonMessage::ConfigChanged { what: ConfigFile::Apps });
    r.app.borrow_mut().pump();
    settle(&r);
    assert_eq!(focused(&r), "tile-0-20");
    ok(&r, "after the rows were rewritten under it");
    r.model.borrow().say(DaemonMessage::Skin { shell: "one-row".into(), skin: None, safe: false });
    r.app.borrow_mut().pump();
    settle(&r);
}

/// The mouse's Home button while the Buttons screen waits for a press (the
/// soak found it): Home always goes home, from the mouse too.
fn pointer_home_ends_a_button_capture() {
    for (scale, lite) in [(1.0, false), (1.25, true)] {
        let r = rig();
        r.model.borrow().say(DaemonMessage::Display { text_scale: scale, reduce_motion: lite, lite });
        r.app.borrow_mut().pump();
        r.app.borrow_mut().open("buttons", "capture");
        settle(&r);
        r.model.borrow().say(DaemonMessage::Notice { message: "The app closed before it opened.".into() });
        r.app.borrow_mut().pump();
        settle(&r);
        assert_eq!(r.app.borrow().current_screen(), "buttons");
        let did = random::run(&r, &random::Op::PointerHome);
        settle(&r);
        assert!(did.home, "the mouse's Home button is there ({scale}x, lite {lite})");
        if let Err(e) = random::check(&r, &did) {
            panic!("the mouse's Home during a capture ({scale}x, lite {lite}): {e} {}", random::context(&r));
        }
    }
}

/// A skin (and shell) change arrives 50 ms into a focus move and a row slide.
fn a_skin_change_mid_animation() {
    let r = Rig::new(2, Options::default()); // forty apps: the row slides
    for shell in ["dock", "one-row", "no-dock", "lavender", "app-grid", "one-row"] {
        for _ in 0..6 {
            press(&r, Key::RightArrow);
        }
        press(&r, Key::DownArrow);
        mock_elapsed_time(Duration::from_millis(50));
        slint::platform::update_timers_and_animations();
        r.model.borrow().say(DaemonMessage::Skin { shell: shell.into(), skin: None, safe: shell == "lavender" });
        r.app.borrow_mut().pump();
        settle(&r);
        ok(&r, &format!("after a skin change to {shell} mid-animation"));
    }
}

/// Text size from 1x to 2x and back while deep in Settings (the focused item
/// near the bottom): it stays focused and on screen.
fn text_size_changes_deep_in_settings() {
    let r = rig();
    r.app.borrow_mut().show_view("settings", "general");
    settle(&r);
    for _ in 0..12 {
        press(&r, Key::DownArrow);
        settle(&r);
    }
    let deep = focused(&r);
    for scale in [2.0, 1.0, 1.75, 1.25] {
        r.model.borrow().say(DaemonMessage::Display { text_scale: scale, reduce_motion: false, lite: false });
        r.app.borrow_mut().pump();
        settle(&r);
        assert_eq!(focused(&r), deep, "the same item keeps the focus at {scale}x");
        ok(&r, &format!("after the text size became {scale}x deep in Settings"));
    }
}

/// Every text on screen (labels included), for looking for a message.
fn texts(rig: &Rig) -> Vec<String> {
    let ui = rig.app.borrow().ui().clone_strong();
    ElementQuery::from_root(&ui)
        .match_descendants()
        .find_all()
        .iter()
        .filter_map(ElementHandle::accessible_label)
        .map(|s| s.to_string())
        .filter(|s| !s.is_empty())
        .collect()
}

/// `--setup` with a daemon that never answers: after the wizard's timeouts it
/// shows a plain message instead of waiting silently, and still has one focus.
fn setup_with_a_daemon_that_never_answers() {
    let r = Rig::new(0, Options { setup: true, ..Options::default() });
    r.model.borrow_mut().slow_setup = true;
    // Back to the wizard's start, now with the silent daemon.
    r.app.borrow_mut().show_view("setup", "");
    settle(&r);
    // Once a known finding (docs/testing.md): while the wizard waits for its
    // saved progress it showed no item at all. It now offers to leave setup.
    assert!(!r.app.borrow().items().is_empty(), "the loading view has an item to focus");
    ok(&r, "the setup wizard waiting for the daemon");
    // Past the 30 s timeout of every request but installs and self-tests.
    for _ in 0..35 {
        mock_elapsed_time(Duration::from_secs(1));
        slint::platform::update_timers_and_animations();
        r.app.borrow_mut().pump();
    }
    settle(&r);
    assert_eq!(r.app.borrow().current_screen(), "setup");
    let all = texts(&r);
    // Setup keeps asking for its saved progress (it never saves over answers
    // it did not get), and says so plainly.
    let plain = all.iter().any(|t| t.contains("not answering") || t.contains("did not answer"));
    assert!(plain, "a plain message after the timeouts; on screen: {all:?}");
    ok(&r, "the setup wizard after the daemon never answered");
    // Moving on still works.
    press(&r, Key::DownArrow);
    press(&r, Key::Return);
    settle(&r);
    ok(&r, "moving on in the wizard after the timeouts");
}

/// "Add an app" with a daemon that answers late: the library first shows
/// nothing, then the whole list; the focus goes deep into it, then a late
/// answer with a short list removes the focused entry, the text size jumps to
/// 2x, an app is added and the rows change. One focus, on screen, throughout.
fn the_app_library_list_changes_under_the_focus() {
    use launcher_core::catalog::Catalog;
    use launcher_core::protocol::CatalogReply;
    let r = rig();
    r.app.borrow_mut().show_view("add-app", "");
    settle(&r);
    ok(&r, "the app library before the daemon answered");
    let list = Catalog::builtin();
    let results = |n: usize| DaemonMessage::Catalog {
        reply: CatalogReply::Results { entries: list.entries.iter().take(n).cloned().collect(), installed: vec![] },
    };
    r.model
        .borrow()
        .say(DaemonMessage::Catalog { reply: CatalogReply::Categories { categories: list.categories.clone() } });
    r.model.borrow().say(results(list.entries.len()));
    settle(&r);
    focus(&r, "add-entry-30");
    ok(&r, "deep in the app library");
    r.model.borrow().say(results(2));
    settle(&r);
    ok(&r, "after a late answer removed the focused entry");
    r.model.borrow().say(results(list.entries.len()));
    settle(&r);
    focus(&r, "add-entry-25");
    r.model.borrow().say(DaemonMessage::Display { text_scale: 2.0, reduce_motion: false, lite: false });
    settle(&r);
    assert_eq!(focused(&r), "add-entry-25", "the same entry keeps the focus at 2x");
    ok(&r, "after the text size became 2x in the app library");
    r.model.borrow().say(DaemonMessage::AppAdded { ok: true, app_id: Some("x".into()), message: "Added.".into() });
    r.model.borrow().say(DaemonMessage::ConfigChanged { what: ConfigFile::Apps });
    settle(&r);
    ok(&r, "after an app was added and the rows changed");
    r.model.borrow().say(DaemonMessage::Display { text_scale: 1.0, reduce_motion: false, lite: false });
    settle(&r);
}

/// The Buttons screen listening for a button while the daemon is slow: the
/// map arrives late, a stray release and a mouse press arrive, the text size
/// jumps to 2x, the pressed button arrives, then a capture is ended by Home
/// and a press that comes after it changes nothing. One focus throughout.
fn a_button_capture_with_late_and_stray_messages() {
    use launcher_core::buttons::InputFile;
    use launcher_core::protocol::{RawPress, SetupEvent};
    let raw = |device: &str, button: &str, released: bool| DaemonMessage::SetupEvent {
        event: SetupEvent::RawPress {
            press: RawPress { device_id: device.into(), button: button.into(), action: None, released },
        },
    };
    let r = rig();
    r.app.borrow_mut().show_view("buttons", "");
    settle(&r);
    ok(&r, "the Buttons screen before the daemon answered");
    focus(&r, "buttons-action-7");
    press(&r, Key::Return);
    settle(&r);
    assert_eq!(focused(&r), "buttons-cancel", "listening");
    r.model.borrow().say(DaemonMessage::Buttons { file: InputFile::default(), ok: true, message: None });
    r.model.borrow().say(raw("keyboard", "key:116", true));
    r.model.borrow().say(raw("mouse", "left", false));
    r.model.borrow().say(DaemonMessage::Display { text_scale: 2.0, reduce_motion: false, lite: false });
    settle(&r);
    assert_eq!(focused(&r), "buttons-cancel", "still listening after stray messages");
    ok(&r, "listening for a button at 2x");
    r.model.borrow().say(raw("keyboard", "key:116", false));
    settle(&r);
    assert_eq!(focused(&r), "buttons-action-7", "back on the row");
    ok(&r, "after the button was recorded");
    press(&r, Key::Return);
    settle(&r);
    press(&r, Key::Home);
    settle(&r);
    r.model.borrow().say(raw("keyboard", "key:117", false));
    settle(&r);
    assert_eq!(r.app.borrow().current_screen(), r.app.borrow().home_screen());
    ok(&r, "home after Home ended a capture");
    r.model.borrow().say(DaemonMessage::Display { text_scale: 1.0, reduce_motion: false, lite: false });
    settle(&r);
}

/// A notice that arrives while "Opening ..." covers the screen is drawn over it.
fn a_notice_while_opening_is_up() {
    let r = rig();
    focus(&r, TILE);
    r.model.borrow_mut().disconnect();
    press(&r, Key::Return);
    r.model.borrow_mut().connected = true;
    settle(&r);
    let ui = r.app.borrow().ui().clone_strong();
    let before = ui.window().take_snapshot().expect("a frame");
    r.model.borrow().say(DaemonMessage::Notice { message: random::NOTICES[1].into() });
    r.app.borrow_mut().pump();
    settle(&r);
    let after = ui.window().take_snapshot().expect("a frame");
    let changed = before.as_slice().iter().zip(after.as_slice()).filter(|(a, b)| a != b).count();
    assert_eq!(notice(&r), random::NOTICES[1]);
    assert!(changed > 1_000, "the notice is hidden under Opening ... ({changed} pixels changed)");
    // Home clears the overlay; the notice is still there to read.
    press(&r, Key::Home);
    r.model.borrow_mut().home_pressed();
    r.app.borrow_mut().pump();
    settle(&r);
    ok(&r, "after Home with a notice up");
}

/// Voice to text: the daemon's listening and results arrive while the user
/// keeps moving, deep in Settings, over a voice view and after Home. The
/// overlay never takes the focus, OK and Back go to the microphone while it
/// listens, and a late result still does one thing.
fn voice_results_at_odd_moments() {
    use launcher_core::protocol::{UiMessage, VoiceRequest, VoiceState};
    use tenfoot_ui::Voice;
    let say = |r: &Rig, state: VoiceState| {
        r.model.borrow().say(DaemonMessage::Voice { state });
        r.app.borrow_mut().pump();
        settle(r);
    };
    let phase = |r: &Rig| r.app.borrow().ui().global::<Voice>().get_phase().to_string();
    let sent_voice = |r: &Rig| {
        r.model
            .borrow()
            .sent
            .iter()
            .filter_map(|m| if let UiMessage::Voice(v) = m { Some(v.clone()) } else { None })
            .collect::<Vec<_>>()
    };
    let r = rig();
    focus(&r, TILE);
    say(&r, VoiceState::Listening { hold: false });
    assert!(r.app.borrow().listening());
    assert_eq!(phase(&r), "listening");
    assert_eq!(focused(&r), TILE, "the overlay leaves the focus where it was");
    ok(&r, "listening on home");
    press(&r, Key::RightArrow);
    settle(&r);
    assert_eq!(focused(&r), OTHER, "arrows still move while listening");
    press(&r, Key::Return);
    settle(&r);
    assert_eq!(sent_voice(&r).last(), Some(&VoiceRequest::Stop), "OK stops listening");
    assert_eq!(opening(&r), "", "OK while listening opens nothing");
    say(&r, VoiceState::Recognizing);
    // The result arrives deep in Settings: the words are not a field's, so
    // "go home" goes home.
    r.app.borrow_mut().show_view("settings", "general");
    settle(&r);
    for _ in 0..6 {
        press(&r, Key::DownArrow);
        settle(&r);
    }
    say(&r, VoiceState::Heard { text: "Go home.".into() });
    assert_eq!(phase(&r), "heard");
    assert_eq!(r.app.borrow().current_screen(), r.app.borrow().home_screen(), "go home went home");
    ok(&r, "after a late \"go home\"");
    // Listening over the Voice settings view; Back cancels, it does not leave.
    r.app.borrow_mut().show_view("settings", "voice");
    settle(&r);
    say(&r, VoiceState::Listening { hold: true });
    press(&r, Key::Escape);
    settle(&r);
    assert_eq!(sent_voice(&r).last(), Some(&VoiceRequest::Cancel), "Back cancels listening");
    assert_eq!(r.app.borrow().current_screen(), "settings", "Back while listening stays on the screen");
    say(&r, VoiceState::Idle);
    assert_eq!(phase(&r), "");
    ok(&r, "the voice view after a cancel");
    // Home while listening cancels and goes home; a stray result after that
    // (an app name) opens one app at most.
    say(&r, VoiceState::Listening { hold: false });
    press(&r, Key::Home);
    settle(&r);
    assert_eq!(sent_voice(&r).last(), Some(&VoiceRequest::Cancel), "Home cancels listening");
    say(&r, VoiceState::Failed { message: "Nothing was heard. Try again, a little closer to the microphone.".into() });
    assert_eq!(phase(&r), "failed");
    ok(&r, "a failure shown on home");
    say(&r, VoiceState::Idle);
}
