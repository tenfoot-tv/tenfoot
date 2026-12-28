//! The Blue Bar home screen (the classic media-centre home, 1:1) with the
//! remote: Home lands on the first word, in the middle; Left and Right turn
//! the bar and go round; Up goes to Search, the shelf and the floor; Down to
//! the buttons, the floor and the shelf; OK on a word goes to its shelf;
//! Back goes to the word; nothing has a ring in the default focus style and
//! everything has one in the others. `every_place_is_the_originals` holds
//! the layout to the original's numbers (1 unit = 1.5 px at 1080p). The shell
//! contract test covers the rest.
//!
//!   cargo test -p tenfoot-ui --test blue_bar
//!
//! `blue_bar_pictures` (ignored) draws it with DEMO data for comparing with
//! the original. Pictures go to shots/slint/blue-bar/ or `TENFOOT_SHOTS_DIR`.
//!
//!   cargo test -p tenfoot-ui --test blue_bar -- --ignored

mod common;
mod random;

use std::path::{Path, PathBuf};

use i_slint_backend_testing::ElementHandle;
use launcher_core::protocol::{self, Action, DaemonMessage, MediaRequest, UiMessage};
use slint::{ComponentHandle, Model};
use tenfoot_ui::app::{AppRc, Options};
use tenfoot_ui::sounds::Sound;
use tenfoot_ui::{BlueBarState, HomeData, NowPlaying};

const SHELL: &str = "blue-bar";
const SEARCH: &str = "blue-bar-search";
const STAR: &str = "blue-bar-star";
const POWER: &str = "blue-bar-power";

fn word(i: usize) -> String {
    format!("blue-bar-menu-{i}")
}

fn sub(i: usize) -> String {
    format!("blue-bar-sub-{i}")
}

const ROWS: &[(&str, &[&str])] = &[
    ("Movies", &["YouTube", "Jellyfin", "The Roku Channel", "Netflix"]),
    ("TV Shows", &["Plex", "Tubi"]),
    ("Music", &["Spotify"]),
    ("Games", &["Steam", "Moonlight", "RetroArch", "Heroic", "Xbox", "GOG", "Itch"]),
];

fn act(app: &AppRc, action: Action) {
    app.borrow_mut().action(action);
    common::settle();
    app.borrow_mut().refresh_focus(false);
}

fn focused(app: &AppRc) -> String {
    app.borrow().focused().unwrap_or_default()
}

fn state<T>(app: &AppRc, read: impl Fn(&BlueBarState) -> T) -> T {
    let a = app.borrow();
    read(&a.ui().global::<BlueBarState>())
}

fn on_blue_bar(app: &AppRc, text: f64, lite: bool) {
    {
        let mut a = app.borrow_mut();
        a.set_display(common::display(lite, text));
        a.set_home(SHELL);
    }
    common::settle();
    app.borrow_mut().refresh_focus(false);
    act(app, Action::Home);
}

/// An item's place in the original's units.
fn place(app: &AppRc, id: &str) -> [f32; 4] {
    let a = app.borrow();
    let r = a.items().iter().find(|i| i.id == id).map(|i| i.rect).unwrap_or_else(|| panic!("{id} is on the screen"));
    [r.x, r.y, r.width, r.height].map(|v| v / 1.5)
}

#[test]
fn blue_bar_with_the_remote() {
    common::init();
    let rig = random::Rig::named(ROWS, Options::default());
    let app = &rig.app;
    for (text, lite) in [(1.0, false), (1.0, true), (1.5, false), (2.0, false)] {
        on_blue_bar(app, text, lite);
        let what = format!("{text}x{}", if lite { " lite" } else { "" });
        assert_eq!(focused(app), word(0), "{what}: Home lands on the first word");
        assert_eq!(state(app, |s| s.get_cards().row_count()), 5, "{what}: four apps and Add an app");
        // The bar goes round, both ways.
        for i in [1, 2, 3, 4, 0, 1] {
            act(app, Action::Right);
            assert_eq!(focused(app), word(i), "{what}: Right");
            let x = place(app, &word(i))[0];
            assert!((x - 498.0).abs() < 0.5, "{what}: word {i} is in the middle: {x}");
        }
        for i in [0, 4] {
            act(app, Action::Left);
            assert_eq!(focused(app), word(i), "{what}: Left");
        }
        assert_eq!(state(app, |s| s.get_cards().row_count()), 0, "{what}: SYSTEM has no shelf");
        act(app, Action::Up);
        assert_eq!(focused(app), SEARCH, "{what}");
        act(app, Action::Up);
        assert_eq!(focused(app), STAR, "{what}: no shelf to stop at");
        // From the floor: down to the shelf (none here: the word).
        act(app, Action::Down);
        assert_eq!(focused(app), word(4), "{what}");
        act(app, Action::Right);
        assert_eq!(focused(app), word(0), "{what}");

        // Up: Search, the shelf, the floor. Down again: the shelf, Search, the bar.
        for to in [SEARCH, "tile-0-0", STAR] {
            act(app, Action::Up);
            assert_eq!(focused(app), to, "{what}: Up");
        }
        for to in ["tile-0-0", SEARCH] {
            act(app, Action::Down);
            assert_eq!(focused(app), to, "{what}: Down");
        }
        act(app, Action::Down);
        assert_eq!(focused(app), word(0), "{what}: Down to the bar");
        // A row's word has no buttons: Down to the floor, and back up.
        assert_eq!(state(app, |s| s.get_buttons().row_count()), 0, "{what}: no buttons under a row");
        for (action, to) in [(Action::Down, STAR.to_string()), (Action::Up, word(0)), (Action::Left, word(4))] {
            act(app, action);
            assert_eq!(focused(app), to, "{what}");
        }
        // SYSTEM has them. Down: the buttons, the floor.
        let titles: Vec<String> =
            state(app, |s| s.get_buttons()).iter().map(|b: tenfoot_ui::BlueBarButton| b.title.to_string()).collect();
        assert_eq!(titles, ["Add an app", "Add a row", "Tiles", "Themes", "Widgets", "Network"], "{what}");
        for (action, to) in [
            (Action::Down, sub(0)),
            (Action::Left, sub(5)),
            (Action::Right, sub(0)),
            (Action::Down, STAR.to_string()),
            (Action::Right, POWER.to_string()),
            (Action::Right, STAR.to_string()),
            (Action::Up, sub(0)),
            (Action::Up, word(4)),
        ] {
            act(app, action);
            assert_eq!(focused(app), to, "{what}");
        }
    }
}

