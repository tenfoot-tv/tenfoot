//! Motion that has to arrive together or not at all (motion reviews of
//! 18 December 2026): an arrow at the end of a row is silent, the player wakes
//! quickly and goes calm slowly, nothing moves behind the screensaver, a
//! notice leaves at its own size, and a Living Room focus move lands as one
//! gesture (the face, the rows and the header on the focus clock); "Less
//! movement" stops the slides but keeps the fades. The clock
//! is mocked, so the checks read the screen part-way through a move.
//!
//!   cargo test -p tenfoot-ui --test motion

mod common;

use std::time::Duration;

use i_slint_backend_testing::{ElementHandle, ElementQuery, mock_elapsed_time};
use launcher_core::protocol::{Action, DaemonMessage};
use slint::ComponentHandle;
use tenfoot_ui::app::AppRc;
use tenfoot_ui::sounds::Sound;
use tenfoot_ui::{CrossbarState, Nav, PlayerState, RainyWindowState, ScreensaverState};

/// Lets this much of the mocked clock pass.
fn step(ms: u64) {
    mock_elapsed_time(Duration::from_millis(ms));
    slint::platform::update_timers_and_animations();
}

fn focused(app: &AppRc) -> String {
    app.borrow().focused().unwrap_or_default()
}

/// The focusable item with this id, where it is drawn now (mid-move too).
fn item(app: &AppRc, id: &str) -> ElementHandle {
    let wanted = id.to_string();
    ElementQuery::from_root(app.borrow().ui())
        .match_descendants()
        .match_predicate(move |e| e.accessible_id().is_some_and(|i| i == wanted.as_str()))
        .find_first()
        .unwrap_or_else(|| panic!("{id} is on the screen"))
}

fn element(app: &AppRc, element_id: &str) -> ElementHandle {
    ElementHandle::find_by_element_id(app.borrow().ui(), element_id)
        .next()
        .unwrap_or_else(|| panic!("{element_id} is on the screen"))
}

fn home(app: &AppRc, shell: &str) {
    {
        let mut a = app.borrow_mut();
        a.set_display(common::display(false, 1.0));
        a.set_home(shell);
        a.show_view(shell, "");
    }
    common::settle();
    app.borrow_mut().refresh_focus(false);
    app.borrow_mut().action(Action::Home);
    common::settle();
    app.borrow_mut().refresh_focus(false);
}

fn act(app: &AppRc, action: Action) {
    app.borrow_mut().action(action);
    common::settle();
    app.borrow_mut().refresh_focus(false);
}

/// One test: the mocked clock is shared, so the checks run one after another.
#[test]
fn motion() {
    common::init();
    let app = &common::one_row_app();
    an_arrow_at_the_end_of_a_row_is_silent(app);
    the_player_wakes_quickly_and_goes_calm_slowly(app);
    the_waves_and_the_rain_rest_under_the_screensaver(app);
    a_notice_leaves_at_its_own_size(app);
    a_focus_move_lands_as_one(app);
    less_movement_keeps_the_fades(app);
}

// ----- Sounds -----

fn sounds_on(app: &AppRc) {
    app.borrow_mut().receive(DaemonMessage::UiSettings {
        on_screen_keyboard: Default::default(),
        home_widgets: Default::default(),
        code_asks: Default::default(),
        show_now_playing: false,
        ui_sounds: true,
        screen_mode: Some(launcher_core::config::ScreenMode::SharedPc),
    });
    common::settle();
}

/// A move sound means the focus moved: at the end of a row the press is silent.
fn an_arrow_at_the_end_of_a_row_is_silent(app: &AppRc) {
    home(app, "one-row");
    sounds_on(app);
    let played = || app.borrow().sounds.played().len();
    // To the row's first tile: Left until the focus stays.
    let mut last = focused(app);
    for _ in 0..30 {
        act(app, Action::Left);
        let now = focused(app);
        if now == last {
            break;
        }
        last = now;
    }
    let before = played();
    act(app, Action::Left);
    assert_eq!(focused(app), last, "the end of the row");
    assert_eq!(played(), before, "nothing moved, so nothing sounds");
    act(app, Action::Right);
    assert_ne!(focused(app), last, "Right moves");
    assert_eq!(played(), before + 1, "the move sounds");
    assert_eq!(app.borrow().sounds.played().last(), Some(&Sound::Side));
}

