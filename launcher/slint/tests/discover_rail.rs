//! The Discover Rail home screen (the owner's design) with the remote: Home
//! lands on the first card; Left and Right go along a row and Left from the
//! first card reaches the rail; Down goes to the small row and then brings
//! the next row up, Up goes back; the rail shows each row as the focus
//! passes and Right goes to its cards; Back from a card goes to the rail;
//! Settings at the bottom of the rail; Home from deep in the rows goes back
//! to the first card; the playing app's card carries the progress line. The
//! shell contract test covers the rest (every item reachable, one ring,
//! Lite, text sizes, the mouse).
//!
//!   cargo test -p tenfoot-ui --test discover_rail
//!
//! `discover_rail_pictures` (ignored) draws it with the design's titles as
//! app names (DEMO data): the default, Lite, 1.5x and 2x text, the rail
//! focused, every focus style, many apps and Settings. Pictures go to
//! shots/slint/discover-rail/ or `TENFOOT_SHOTS_DIR`.
//!
//!   cargo test -p tenfoot-ui --test discover_rail -- --ignored

mod common;
mod random;

use std::path::{Path, PathBuf};

use launcher_core::protocol::{self, Action, DaemonMessage, UiMessage};
use slint::{ComponentHandle, Model};
use tenfoot_ui::app::{AppRc, Options};
use tenfoot_ui::{DiscoverRailState, HomeData, NowPlaying};

const SHELL: &str = "discover-rail";
const SETTINGS: &str = "discover-rail-settings";

fn rail(r: usize) -> String {
    format!("discover-rail-row-{r}")
}

/// Four rows; the first ends in "Add an app".
const ROWS: &[(&str, &[&str])] = &[
    ("Watch", &["YouTube", "Jellyfin", "Stremio", "Netflix"]),
    ("Listen", &["Spotify", "Bandcamp"]),
    ("Play", &["Steam"]),
    ("More", &["Kodi", "Plex", "Tubi"]),
];

/// The design's rail and titles, as rows and app names.
const OWNER_ROWS: &[(&str, &[&str])] = &[
    ("Discover", &["The Quiet Miles", "Night Signal", "Field Notes"]),
    ("Television", &["Glass Harbor", "Solar Drift", "Paper Orbit", "Echo Valley"]),
    ("Movies", &["Long Shadows", "Harbor Lights"]),
    ("Music", &["Spotify", "Bandcamp"]),
    ("Games", &["Steam"]),
];

/// Many apps in a row, and a name too long for a card.
const MANY_ROWS: &[(&str, &[&str])] = &[
    ("Watch", &["YouTube", "Jellyfin", "Stremio", "The Roku Channel", "Netflix", "Plex", "Kodi", "Pluto TV", "Tubi"]),
    ("Listen", &["Spotify", "Aleksandra Wiśniewska-Kowalczyk's Films", "Bandcamp", "Tidal", "SoundCloud"]),
    ("A row with a very long name for the rail", &["Steam"]),
];

fn act(app: &AppRc, action: Action) {
    app.borrow_mut().action(action);
    common::settle();
    app.borrow_mut().refresh_focus(false);
}

fn focused(app: &AppRc) -> String {
    app.borrow().focused().unwrap_or_default()
}

fn state<T>(app: &AppRc, read: impl Fn(&DiscoverRailState) -> T) -> T {
    let a = app.borrow();
    read(&a.ui().global::<DiscoverRailState>())
}

fn on_discover_rail(app: &AppRc, text: f64, lite: bool) {
    {
        let mut a = app.borrow_mut();
        a.set_display(common::display(lite, text));
        a.set_home(SHELL);
    }
    common::settle();
    app.borrow_mut().refresh_focus(false);
    act(app, Action::Home);
}

/// Is the focused item wholly on the screen?
fn focused_in_view(app: &AppRc) -> bool {
    let id = focused(app);
    app.borrow().items().iter().find(|i| i.id == id).is_some_and(|i| {
        let (w, h) = (common::SIZE.0 as f32, common::SIZE.1 as f32);
        i.rect.x >= -0.5
            && i.rect.x + i.rect.width <= w + 0.5
            && i.rect.y >= -0.5
            && i.rect.y + i.rect.height <= h + 0.5
    })
}