#[test]
fn ok_goes_to_the_shelf_and_back_to_the_word() {
    common::init();
    let rig = random::Rig::named(ROWS, Options::default());
    let app = &rig.app;
    on_blue_bar(app, 1.0, false);
    for _ in 0..3 {
        act(app, Action::Right);
    }
    act(app, Action::Ok);
    assert_eq!(focused(app), "tile-3-0", "OK on GAMES goes to its first app");
    // Seven apps: the shelf slides and goes round.
    for i in 1..7 {
        act(app, Action::Right);
        assert_eq!(focused(app), format!("tile-3-{i}"));
        let x = place(app, &focused(app))[0];
        assert!((194.0..=916.0).contains(&x), "tile-3-{i} is on the shelf: {x}");
    }
    act(app, Action::Right);
    assert_eq!(focused(app), "tile-3-0", "round to the first");
    act(app, Action::Back);
    assert_eq!(focused(app), word(3), "Back goes to the word");
    act(app, Action::Home);
    assert_eq!(focused(app), word(0), "Home goes to the first word");

    // Away and back: the same item.
    act(app, Action::Left);
    act(app, Action::Down);
    for _ in 0..3 {
        act(app, Action::Right);
    }
    assert_eq!(focused(app), sub(3));
    act(app, Action::Ok);
    assert_eq!(app.borrow().current_screen(), "themes");
    act(app, Action::Back);
    assert_eq!(app.borrow().current_screen(), SHELL);
    assert_eq!(focused(app), sub(3), "back on the button it was on");
    // Power starts on Cancel. Back returns to the same button.
    assert!(common::focus(app, POWER));
    act(app, Action::Ok);
    assert_eq!(app.borrow().current_screen(), "settings");
    assert_eq!(focused(app), "power-cancel");
    act(app, Action::Back);
    assert_eq!(focused(app), POWER, "Back leaves Power");
}

#[test]
fn every_place_is_the_originals() {
    common::init();
    let rig = random::Rig::named(ROWS, Options::default());
    let app = &rig.app;
    on_blue_bar(app, 1.0, false);
    let near = |id: &str, want: [f32; 4]| {
        let got = place(app, id);
        assert!(got.iter().zip(want).all(|(g, w)| (g - w).abs() < 0.4), "{id}: {got:?}, the original {want:?}");
    };
    // The words: the original's 290 x 60, 3 and 2 inside (room for a ring).
    near(&word(0), [498.0, 407.0, 284.0, 56.0]);
    near(&word(1), [798.0, 407.0, 284.0, 56.0]);
    near(&word(4), [198.0, 407.0, 284.0, 56.0]);
    // The cards: the panel as seen, 5 inside its 180 x 220 place.
    for i in 0..5 {
        near(&format!("tile-0-{i}"), [195.0 + 180.0 * i as f32, 55.0, 170.0, 210.0]);
    }
    near(SEARCH, [1135.0, 370.0, 145.0, 35.0]);
    near(STAR, [20.0, 665.0, 45.0, 45.0]);
    near(POWER, [75.0, 665.0, 45.0, 45.0]);
    // SYSTEM's six buttons, 180 x 35, centred, under the bar.
    act(app, Action::Left);
    for i in 0..6 {
        near(&sub(i), [100.0 + 180.0 * i as f32, 470.0, 180.0, 35.0]);
    }
}