// ----- The player -----

fn the_player_wakes_quickly_and_goes_calm_slowly(app: &AppRc) {
    home(app, "one-row");
    app.borrow_mut().open("player", "");
    app.borrow_mut().pump();
    common::settle();
    app.borrow_mut().refresh_focus(false);
    assert_eq!(app.borrow().current_screen(), "player");
    let song_y = || element(app, "PlayerScreen::song").absolute_position().y;
    let awake = song_y();

    // Going calm (8 s without a key) takes half a second.
    app.borrow().ui().global::<PlayerState>().set_calm(true);
    let _ = song_y();
    step(220);
    let part_way = song_y();
    common::settle();
    let calm = song_y();
    assert!((calm - awake).abs() > 20.0, "calm, the song moves down ({awake} -> {calm})");
    assert!((part_way - calm).abs() > 1.0, "after 220 ms going calm is still on its way ({part_way}, {calm})");

    // Waking answers a key: back in place within the screen clock (200 ms).
    app.borrow_mut().action(Action::Ok);
    assert!(!app.borrow().ui().global::<PlayerState>().get_calm(), "OK wakes it");
    let _ = song_y();
    step(220);
    let woken = song_y();
    assert!((woken - awake).abs() < 0.5, "after 220 ms the song is back ({woken}, {awake})");
}

// ----- The screensaver -----

/// Nothing moves behind the screensaver: Crossbar's waves and Rainy Window's
/// rain rest while it shows, as the moving backgrounds already do.
fn the_waves_and_the_rain_rest_under_the_screensaver(app: &AppRc) {
    let ui = app.borrow().ui().clone_strong();
    let saver = |on: bool| {
        ui.global::<ScreensaverState>().set_active(on);
        common::settle();
    };

    home(app, "crossbar");
    ui.global::<CrossbarState>().set_waves("moving".into());
    common::settle();
    let breath = || ui.global::<CrossbarState>().get_breath();
    let before = breath();
    step(200);
    assert_ne!(breath(), before, "the waves move while nothing covers them");
    saver(true);
    let resting = breath();
    step(500);
    assert_eq!(breath(), resting, "the waves rest under the screensaver");
    saver(false);

    home(app, "rainy-window");
    ui.global::<RainyWindowState>().set_rain(true);
    common::settle();
    let rain = || ElementHandle::find_by_element_type_name(&ui, "RainLayer").count();
    assert!(rain() > 0, "the rain falls");
    saver(true);
    assert_eq!(rain(), 0, "the rain rests under the screensaver");
    saver(false);
    assert!(rain() > 0, "and falls again after it");
}

// ----- Notices -----

/// A notice fades out at the size it came in with; it does not shrink to an
/// empty pill first.
fn a_notice_leaves_at_its_own_size(app: &AppRc) {
    for (shell, id) in [
        ("one-row", "OneRowScreen::notice"),
        ("dock", "OpenCards::notice"),
        ("no-dock", "OpenCards::notice"),
        ("app-grid", "OpenCards::notice"),
    ] {
        home(app, shell);
        let ui = app.borrow().ui().clone_strong();
        let nav = || ui.global::<Nav>();
        nav().set_notice("YouTube did not open.".into());
        common::settle();
        let shown = element(app, id);
        let width = shown.size().width;
        assert!(shown.computed_opacity() > 0.99, "{shell}: the notice shows");
        nav().set_notice("".into());
        let _ = element(app, id).computed_opacity();
        step(50);
        let leaving = element(app, id);
        let opacity = leaving.computed_opacity();
        assert!(opacity > 0.0 && opacity < 1.0, "{shell}: it fades ({opacity})");
        assert!(
            (leaving.size().width - width).abs() < 0.5,
            "{shell}: it keeps its size while it fades ({width} -> {})",
            leaving.size().width
        );
        common::settle();
        assert!(element(app, id).computed_opacity() < 0.01, "{shell}: then it is gone");
    }
}