fn rect_of(app: &AppRc, id: &str) -> (f32, f32, f32, f32) {
    let a = app.borrow();
    let r = a.items().iter().find(|i| i.id == id).map(|i| i.rect).unwrap_or_else(|| panic!("{id} is on the screen"));
    (r.x, r.y, r.width, r.height)
}

fn shown(app: &AppRc, id: &str) -> bool {
    app.borrow().items().iter().any(|i| i.id == id)
}

#[test]
fn discover_rail_with_the_remote() {
    common::init();
    let rig = random::Rig::named(ROWS, Options::default());
    let app = &rig.app;
    for (text, lite) in [(1.0, false), (1.0, true), (1.5, false), (2.0, false)] {
        on_discover_rail(app, text, lite);
        let what = format!("{text}x{}", if lite { " lite" } else { "" });
        assert_eq!(focused(app), "tile-0-0", "{what}: Home lands on the first card");
        assert_eq!(state(app, |s| s.get_rail().row_count()), 4, "{what}: one rail entry per row");
        assert_eq!(state(app, |s| s.get_big().row_count()), 5, "{what}: Watch and Add an app");
        assert_eq!(state(app, |s| s.get_big_title()), "Watch", "{what}");
        assert_eq!(state(app, |s| s.get_big_note()), "4 apps", "{what}: the apps, not Add an app");
        assert_eq!(state(app, |s| s.get_small_title()), "Listen", "{what}: the next row under it");
        assert_eq!(state(app, |s| s.get_chosen()), 0, "{what}");

        // Along the first row; the last card stays.
        for i in 1..5 {
            act(app, Action::Right);
            assert_eq!(focused(app), format!("tile-0-{i}"), "{what}: Right");
            assert!(focused_in_view(app), "{what}: tile-0-{i} is in view");
        }
        act(app, Action::Right);
        assert_eq!(focused(app), "tile-0-4", "{what}: Right from the last card stays");

        // Down: the small row, then the next row comes up under it. With
        // 2x text only the chosen row fits: Down brings each row up.
        let two = shown(app, "tile-1-0");
        assert_eq!(two, text < 2.0, "{what}: the small row shows when it fits");
        act(app, Action::Down);
        assert_eq!(focused(app), "tile-1-1", "{what}: Down to Listen (its last card)");
        assert_eq!(state(app, |s| s.get_big_row()), if two { 0 } else { 1 }, "{what}: the page has not moved");
        assert_eq!(state(app, |s| s.get_chosen()), 1, "{what}: the rail follows");
        act(app, Action::Down);
        assert_eq!(focused(app), "tile-2-0", "{what}: Down to Play");
        assert_eq!(state(app, |s| s.get_big_row()), if two { 1 } else { 2 }, "{what}: Listen is the big row now");
        assert!(focused_in_view(app), "{what}: Play's card in view");
        act(app, Action::Down);
        act(app, Action::Down);
        assert_eq!(focused(app), "tile-3-0", "{what}: the last row; Down stays");
        assert_eq!(state(app, |s| s.get_big_row()), if two { 2 } else { 3 }, "{what}");
        // Up goes back the same way.
        act(app, Action::Up);
        assert_eq!(focused(app), "tile-2-0", "{what}: Up to the big row");
        act(app, Action::Up);
        assert_eq!(focused(app), "tile-1-1", "{what}: Up brings Listen back (its last card)");
        assert_eq!(state(app, |s| s.get_big_row()), 1, "{what}");

        // Left from the first card: the rail, on the row's entry.
        act(app, Action::Left);
        act(app, Action::Left);
        assert_eq!(focused(app), rail(1), "{what}: Left to the rail");
        assert!(state(app, |s| s.get_on_rail()), "{what}: the hints say the rail's keys");
        // Up and Down on the rail show each row as they pass.
        act(app, Action::Down);
        assert_eq!(focused(app), rail(2), "{what}");
        assert_eq!(state(app, |s| s.get_big_title()), "Play", "{what}: the page follows the rail");
        act(app, Action::Down);
        act(app, Action::Down);
        assert_eq!(focused(app), SETTINGS, "{what}: Settings after the last row");
        act(app, Action::Down);
        assert_eq!(focused(app), SETTINGS, "{what}: Down from Settings stays");
        act(app, Action::Up);
        assert_eq!(focused(app), rail(3), "{what}: Up from Settings");
        act(app, Action::Up);
        act(app, Action::Up);
        act(app, Action::Up);
        act(app, Action::Up);
        assert_eq!(focused(app), rail(0), "{what}: Up stops at the first row");
        assert_eq!(state(app, |s| s.get_big_title()), "Watch", "{what}");
        // Right goes to the row's cards, where its focus last was.
        act(app, Action::Right);
        assert_eq!(focused(app), "tile-0-4", "{what}: back to the card Watch had");
        assert!(!state(app, |s| s.get_on_rail()), "{what}");

        // Back from a card: the rail; OK on the rail: its cards.
        act(app, Action::Back);
        assert_eq!(focused(app), rail(0), "{what}: Back to the rail");
        act(app, Action::Down);
        act(app, Action::Ok);
        assert_eq!(focused(app), "tile-1-0", "{what}: OK on the rail goes to its cards, where it was");

        // Home from deep in the rows: the first card of the first row.
        act(app, Action::Down);
        act(app, Action::Down);
        assert_eq!(state(app, |s| s.get_big_row()), if two { 2 } else { 3 }, "{what}");
        act(app, Action::Home);
        assert_eq!(focused(app), "tile-0-0", "{what}: Home");
        assert_eq!(state(app, |s| s.get_big_row()), 0, "{what}: Home shows the first row");
        assert!(app.borrow().sent().iter().any(|m| matches!(m, UiMessage::Home)), "{what}: Home tells the daemon");

        // Settings opens Settings; Home from there comes back to the first card.
        act(app, Action::Down);
        act(app, Action::Down);
        assert!(common::focus(app, SETTINGS));
        act(app, Action::Ok);
        assert_eq!(app.borrow().current_screen(), "settings", "{what}");
        act(app, Action::Home);
        assert_eq!(focused(app), "tile-0-0", "{what}: Home from Settings");
        assert_eq!(state(app, |s| s.get_big_row()), 0, "{what}");
    }
}