#[test]
fn the_focus_is_blue_without_a_ring_unless_a_ring_is_chosen() {
    common::init();
    let rig = random::Rig::named(ROWS, Options::default());
    let app = &rig.app;
    on_blue_bar(app, 1.0, false);
    act(app, Action::Left);
    let count = |id: &str| ElementHandle::find_by_element_id(app.borrow().ui(), id).count();
    for (name, style) in common::FOCUS_STYLES {
        common::set_focus_style(app, style);
        for id in [word(4), sub(1), SEARCH.into(), STAR.into(), word(0), "tile-0-1".into(), word(4)] {
            assert!(common::focus(app, &id), "{id}");
            let (rings, own) = (count("FocusRing::ring"), count("Focusable::own"));
            let want = if style == tenfoot_ui::FocusStyle::Lift { (0, 1) } else { (1, 0) };
            assert_eq!((rings, own), want, "{name}: {id}");
        }
    }
    common::set_focus_style(app, tenfoot_ui::FocusStyle::Lift);
}

/// The item at `id` is where the original has it.
fn at_place(app: &AppRc, id: &str, want: [f32; 4]) {
    let got = place(app, id);
    assert!(got.iter().zip(want).all(|(a, b)| (a - b).abs() < 1.0), "{id} at {got:?}, the original at {want:?}");
}

// ----- The player -----

fn song() -> protocol::NowPlaying {
    protocol::NowPlaying {
        source: Some("Spotify.exe".into()),
        title: Some("The road turns north".into()),
        artist: Some("The Quiet Miles".into()),
        playing: true,
        can_play_pause: true,
        can_next: true,
        can_previous: true,
        can_stop: true,
        can_seek: true,
        position_ms: Some(83_000),
        duration_ms: Some(254_000),
        ..protocol::NowPlaying::default()
    }
}

#[test]
fn a_row_called_music_has_the_parts_of_music_under_it() {
    common::init();
    let rig = random::Rig::named(ROWS, Options::default());
    let app = &rig.app;
    on_blue_bar(app, 1.0, false);
    act(app, Action::Right);
    act(app, Action::Right);
    for (i, group) in ["group-now", "group-radio", "group-favorites", "group-library"].into_iter().enumerate() {
        act(app, Action::Down);
        for _ in 0..i {
            act(app, Action::Right);
        }
        assert_eq!(focused(app), sub(i));
        act(app, Action::Ok);
        assert_eq!((app.borrow().current_screen(), focused(app).as_str()), ("music", group));
        act(app, Action::Back);
        assert_eq!(focused(app), sub(i), "back on its button");
        act(app, Action::Up);
        assert_eq!(focused(app), word(2));
    }
}

/// `ui_settings` as the daemon says it, with what plays shown.
fn settings(app: &AppRc, sounds: bool) {
    app.borrow_mut().receive(DaemonMessage::UiSettings {
        on_screen_keyboard: Default::default(),
        home_widgets: Default::default(),
        code_asks: Default::default(),
        show_now_playing: true,
        ui_sounds: sounds,
        screen_mode: Some(launcher_core::config::ScreenMode::SharedPc),
    });
    common::settle();
}

fn plays(app: &AppRc, session: Option<protocol::NowPlaying>) {
    app.borrow_mut().receive(DaemonMessage::NowPlaying { session });
    common::settle();
}