// ----- One focus move, one gesture -----

/// Reads every tile face, as a drawn frame would: a fade starts from a value
/// that has been seen.
fn seen(app: &AppRc) {
    for face in ElementHandle::find_by_element_id(app.borrow().ui(), "Tile::face") {
        let _ = face.computed_opacity();
    }
}

/// The face of the tile at the centre of this item's rectangle.
fn face_of(app: &AppRc, id: &str) -> ElementHandle {
    let tile = item(app, id);
    let (p, s) = (tile.absolute_position(), tile.size());
    let (cx, cy) = (p.x + s.width / 2.0, p.y + s.height / 2.0);
    ElementHandle::find_by_element_id(app.borrow().ui(), "Tile::face")
        .find(|f| {
            let (fp, fs) = (f.absolute_position(), f.size());
            cx >= fp.x && cx <= fp.x + fs.width && cy >= fp.y && cy <= fp.y + fs.height
        })
        .unwrap_or_else(|| panic!("the face of {id}"))
}

fn a_focus_move_lands_as_one(app: &AppRc) {
    common::two_rows(app);
    home(app, "one-row");

    // The newly focused face brightens on the focus clock, with its growth
    // and shadow, instead of jumping first.
    seen(app);
    app.borrow_mut().action(Action::Right);
    let to = focused(app);
    let _ = face_of(app, &to).computed_opacity();
    step(50);
    let mid = face_of(app, &to).computed_opacity();
    assert!(mid < 0.995, "50 ms in, the face is still brightening ({mid})");
    common::settle();
    assert!(face_of(app, &to).computed_opacity() > 0.995, "then it is fully lit");

    // Down from the first row: the rows travel on the focus clock (150 ms),
    // and the header is gone before they pass under it (100 ms).
    act(app, Action::Home);
    let header = || element(app, "OneRowScreen::header").computed_opacity();
    assert!(header() > 0.5, "the header shows on the first row");
    app.borrow_mut().action(Action::Down);
    // The frame after the key: the screen reports where the focused row is.
    step(0);
    let to = focused(app);
    let y = || item(app, &to).absolute_position().y;
    let _ = (y(), header());
    step(101);
    assert!(header() < 0.01, "after 100 ms the header is gone ({})", header());
    step(49);
    let at_150 = y();
    common::settle();
    let rest = y();
    assert!((at_150 - rest).abs() < 0.5, "the rows land with the focus at 150 ms ({at_150}, {rest})");

    // Up: the header waits while the rows leave its place, then lands with them.
    app.borrow_mut().action(Action::Up);
    step(0);
    let _ = header();
    step(40);
    assert!(header() < 0.01, "40 ms in, the header still waits ({})", header());
    step(111);
    assert!(header() > 0.5, "at 150 ms it is back ({})", header());
}

/// "Less movement" stops what slides, not what fades: the rows jump to the
/// focused row at once, and the focused face still brightens softly.
fn less_movement_keeps_the_fades(app: &AppRc) {
    home(app, "one-row");
    app.borrow_mut().set_display(tenfoot_ui::skin::Display { reduce_motion: true, ..common::display(false, 1.0) });
    common::settle();
    app.borrow_mut().refresh_focus(false);

    seen(app);
    app.borrow_mut().action(Action::Right);
    let to = focused(app);
    let _ = face_of(app, &to).computed_opacity();
    step(50);
    let mid = face_of(app, &to).computed_opacity();
    assert!(mid < 0.995, "the face still fades in ({mid})");
    common::settle();

    app.borrow_mut().action(Action::Down);
    step(0);
    let to = focused(app);
    let y = || item(app, &to).absolute_position().y;
    let _ = y();
    step(1);
    let at_once = y();
    common::settle();
    assert!((at_once - y()).abs() < 0.5, "the rows jump at once ({at_once}, {})", y());
}