#[test]
fn back_from_another_screen_returns_to_the_card() {
    common::init();
    let rig = random::Rig::named(ROWS, Options::default());
    let app = &rig.app;
    on_discover_rail(app, 1.0, false);
    act(app, Action::Down);
    act(app, Action::Down);
    act(app, Action::Right);
    assert_eq!(focused(app), "tile-2-0", "Play has one card");
    // The tile menu (Menu) opens Tiles; Back returns to the card.
    act(app, Action::Menu);
    assert_ne!(app.borrow().current_screen(), SHELL, "the tile menu is open");
    act(app, Action::Back);
    for _ in 0..3 {
        if app.borrow().current_screen() == SHELL {
            break;
        }
        act(app, Action::Back);
    }
    assert_eq!(app.borrow().current_screen(), SHELL);
    assert_eq!(focused(app), "tile-2-0", "back on the card it was on");
    assert!(focused_in_view(app));
}

#[test]
fn the_page_is_the_owners_at_1080p() {
    common::init();
    let rig = random::Rig::named(OWNER_ROWS, Options::default());
    let app = &rig.app;
    on_discover_rail(app, 1.0, false);
    // The design at 1920 x 1080: the rail 288 px wide, the page 64 px from
    // it and from the right edge; three big cards and four small ones
    // across, 24 px apart.
    let (x0, y0, w0, h0) = rect_of(app, "tile-0-0");
    let (x2, y2, w2, _) = rect_of(app, "tile-0-2");
    let (xs0, ys0, ws, hs) = rect_of(app, "tile-1-0");
    let (xs3, _, _, _) = rect_of(app, "tile-1-3");
    let big = (1920.0 - 288.0 - 128.0 - 48.0) / 3.0;
    let small = (1920.0 - 288.0 - 128.0 - 72.0) / 4.0;
    assert!((x0 - 352.0).abs() < 1.0, "the page starts at 352 px: {x0}");
    assert!((w0 - big).abs() < 1.0 && (w2 - big).abs() < 1.0, "three across: {w0}");
    assert!((x2 + w2 - (1920.0 - 64.0)).abs() < 1.0, "the third at the right margin: {}", x2 + w2);
    assert_eq!(y0, y2, "one line");
    assert!((ws - small).abs() < 1.0, "four across: {ws}");
    assert!((xs3 - (352.0 + 3.0 * (small + 24.0))).abs() < 1.0, "24 px apart: {xs3}");
    assert!((xs0 - x0).abs() < 1.0, "both rows start together");
    assert!(ys0 > y0 + h0, "the small row under the big one");
    assert!(ys0 + hs < 1080.0 - 60.0, "room for the key hints under it: {}", ys0 + hs);
    assert!(h0 > big / 2.0, "a big card is its 2:1 picture and its words: {h0}");
    // The rail: its entries 144 px down, Settings at the bottom.
    let (rx, ry, rw, _) = rect_of(app, &rail(0));
    assert!((rx - 20.0).abs() < 1.0 && (rw - 248.0).abs() < 1.0, "the rail's entries: {rx} {rw}");
    assert!((ry - 144.0).abs() < 1.0, "144 px down: {ry}");
    let (_, sy, _, sh) = rect_of(app, SETTINGS);
    assert!((sy + sh - (1080.0 - 36.0)).abs() < 1.0, "Settings 36 px above the bottom: {}", sy + sh);
}