#[test]
fn the_player_slides_in_beside_search() {
    common::init();
    let rig = random::Rig::named(ROWS, Options::default());
    let app = &rig.app;
    on_blue_bar(app, 1.0, false);
    settings(app, false);
    at_place(app, SEARCH, [1135.0, 370.0, 145.0, 35.0]);
    plays(app, Some(song()));

    // The original's places: Search at 770, six buttons of 30 from 925 on.
    at_place(app, SEARCH, [770.0, 370.0, 145.0, 35.0]);
    let keys = ["previous", "rewind", "play-pause", "stop", "forward", "next"].map(|k| format!("now-playing-{k}"));
    for (i, key) in keys.iter().enumerate() {
        at_place(app, key, [925.0 + 30.0 * i as f32, 372.5, 30.0, 30.0]);
    }

    // Up to Search, then round. Fullscreen (the player is not open on a tile)
    // and the song at the left both open the visualizer.
    let media = || {
        let model = rig.model.borrow();
        model.sent.iter().filter_map(|m| if let UiMessage::Media(r) = m { Some(*r) } else { None }).collect::<Vec<_>>()
    };
    act(app, Action::Up);
    assert_eq!(focused(app), SEARCH);
    for key in &keys {
        act(app, Action::Right);
        assert_eq!(&focused(app), key);
    }
    let (right, left) = (Action::Right, Action::Left);
    for (action, to) in [
        (right, "now-playing-open"),
        (right, "now-playing-visualiser"),
        (right, SEARCH),
        (left, "now-playing-visualiser"),
        (left, "now-playing-open"),
    ] {
        act(app, action);
        assert_eq!(focused(app), to);
    }
    for opens in ["now-playing-open", "now-playing-visualiser", "now-playing-open"] {
        assert!(common::focus(app, opens));
        act(app, Action::Ok);
        assert_eq!(app.borrow().current_screen(), "visualiser", "{opens}");
        act(app, Action::Back);
        assert_eq!(focused(app), opens);
    }
    act(app, Action::Left);
    act(app, Action::Ok);
    assert_eq!(media(), [MediaRequest::Next]);
    act(app, Action::Left);
    act(app, Action::Ok);
    act(app, Action::Ok);
    let jumps: Vec<u64> =
        media().into_iter().filter_map(|m| if let MediaRequest::Seek { ms } = m { Some(ms) } else { None }).collect();
    assert_eq!(jumps.len(), 2);
    assert!(jumps[0] > 93_000 && jumps[1] >= jumps[0] + 9_900, "quick presses add up: {jumps:?}");
    act(app, Action::Left);
    act(app, Action::Ok);
    assert_eq!(media().last(), Some(&MediaRequest::Stop));
    assert_eq!(focused(app), word(0), "Stop goes back to the word");

    // Open on a tile: Fullscreen brings it to the front.
    app.borrow_mut().receive(DaemonMessage::Running { app_ids: vec!["app-2-0".into()], background: vec![] });
    common::settle();
    act(app, Action::Up);
    act(app, Action::Left);
    act(app, Action::Left);
    assert_eq!(focused(app), "now-playing-open");
    at_place(app, "now-playing-open", [1120.0, 370.0, 160.0, 35.0]);

    // What the app does not allow cannot be chosen; nothing plays: all gone.
    plays(app, Some(protocol::NowPlaying { can_seek: false, can_previous: false, ..song() }));
    assert!(common::focus(app, SEARCH));
    act(app, Action::Right);
    assert_eq!(focused(app), "now-playing-play-pause");
    plays(app, None);
    assert!(!focused(app).is_empty(), "the focus is somewhere");
    at_place(app, SEARCH, [1135.0, 370.0, 145.0, 35.0]);
}

// ----- Sounds -----

/// Interface sounds on or off, as the daemon says it.
fn sounds(app: &AppRc, on: bool) {
    app.borrow_mut().receive(DaemonMessage::UiSettings {
        on_screen_keyboard: Default::default(),
        home_widgets: Default::default(),
        code_asks: Default::default(),
        show_now_playing: false,
        ui_sounds: on,
        screen_mode: Some(launcher_core::config::ScreenMode::SharedPc),
    });
    common::settle();
}

#[test]
fn each_press_has_its_sound_once_sounds_are_on() {
    common::init();
    // The offline link: it keeps and answers `uiSettings` as the daemon does.
    let app = &common::app();
    let played = || app.borrow().sounds.played().to_vec();
    on_blue_bar(app, 1.0, false);
    act(app, Action::Right);
    assert!(played().is_empty(), "silent until someone turns them on");

    // The switch in Settings, General.
    app.borrow_mut().show_view("settings", "general");
    common::settle();
    assert!(common::focus(app, "general-sounds"));
    act(app, Action::Ok);
    assert!(played().is_empty(), "the press that turns them on is still silent");
    on_blue_bar(app, 1.0, false);
    for key in [Action::Right, Action::Ok, Action::Back, Action::Home] {
        act(app, key);
    }
    assert_eq!(played(), [Sound::Side, Sound::Ok, Sound::Back], "Home has none");

    // The switch is for every home screen, each with its own sounds.
    app.borrow_mut().set_home("living-room");
    common::settle();
    act(app, Action::Right);
    assert_eq!(played().len(), 4);

    on_blue_bar(app, 1.0, false);
    sounds(app, false);
    act(app, Action::Right);
    assert_eq!(played().len(), 4, "off again");
}

// ----- Pictures -----

fn out_dir() -> PathBuf {
    let dir = std::env::var_os("TENFOOT_SHOTS_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../shots/slint/blue-bar"));
    std::fs::create_dir_all(&dir).expect("the pictures folder");
    dir
}

fn save(app: &AppRc, out: &Path, name: &str) {
    let buf = app.borrow().ui().window().take_snapshot().expect("a snapshot");
    let file = std::fs::File::create(out.join(format!("{name}.png"))).expect("the picture file");
    let mut enc = png::Encoder::new(std::io::BufWriter::new(file), buf.width(), buf.height());
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header().and_then(|mut w| w.write_image_data(buf.as_bytes())).expect("the picture is written");
}

/// The time and date of the original's picture (DEMO data).
/// The sample home has a settings code.
fn enter_code_if_asked(app: &AppRc) {
    // The sample's settings code (1234) protects changing apps.
    if app.borrow().current_screen() == "settings" {
        for digit in [Action::Digit1, Action::Digit2, Action::Digit3, Action::Digit4] {
            act(app, digit);
        }
    }
}

/// A picture from a behaviour test, only when a folder for it is named.
fn picture(app: &AppRc, name: &str) {
    if std::env::var_os("TENFOOT_SHOTS_DIR").is_some() {
        save(app, &out_dir(), name);
    }
}

fn demo(app: &AppRc) {
    let a = app.borrow();
    let home = a.ui().global::<HomeData>();
    home.set_time("16:56".into());
    home.set_period("".into());
    home.set_date_short("Mon, Oct 10".into());
    a.ui().global::<BlueBarState>().set_long_date("Monday, 10 October 2016".into());
}

#[test]
#[ignore = "writes pictures; run with --ignored"]
fn blue_bar_pictures() {
    common::init();
    let out = out_dir();
    let rig = random::Rig::named(ROWS, Options::default());
    let app = &rig.app;
    for (name, text, lite) in [("1x", 1.0, false), ("lite-1x", 1.0, true), ("1.5x", 1.5, false), ("2x", 2.0, false)] {
        on_blue_bar(app, text, lite);
        demo(app);
        save(app, &out, &format!("blue-bar-DEMO-{name}"));
    }
    on_blue_bar(app, 1.0, false);
    for (name, id) in [
        ("card", "tile-0-1".to_string()),
        ("system", word(4)),
        ("button", sub(1)),
        ("search", SEARCH.into()),
        ("star", STAR.into()),
        ("power", POWER.into()),
    ] {
        assert!(common::focus(app, &id));
        demo(app);
        save(app, &out, &format!("blue-bar-DEMO-focus-{name}"));
    }
    act(app, Action::Home);
    for (name, style) in common::FOCUS_STYLES {
        common::set_focus_style(app, style);
        assert!(common::focus(app, "tile-0-1"));
        demo(app);
        save(app, &out, &format!("blue-bar-DEMO-style-{name}"));
    }
    common::set_focus_style(app, tenfoot_ui::FocusStyle::Lift);
    on_blue_bar(app, 1.0, false);
    act(app, Action::Left);
    act(app, Action::Left);
    act(app, Action::Ok);
    act(app, Action::Left);
    demo(app);
    save(app, &out, "blue-bar-DEMO-many-1x");

    // A song plays.
    on_blue_bar(app, 1.0, false);
    settings(app, false);
    plays(app, Some(song()));
    demo(app);
    save(app, &out, "blue-bar-DEMO-playing-1x");
    assert!(common::focus(app, "now-playing-play-pause"));
    demo(app);
    save(app, &out, "blue-bar-DEMO-playing-focus");
    on_blue_bar(app, 2.0, false);
    demo(app);
    save(app, &out, "blue-bar-DEMO-playing-2x");

    // The miniature in Themes.
    app.borrow_mut().show_view("themes", "");
    common::settle();
    save(app, &out, "blue-bar-DEMO-themes");
}

/// The home screen in a ready-made colour set (None: its own), as the daemon says it.
fn in_colours(app: &AppRc, set: Option<&str>) {
    let skin = set.map(|id| Box::new(launcher_core::theme::presets::preset_skin(SHELL, id).expect("the set")));
    app.borrow_mut().receive(DaemonMessage::Skin { shell: SHELL.into(), skin, safe: false });
    common::settle();
}

#[test]
fn home_from_settings_goes_to_the_first_word() {
    common::init();
    let rig = random::Rig::named(ROWS, Options::default());
    let app = &rig.app;
    on_blue_bar(app, 1.0, false);
    act(app, Action::Left);
    assert_eq!(focused(app), word(4), "SYSTEM");
    act(app, Action::Ok);
    for step in [Action::Down, Action::Down, Action::Right, Action::Down] {
        act(app, step);
    }
    act(app, Action::Home);
    assert_eq!(focused(app), word(0), "Home goes to the first word from any screen");
    assert_eq!(state(app, |s| s.get_row()), 0);
}

/// The small arrow beside the shelf, for a finger or the mouse.
#[test]
fn the_shelf_arrow_brings_the_next_card_and_opens_nothing() {
    common::init();
    let rig = random::Rig::named(ROWS, Options::default());
    let app = rig.app.clone();
    on_blue_bar(&app, 1.0, false);
    act(&app, Action::Home);
    for _ in 0..8 {
        if state(&app, |s| s.get_cards().row_count()) > 5 {
            break;
        }
        act(&app, Action::Right);
    }
    let next = state(&app, |s| s.get_cards().row_data(5).expect("a sixth card").fid.to_string());
    let ui = app.borrow().ui().clone_strong();
    ui.global::<tenfoot_ui::Focus>().invoke_step_to(next.as_str().into());
    common::settle();
    assert_eq!(focused(&app), next);
    assert_eq!(state(&app, |s| s.get_card()), 5);
}