#[test]
fn many_apps_and_rows_stay_in_view() {
    common::init();
    let rig = random::Rig::named(MANY_ROWS, Options::default());
    let app = &rig.app;
    for text in [1.0, 2.0] {
        on_discover_rail(app, text, false);
        let count = state(app, |s| s.get_big().row_count());
        assert_eq!(count, 10, "{text}x: nine apps and Add an app");
        assert_eq!(state(app, |s| s.get_big_note()), "9 apps", "{text}x");
        for i in 1..count {
            act(app, Action::Right);
            assert_eq!(focused(app), format!("tile-0-{i}"), "{text}x");
            assert!(focused_in_view(app), "{text}x: tile-0-{i} is in view");
        }
        act(app, Action::Down);
        assert!(focused_in_view(app), "{text}x: the small row's card is in view");
        act(app, Action::Home);
        assert!(focused_in_view(app), "{text}x: back at the start, in view");
    }
}

#[test]
fn the_playing_app_shows_how_far_it_has_played() {
    common::init();
    let rig = random::Rig::named(OWNER_ROWS, Options::default());
    let app = &rig.app;
    on_discover_rail(app, 1.0, false);
    app.borrow_mut().receive(DaemonMessage::UiSettings {
        on_screen_keyboard: Default::default(),
        home_widgets: Default::default(),
        code_asks: Default::default(),
        show_now_playing: true,
        ui_sounds: false,
        screen_mode: Some(launcher_core::config::ScreenMode::SharedPc),
    });
    app.borrow_mut().receive(DaemonMessage::NowPlaying {
        session: Some(protocol::NowPlaying {
            source: Some("Night Signal".into()),
            title: Some("Static on channel four".into()),
            playing: true,
            ..protocol::NowPlaying::default()
        }),
    });
    app.borrow_mut().receive(DaemonMessage::Running { app_ids: vec!["app-0-2".into()], background: vec![] });
    common::settle();
    let cards = state(app, |s| s.get_big());
    let card = |i: usize| cards.row_data(i).expect("a card");
    assert!(card(1).playing, "Night Signal plays");
    assert_eq!(card(1).kicker, "Now playing");
    assert_eq!(card(1).sub, "Static on channel four");
    assert_eq!(card(1).label, "Night Signal, now playing: Static on channel four");
    assert_eq!(card(2).kicker, "Still open", "Field Notes runs");
    assert!(!card(0).playing && card(0).kicker.is_empty(), "The Quiet Miles: just its name");
}

// ----- Pictures -----

fn out_dir() -> PathBuf {
    let dir = std::env::var_os("TENFOOT_SHOTS_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../shots/slint/discover-rail"));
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