/// A new row is on the bar at once, with a card that adds an app to it, and
/// Menu on a word opens that row's own menu.
#[test]
fn rows_are_added_filled_and_managed_from_the_bar() {
    use tenfoot_ui::data::{Row, sample_rows};
    common::init();
    let app = tenfoot_ui::offline_app(Default::default(), common::SIZE).expect("the window");
    on_blue_bar(&app, 1.0, false);
    let with = |rows: Vec<Row>| {
        app.borrow_mut().set_rows_for_test(rows);
        common::settle();
    };
    let games = || Row { id: "games".into(), title: "Games".into(), tiles: vec![], most_used: false };
    let before = sample_rows();
    let words = |app: &AppRc| {
        let words = state(app, |s| s.get_words());
        words.iter().map(|w| w.label.to_string()).collect::<Vec<_>>()
    };
    assert!(!words(&app).contains(&"Games".to_string()));

    // Add a row, under SYSTEM: back on the new word.
    act(&app, Action::Left);
    assert!(common::focus(&app, &sub(1)));
    act(&app, Action::Ok);
    enter_code_if_asked(&app);
    assert_eq!(app.borrow().current_screen(), "icons");
    let mut rows = before.clone();
    rows.push(games());
    with(rows.clone());
    while app.borrow().current_screen() != SHELL {
        act(&app, Action::Back);
    }
    let at = state(&app, |s| s.get_row()) as usize;
    assert_eq!(focused(&app), word(at), "on the new row's word");
    assert_eq!(state(&app, |s| s.get_shelf_title()), "Games");
    assert_eq!(state(&app, |s| s.get_cards()).row_count(), 1, "one card: Add an app");
    picture(&app, "blue-bar-new-row");

    // Its card adds to this row; the button under SYSTEM to the first row.
    let card = format!("tile-{at}-0");
    for (start, from, row) in [(word(at), card, "games"), (word(at + 1), sub(0), "watch")] {
        assert!(common::focus(&app, &start), "{start}");
        assert!(common::focus(&app, &from), "{from}");
        act(&app, Action::Ok);
        enter_code_if_asked(&app);
        assert_eq!(app.borrow().current_screen(), "add-app");
        assert_eq!(app.borrow().ui().global::<tenfoot_ui::AddAppState>().get_row(), row, "from {from}");
        act(&app, Action::Back);
        assert_eq!(focused(&app), from);
    }

    // Themes and Widgets, under SYSTEM: Back from them ends at home, however
    // often the code was asked on the way (Widgets passes Settings' list).
    for (button, screen, backs) in [(sub(3), "themes", 1), (sub(4), "settings", 2)] {
        assert!(common::focus(&app, &word(at + 1)));
        assert!(common::focus(&app, &button), "{button}");
        act(&app, Action::Ok);
        enter_code_if_asked(&app);
        assert_eq!(app.borrow().current_screen(), screen);
        for _ in 0..backs {
            assert_ne!(app.borrow().current_screen(), SHELL);
            act(&app, Action::Back);
        }
        assert_eq!(app.borrow().current_screen(), SHELL, "home from {screen}");
        assert_eq!(focused(&app), button);
    }

    // Menu on the word: the row's menu; Back comes home.
    assert!(common::focus(&app, &word(at)));
    act(&app, Action::Menu);
    enter_code_if_asked(&app);
    assert_eq!(app.borrow().current_screen(), "icons");
    assert_eq!(app.borrow().ui().global::<tenfoot_ui::IconsState>().get_row_title(), "Games");
    assert_eq!(focused(&app), "icons-rename-row");
    picture(&app, "blue-bar-row-menu");
    // Moved to the top meanwhile: Back lands on it there.
    with(std::iter::once(games()).chain(before.clone()).collect());
    act(&app, Action::Back);
    assert_eq!(app.borrow().current_screen(), SHELL, "not Settings");
    assert_eq!((focused(&app), state(&app, |s| s.get_shelf_title()).to_string()), (word(0), "Games".into()));

    // Removed after one question, and home again.
    act(&app, Action::Menu);
    enter_code_if_asked(&app);
    assert!(common::focus(&app, "icons-remove-row"));
    act(&app, Action::Ok);
    assert_eq!(focused(&app), "icons-remove-row-no", "the safe answer first");
    assert!(common::focus(&app, "icons-remove-row-yes"));
    act(&app, Action::Ok);
    assert!(app.borrow().sent().contains(&UiMessage::RemoveRow { row_id: "games".into() }));
    assert_eq!(app.borrow().current_screen(), SHELL);

    // SYSTEM is not a row: Menu does nothing.
    with(before);
    act(&app, Action::Home);
    act(&app, Action::Left);
    act(&app, Action::Menu);
    assert_eq!(app.borrow().current_screen(), SHELL);
}

/// Icons in their own colours or the theme's.
fn icon_colours(app: &AppRc, value: &str) {
    let options = [(SHELL.to_string(), [("icon-colors".to_string(), value.to_string())].into())].into();
    app.borrow_mut().receive(DaemonMessage::ShellSettings { options, skins: Default::default() });
    common::settle();
}