/// The design's time, date and weather, the first title playing at 60 %
/// and the second still open (DEMO data).
fn owners_page(app: &AppRc) {
    app.borrow_mut().receive(DaemonMessage::UiSettings {
        on_screen_keyboard: Default::default(),
        home_widgets: Default::default(),
        code_asks: Default::default(),
        show_now_playing: true,
        ui_sounds: false,
        screen_mode: Some(launcher_core::config::ScreenMode::SharedPc),
    });
    app.borrow_mut().receive(DaemonMessage::NowPlaying {
        session: Some(protocol::NowPlaying {
            source: Some("The Quiet Miles".into()),
            title: Some("The road turns north".into()),
            playing: false,
            ..protocol::NowPlaying::default()
        }),
    });
    app.borrow_mut().receive(DaemonMessage::Running { app_ids: vec!["app-0-1".into()], background: vec![] });
    common::settle();
    let a = app.borrow();
    let ui = a.ui();
    let home = ui.global::<HomeData>();
    home.set_has_weather(true);
    let ink = tenfoot_ui::icons::WeatherInk { text: "#ffffff", sun: "#ffffff", rain: "#ffffff" };
    home.set_now_icon(tenfoot_ui::icons::image(&tenfoot_ui::icons::weather(
        launcher_core::weather::WeatherKind::Clear,
        &ink,
    )));
    home.set_temperature("72°".into());
    home.set_time("8:42".into());
    home.set_period("PM".into());
    home.set_date_short("Thu, Dec 8".into());
    ui.global::<DiscoverRailState>().set_weather_words("Clear skies".into());
    let p = ui.global::<NowPlaying>();
    p.set_position_ms(60_000);
    p.set_duration_ms(100_000);
    p.set_since_ms(0);
}

#[test]
#[ignore = "writes pictures; run with --ignored"]
fn discover_rail_pictures() {
    common::init();
    let out = out_dir();
    let rig = random::Rig::named(OWNER_ROWS, Options::default());
    let app = &rig.app;
    for (name, text, lite) in [("1x", 1.0, false), ("lite-1x", 1.0, true), ("1.5x", 1.5, false), ("2x", 2.0, false)] {
        on_discover_rail(app, text, lite);
        owners_page(app);
        common::settle();
        save(app, &out, &format!("discover-rail-DEMO-{name}"));
        act(app, Action::Left);
        save(app, &out, &format!("discover-rail-DEMO-rail-{name}"));
        act(app, Action::Down);
        save(app, &out, &format!("discover-rail-DEMO-rail-television-{name}"));
    }
    for (style_name, style) in common::FOCUS_STYLES {
        on_discover_rail(app, 1.0, false);
        owners_page(app);
        common::set_focus_style(app, style);
        assert!(common::focus(app, "tile-0-1"));
        save(app, &out, &format!("discover-rail-DEMO-focus-{style_name}"));
    }
    common::set_focus_style(app, tenfoot_ui::FocusStyle::Lift);
    on_discover_rail(app, 1.0, false);
    owners_page(app);
    assert!(common::focus(app, SETTINGS));
    save(app, &out, "discover-rail-DEMO-settings-1x");
    on_discover_rail(app, 1.0, false);
    owners_page(app);
    act(app, Action::Down);
    act(app, Action::Right);
    save(app, &out, "discover-rail-DEMO-small-row-1x");

    // Many apps: the row slides; a long row name on the rail.
    let rig = random::Rig::named(MANY_ROWS, Options::default());
    let app = &rig.app;
    on_discover_rail(app, 1.0, false);
    owners_page(app);
    assert!(common::focus(app, "tile-0-7"));
    save(app, &out, "discover-rail-DEMO-many-1x");
    assert!(shown(app, &rail(2)));
}

/// The shell contract's walk at 2x text (one row on the page): from the
/// first card the arrows reach every card, the rail and Settings.
#[test]
fn every_card_is_reached_at_2x() {
    common::init();
    let app = common::app();
    common::show(&app, SHELL, "", common::display(false, 2.0));
    let mut failures = Vec::new();
    common::checks::reachable(&app, "discover-rail (2x)", SHELL, "", &mut failures);
    assert!(failures.is_empty(), "{failures:?}");
}