#[test]
fn icons_and_the_backdrop_follow_the_theme_colour() {
    common::init();
    let rig = random::Rig::named(ROWS, Options::default());
    let app = &rig.app;
    on_blue_bar(app, 1.0, false);
    let face = || state(app, |s| s.get_cards().row_data(0).expect("a card").data.face);
    assert!(!state(app, |s| s.get_own_backdrop()), "blue keeps the drawn backdrop");
    let own = face();
    icon_colours(app, "theme");
    let blue = face();
    assert_ne!(own, blue, "the card takes the theme's colour");
    assert!(blue.blue() > blue.red() && blue.blue() > blue.green(), "{blue:?}");
    in_colours(app, Some("ruby-bar"));
    let red = face();
    assert!(red.red() > red.blue() && red.red() > red.green(), "another set, another colour: {red:?}");
    assert!(state(app, |s| s.get_own_backdrop()), "the backdrop turns red too");
    in_colours(app, None);
    icon_colours(app, "real");
    assert_eq!(face(), own, "and their own colours again");
    assert!(!state(app, |s| s.get_own_backdrop()));
}

/// One picture with the README's apps and their own icons.
#[test]
#[ignore = "writes a picture; needs TENFOOT_README_CONFIG"]
fn blue_bar_with_icons() {
    let Some(apps) = std::env::var_os("TENFOOT_README_CONFIG") else { return };
    common::init();
    let rig = random::Rig::copied(Path::new(&apps), Options::default());
    let app = &rig.app;
    let art = launcher_core::config::ConfigPaths::new(&rig.root).now_playing_dir().join("art-1.jpg");
    on_blue_bar(app, 1.0, false);
    common::set_focus_style(app, tenfoot_ui::FocusStyle::Lift);
    settings(app, false);
    plays(app, Some(protocol::NowPlaying { art: Some(art.display().to_string()), ..song() }));
    demo(app);
    save(app, &out_dir(), "blue-bar-icons");
    for (set, name) in [
        (None, "blue"),
        (Some("silver-bar"), "silver"),
        (Some("emerald-bar"), "emerald"),
        (Some("ruby-bar"), "ruby"),
        (Some("violet-bar"), "violet"),
        (Some("amber-bar"), "amber"),
        (Some("high-contrast"), "high-contrast"),
    ] {
        in_colours(app, set);
        icon_colours(app, "real");
        demo(app);
        save(app, &out_dir(), &format!("blue-bar-{name}-real"));
        icon_colours(app, "theme");
        demo(app);
        save(app, &out_dir(), &format!("blue-bar-{name}-themed"));
    }
    app.borrow_mut().show_view("themes", "");
    common::settle();
    save(app, &out_dir(), "blue-bar-icons-themes");
    assert!(common::focus(app, "themes-preset-amber-bar"));
    save(app, &out_dir(), "blue-bar-color-sets");
    app.borrow_mut().show_view("themes", "options");
    common::settle();
    save(app, &out_dir(), "blue-bar-options");
}

/// A film of the remote at work: the README's apps with their own icons
/// (`readme_shots`, step 1), a DEMO song. Every frame is drawn by the
/// launcher on a stepped clock and goes to ffmpeg. `TENFOOT_FFMPEG` is the
/// encoder, `TENFOOT_FILM` the file, `TENFOOT_README_CONFIG` the apps; a list
/// of the sounds goes beside the film.
#[test]
#[ignore = "writes a film; needs TENFOOT_FFMPEG, TENFOOT_FILM and TENFOOT_README_CONFIG"]
fn blue_bar_film() {
    let var = std::env::var_os;
    let (Some(ffmpeg), Some(film), Some(apps)) =
        (var("TENFOOT_FFMPEG"), var("TENFOOT_FILM"), var("TENFOOT_README_CONFIG"))
    else {
        return;
    };
    common::init();
    let rig = random::Rig::copied(Path::new(&apps), Options::default());
    let app = &rig.app;
    let art = launcher_core::config::ConfigPaths::new(&rig.root).now_playing_dir();
    let cover = |n: u32| Some(art.join(format!("art-{n}.jpg")).display().to_string());
    let now = protocol::NowPlaying {
        title: Some("Dreamer".into()),
        artist: Some("Alan Walker".into()),
        duration_ms: Some(155_000),
        art: cover(1),
        ..song()
    };
    on_blue_bar(app, 1.0, false);
    common::set_focus_style(app, tenfoot_ui::FocusStyle::Lift);
    settings(app, true);
    app.borrow_mut().receive(DaemonMessage::Running { app_ids: vec!["spotify".into()], background: vec![] });
    plays(app, Some(now));
    icon_colours(app, "theme");
    demo(app);
    let size = app.borrow().ui().window().size();
    let mut encoder = std::process::Command::new(ffmpeg)
        .args(["-y", "-loglevel", "error", "-f", "rawvideo", "-pix_fmt", "rgba", "-r", "60", "-s"])
        .arg(format!("{}x{}", size.width, size.height))
        .args(["-i", "-", "-c:v", "libx264", "-preset", "veryfast", "-crf", "17", "-pix_fmt", "yuv420p"])
        .arg(&film)
        .stdin(std::process::Stdio::piped())
        .spawn()
        .expect("ffmpeg starts");
    let mut pipe = encoder.stdin.take().expect("its input");
    use Action::{Back, Down, Left, Ok, Right};
    // (what happens, frames shown after it)
    enum Step {
        Press(Action),
        /// The app's own window goes here (put in afterwards), then Home.
        InApp,
        Colours(Option<&'static str>),
        Home,
        Wait,
    }
    use Step::{Colours, Home, InApp, Press, Wait};
    // In beats of the song (122 a minute), which drops at beat 64.
    let steps = [
        (Wait, 2.0),
        (Press(Right), 1.0),
        (Press(Right), 1.0),
        (Press(Right), 1.0),
        (Press(Right), 1.0),
        (Press(Ok), 1.0),
        (Press(Right), 0.5),
        (Press(Right), 0.5),
        (Press(Right), 0.5),
        (Press(Right), 0.5),
        (Press(Right), 1.0),
        (Press(Back), 1.0),
        (Press(Left), 1.0),
        (Press(Ok), 2.0), // Settings
        (Press(Down), 1.0),
        (Press(Down), 1.0),
        (Press(Down), 1.0),
        (Press(Right), 1.0),
        (Press(Down), 0.5),
        (Press(Down), 0.5),
        (Press(Down), 0.5),
        (Press(Down), 0.5),
        (Press(Down), 1.0),
        (Home, 2.0),
        (Press(Ok), 1.0),
        (Press(Right), 1.0),
        (Press(Right), 1.0),
        (Press(Ok), 6.0), // "Opening ..."
        (InApp, 1.0),
        (Press(Back), 1.0),
        (Colours(Some("ruby-bar")), 1.0),
        (Press(Right), 1.0),
        (Colours(Some("amber-bar")), 1.0),
        (Press(Right), 1.0),
        (Colours(Some("emerald-bar")), 1.0),
        (Press(Right), 1.0),
        (Colours(Some("violet-bar")), 1.0),
        (Press(Right), 1.0),
        (Colours(Some("silver-bar")), 1.0),
        (Press(Ok), 1.0),
        (Colours(None), 1.0),
        (Press(Right), 1.0),
        (Colours(Some("ruby-bar")), 1.0),
        (Press(Right), 1.0),
        (Colours(Some("emerald-bar")), 1.0),
        (Press(Right), 1.0),
        (Colours(Some("amber-bar")), 1.0),
        (Press(Right), 1.0),
        (Colours(Some("violet-bar")), 1.0),
        (Press(Back), 1.0),
        (Colours(None), 8.0),
    ];
    const BEAT: f64 = 60.0 * 60.0 / 122.0;
    // The app's window covers 30 beats, put in afterwards.
    const AWAY: f64 = 30.0;
    let (mut frame, mut heard) = (0u64, String::new());
    let (mut beat, mut away) = (0.0_f64, 0u64);
    let mut at_ms = 16_000.0_f64;
    for (what, beats) in steps {
        match what {
            Press(action) => {
                let on = focused(app);
                app.borrow_mut().action(action);
                let sound = *app.borrow().sounds.played().last().expect("a sound");
                heard += &format!("{frame} {sound:?} {action:?} {on}\n");
            }
            Home => {
                app.borrow_mut().action(Action::Home);
                heard += &format!("{frame} Back Home -\n");
            }
            InApp => {
                rig.model.borrow_mut().app_appears();
                rig.model.borrow_mut().home_pressed();
                away = ((beat + AWAY) * BEAT).round() as u64 - frame;
                beat += AWAY;
                heard += &format!("{frame} InApp {away}\n");
                at_ms += away as f64 * 1000.0 / 60.0;
            }
            Colours(set) => in_colours(app, set),
            Wait => {}
        }
        beat += beats;
        // Never off the beat: each step ends on the frame nearest to it.
        let frames = (beat * BEAT).round() as u64 - away - frame;
        for _ in 0..frames {
            // 60 frames a second: 17, 17 and 16 ms.
            let step = if frame % 3 == 2 { 16 } else { 17 };
            i_slint_backend_testing::mock_elapsed_time(std::time::Duration::from_millis(step));
            slint::platform::update_timers_and_animations();
            app.borrow_mut().pump();
            app.borrow_mut().refresh_focus(false);
            demo(app);
            at_ms += step as f64;
            {
                let a = app.borrow();
                let p = a.ui().global::<NowPlaying>();
                p.set_position_ms(at_ms as i32);
                p.set_since_ms(0);
            }
            let buf = app.borrow().ui().window().take_snapshot().expect("a frame");
            std::io::Write::write_all(&mut pipe, buf.as_bytes()).expect("ffmpeg takes the frame");
            frame += 1;
        }
    }
    drop(pipe);
    assert!(encoder.wait().expect("ffmpeg ends").success());
    std::fs::write(Path::new(&film).with_extension("txt"), heard).expect("the list of sounds");
}
