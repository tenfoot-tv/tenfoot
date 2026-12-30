//! The Dock (the owner's picks of 29 December 2026) with the remote: the
//! ends of the dock and the corner stay put, Up reaches what plays and the
//! weather, OK opens and closes them, Back, Down and Home close them, rows
//! change with Up and Down, and both settings (the panels, the selected
//! app's size). The words on see-through panels keep 7:1 on any picture.
//! The shell contract tests cover the rest.
//!
//!   cargo test -p tenfoot-ui --test dock
//!
//! `dock_pictures` (ignored) draws it with real apps (the folder that
//! `readme_shots readme_apps` makes) into shots/slint/dock/ or
//! `TENFOOT_SHOTS_DIR`.

mod common;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use common::checks;
use launcher_core::config::{ConfigPaths, WidgetPlacement};
use launcher_core::protocol::{Action, DaemonMessage, MediaRequest, UiMessage};
use launcher_core::skin::HexColor;
use slint::{ComponentHandle, Image, Rgba8Pixel, SharedPixelBuffer};
use tenfoot_ui::app::AppRc;
use tenfoot_ui::data::{Row, Tile, TileAction, TileColors, build_rows, config_rows, monogram, sample_rows};
use tenfoot_ui::{DockState, DockTokens, HomeData, NowPlaying, Tokens};

const SHELL: &str = "dock";
const SONG: &str = "dock-song";
const WEATHER: &str = "dock-weather";
const SETTINGS: &str = "dock-settings";
const PLAY: &str = "now-playing-play-pause";

fn act(app: &AppRc, action: Action) {
    app.borrow_mut().action(action);
    common::settle();
    app.borrow_mut().refresh_focus(false);
}

fn focused(app: &AppRc) -> String {
    app.borrow().focused().unwrap_or_default()
}

fn open(app: &AppRc) -> String {
    app.borrow().ui().global::<DockState>().get_open().to_string()
}

fn app_tile(id: &str, name: &str) -> Tile {
    Tile {
        id: id.into(),
        name: name.into(),
        icon: monogram(name),
        colors: TileColors::Plain,
        action: TileAction::App,
        running: false,
    }
}

fn row(id: &str, title: &str, names: &[&str]) -> Row {
    let tiles = names.iter().map(|n| app_tile(&format!("{id}-{}", n.to_lowercase().replace(' ', "-")), n)).collect();
    Row { id: id.into(), title: title.into(), tiles, most_used: false }
}

const LONG: [&str; 12] = [
    "YouTube",
    "Jellyfin",
    "Stremio",
    "The Roku Channel",
    "Netflix",
    "Plex",
    "Kodi",
    "Pluto TV",
    "Tubi",
    "Crunchyroll",
    "Disney+",
    "Prime Video",
];

fn three_rows() -> Vec<Row> {
    vec![
        row("watch", "Watch", &["YouTube", "Jellyfin", "Stremio", "The Roku Channel"]),
        row("listen", "Listen", &["Spotify", "Bandcamp"]),
        row("play", "Play", &["Steam"]),
    ]
}

fn set_rows(app: &AppRc, rows: Vec<Row>) {
    app.borrow_mut().set_rows_for_test(rows);
    common::settle();
    app.borrow_mut().refresh_focus(false);
}

fn set_options(app: &AppRc, options: &[(&str, &str)]) {
    let list: BTreeMap<String, String> = options.iter().map(|(k, v)| ((*k).into(), (*v).into())).collect();
    let options = BTreeMap::from([(SHELL.to_string(), list)]);
    app.borrow_mut().receive(DaemonMessage::ShellSettings { options, skins: BTreeMap::new() });
    common::settle();
    app.borrow_mut().refresh_focus(false);
}

fn width_of(app: &AppRc, id: &str) -> f32 {
    let items = app.borrow().items();
    items.into_iter().find(|i| i.id == id).unwrap_or_else(|| panic!("{id} is on screen")).rect.width
}

#[test]
fn dock() {
    common::init();
    let app = common::app();
    let ui = app.borrow().ui().clone_strong();
    remote(&app);
    player(&app);
    rows(&app);
    the_focus_goes_with_its_app(&app);
    set_rows(&app, three_rows());
    settings(&app);
    corner_widgets(&app);
    no_apps(&app);
    set_rows(&app, sample_rows());
    readable_on_any_picture(&app);
    drop(ui);

    // The contract's checks, quicker than the whole contract while the screen changes.
    let mut failures = Vec::new();
    for rows in [sample_rows(), three_rows(), vec![row("watch", "Watch", &LONG)]] {
        set_rows(&app, rows.clone());
        for view in tenfoot_ui::screens::find(SHELL).expect("registered").views {
            for (scale, lite) in [(1.0, false), (1.25, false), (1.5, true), (2.0, false)] {
                for same in ["wide", "same"] {
                    common::show(&app, SHELL, view, common::display(lite, scale));
                    set_options(&app, &[("selected-app", same)]);
                    let name = format!("{} {} apps {scale}x {same}", common::label(SHELL, view), rows[0].tiles.len());
                    checks::one_focus(&app, &name, "at first", &mut failures);
                    checks::no_clipped_text(&app, SHELL, view, scale, &mut failures);
                    checks::texts_inside_window(&app, &name, &mut failures);
                    checks::focusables_apart(&app, &name, &mut failures);
                }
            }
        }
    }
    assert!(failures.is_empty(), "{} problems:\n{}", failures.len(), failures.join("\n"));
}

fn remote(app: &AppRc) {
    common::show(app, SHELL, "", common::display(false, 1.0));
    assert_eq!(focused(app), "tile-0-0");
    let (lit, rest) = (width_of(app, "tile-0-0"), width_of(app, "tile-0-1"));
    assert!(lit > 1.5 * rest, "the selected app opens up wide: {lit} beside {rest}");
    act(app, Action::Left);
    assert_eq!(focused(app), "tile-0-0", "the first app's left end");
    for want in ["tile-0-1", "tile-0-2", "tile-0-2"] {
        act(app, Action::Right);
        assert_eq!(focused(app), want);
    }
    act(app, Action::Down);
    assert_eq!(focused(app), "tile-0-2", "nothing under the only row");

    // Up: the weather. No app is selected while the focus is up there.
    act(app, Action::Up);
    assert_eq!((focused(app).as_str(), open(app).as_str()), (WEATHER, ""));
    assert!((width_of(app, "tile-0-0") - width_of(app, "tile-0-2")).abs() < 1.0, "all the same size");
    act(app, Action::Up);
    act(app, Action::Left);
    assert_eq!(focused(app), WEATHER, "the corner's left end");
    act(app, Action::Down);
    assert_eq!(focused(app), "tile-0-2", "back to the app it was on");

    // OK opens the forecast in the dock's place; OK, Back, Right, Down and Home close it.
    let start = |app: &AppRc| {
        act(app, Action::Home);
        act(app, Action::Right);
        act(app, Action::Up);
        act(app, Action::Ok);
        assert_eq!((focused(app).as_str(), open(app).as_str()), (WEATHER, "weather"));
        assert!(app.borrow().items().iter().all(|i| !i.id.starts_with("tile-")), "the dock is away");
    };
    for (action, lands) in [
        (Action::Ok, WEATHER),
        (Action::Back, WEATHER),
        (Action::Right, SETTINGS),
        (Action::Down, "tile-0-1"),
        (Action::Home, "tile-0-0"),
    ] {
        start(app);
        act(app, action);
        assert_eq!((focused(app).as_str(), open(app).as_str()), (lands, ""), "{action:?}");
        assert!(app.borrow().items().iter().any(|i| i.id == "tile-0-0"), "{action:?}: the dock is back");
    }

    // Settings and back: on the app it was on.
    act(app, Action::Home);
    act(app, Action::Right);
    act(app, Action::Up);
    act(app, Action::Right);
    act(app, Action::Right);
    assert_eq!(focused(app), SETTINGS, "the corner's right end");
    act(app, Action::Ok);
    assert_eq!(app.borrow().current_screen(), "settings");
    while app.borrow().current_screen() != SHELL {
        act(app, Action::Back);
    }
    assert_eq!(focused(app), "tile-0-1");
}

fn player(app: &AppRc) {
    common::show(app, SHELL, "now-playing", common::display(false, 1.0));
    assert_eq!((focused(app).as_str(), open(app).as_str()), (SONG, "song"), "the view shows the player open");
    act(app, Action::Back);
    assert_eq!((focused(app).as_str(), open(app).as_str()), (SONG, ""));
    act(app, Action::Down);
    assert_eq!(focused(app), "tile-0-0");
    act(app, Action::Up);
    assert_eq!(focused(app), SONG, "what plays comes before the weather");
    act(app, Action::Ok);
    assert_eq!((focused(app).as_str(), open(app).as_str()), (PLAY, "song"), "right on Pause");
    let sent = app.borrow().sent().len();
    act(app, Action::Ok);
    assert!(app.borrow().sent()[sent..].contains(&UiMessage::Media(MediaRequest::PlayPause)));
    for (action, lands) in [
        (Action::Left, "now-playing-previous"),
        (Action::Left, "now-playing-previous"),
        (Action::Right, PLAY),
        (Action::Right, "now-playing-next"),
        (Action::Up, SONG),
        (Action::Down, PLAY),
    ] {
        act(app, action);
        assert_eq!((focused(app).as_str(), open(app).as_str()), (lands, "song"), "{action:?}");
    }
    assert!(app.borrow().items().iter().any(|i| i.id == "tile-0-0"), "the apps stay on screen");
    act(app, Action::Down);
    assert_eq!((focused(app).as_str(), open(app).as_str()), ("tile-0-0", ""), "moving on closes it");

    // The song counts on while its card is open.
    act(app, Action::Up);
    act(app, Action::Ok);
    let progress = || app.borrow().ui().global::<NowPlaying>().get_progress();
    let before = progress();
    i_slint_backend_testing::mock_elapsed_time(std::time::Duration::from_millis(3100));
    common::settle();
    assert!(progress() > before, "{before} then {}", progress());
    // The music ends: the card goes and the focus stays somewhere.
    app.borrow().ui().global::<NowPlaying>().set_shown(false);
    common::settle();
    app.borrow_mut().refresh_focus(false);
    assert_ne!(focused(app), PLAY);
    assert_ne!(focused(app), "");
}

fn rows(app: &AppRc) {
    common::show(app, SHELL, "", common::display(false, 1.0));
    set_rows(app, three_rows());
    act(app, Action::Home);
    for (action, lands) in [
        (Action::Right, "tile-0-1"),
        (Action::Right, "tile-0-2"),
        (Action::Down, "tile-1-1"),
        (Action::Down, "tile-2-0"),
        (Action::Down, "tile-2-0"),
        (Action::Up, "tile-1-0"),
        (Action::Up, "tile-0-0"),
        (Action::Up, WEATHER),
        (Action::Down, "tile-0-0"),
    ] {
        act(app, action);
        assert_eq!(focused(app), lands, "{action:?}");
    }
    // More apps than fit: the one with the focus is always wholly in the dock.
    set_rows(app, vec![row("watch", "Watch", &LONG)]);
    act(app, Action::Home);
    let inside = |id: &str| {
        let items = app.borrow().items();
        let r = items.into_iter().find(|i| i.id == id).expect("on screen").rect;
        assert!(r.x >= 95.0 && r.x + r.width <= 1825.0, "{id}: {} to {}", r.x, r.x + r.width);
    };
    for n in 1..LONG.len() {
        act(app, Action::Right);
        inside(&format!("tile-0-{n}"));
    }
    for n in (0..LONG.len() - 1).rev() {
        act(app, Action::Left);
        inside(&format!("tile-0-{n}"));
    }
}

/// The selected app moves in its row (another app was added or removed): the
/// focus goes with it, so the wide tile is always the one OK opens.
fn the_focus_goes_with_its_app(app: &AppRc) {
    set_rows(app, vec![row("watch", "Watch", &["YouTube", "Netflix", "Stremio"])]);
    act(app, Action::Home);
    act(app, Action::Right);
    assert_eq!(focused(app), "tile-0-1");
    set_rows(app, vec![row("watch", "Watch", &["Plex", "YouTube", "Netflix", "Stremio"])]);
    assert_eq!(focused(app), "tile-0-2", "still on Netflix");
    assert_eq!(app.borrow().ui().global::<DockState>().get_col(), 2);
    set_rows(app, vec![row("watch", "Watch", &["YouTube", "Stremio"])]);
    assert_eq!(focused(app), "tile-0-0", "Netflix is gone: the first app");
    assert_eq!(app.borrow().ui().global::<DockState>().get_col(), 0);
}

fn settings(app: &AppRc) {
    set_rows(app, sample_rows());
    set_options(app, &[]);
    act(app, Action::Home);
    let ui = app.borrow().ui().clone_strong();
    let state_of = |ui: &tenfoot_ui::AppWindow| {
        let s = ui.global::<DockState>();
        (s.get_solid(), s.get_same_size())
    };
    assert_eq!(state_of(&ui), (false, false), "see-through and wide, as it comes");
    set_options(app, &[("panels", "solid"), ("selected-app", "same")]);
    assert_eq!(state_of(&ui), (true, true));
    let (lit, rest) = (width_of(app, "tile-0-0"), width_of(app, "tile-0-1"));
    assert!((lit - rest).abs() < 1.0, "the same size: {lit} and {rest}");
    set_options(app, &[]);
}

fn corner_widgets(app: &AppRc) {
    let place = |list: &[(&str, &str)]| {
        let list =
            list.iter().map(|(w, s)| WidgetPlacement { widget: (*w).into(), on: true, slot: (*s).into() }).collect();
        app.borrow_mut().receive(DaemonMessage::UiSettings {
            on_screen_keyboard: Default::default(),
            home_widgets: BTreeMap::from([(SHELL.to_string(), list)]),
            code_asks: Default::default(),
            show_now_playing: true,
            ui_sounds: false,
            screen_mode: Some(launcher_core::config::ScreenMode::SharedPc),
        });
        common::settle();
        app.borrow_mut().refresh_focus(false);
    };
    place(&[("network", "left"), ("weather", "middle"), ("clock", "right")]);
    act(app, Action::Home);
    act(app, Action::Up);
    assert_eq!(focused(app), "dock-network");
    act(app, Action::Ok);
    assert_eq!(app.borrow().current_screen(), "network");
    act(app, Action::Back);
    assert_eq!((app.borrow().current_screen(), focused(app).as_str()), (SHELL, "tile-0-0"), "on the app it was on");
    act(app, Action::Up);
    act(app, Action::Right);
    assert_eq!(focused(app), WEATHER);
    place(&[("weather", "left"), ("clock", "right")]);
}

fn no_apps(app: &AppRc) {
    set_rows(app, build_rows(&[], &[], Path::new(".")));
    act(app, Action::Home);
    assert_eq!(focused(app), "tile-0-0", "Add an app");
    assert!(app.borrow().ui().global::<DockState>().get_empty());
}

fn gray_picture(app: &AppRc, level: u8) {
    let mut buf = SharedPixelBuffer::<Rgba8Pixel>::new(320, 180);
    buf.make_mut_slice().fill(Rgba8Pixel { r: level, g: level, b: level, a: 255 });
    let ui = app.borrow().ui().clone_strong();
    tenfoot_ui::skin::set_wallpaper(&ui, Some(Image::from_rgba8(buf)));
    common::settle();
}

/// The see-through panels on black to white pictures: the words on them keep
/// 7:1, measured on the pixels between the dock's edge and its first app.
fn readable_on_any_picture(app: &AppRc) {
    common::show(app, SHELL, "", common::display(false, 1.0));
    let ui = app.borrow().ui().clone_strong();
    let text = ui.global::<Tokens>().get_color_text();
    let hex = |r: u8, g: u8, b: u8| HexColor::parse(&format!("#{r:02x}{g:02x}{b:02x}")).expect("a color");
    let ink = hex(text.red(), text.green(), text.blue());
    let own = ui.global::<DockTokens>().get_clear();
    assert!((0.4..0.7).contains(&own), "the cat picture shows through: {own}");
    let mut last = 0.0;
    for level in [0u8, 60, 110, 160, 210, 255] {
        gray_picture(app, level);
        let clear = ui.global::<DockTokens>().get_clear();
        assert!(clear >= last && clear < 1.0, "{level}: {clear}");
        last = clear;
        let shot = ui.window().take_snapshot().expect("a snapshot");
        // Just under the dock's top edge, over the second app.
        let first = app.borrow().items().into_iter().find(|i| i.id == "tile-0-1").expect("an app").rect;
        let (x, y) = ((first.x + first.width / 2.0) as usize, (first.y + 4.0) as usize);
        let p = shot.as_slice()[y * shot.width() as usize + x];
        let ratio = ink.contrast(&hex(p.r, p.g, p.b));
        println!("on {level}: {:.0}% dark, {ratio:.2}:1", clear * 100.0);
        assert!(ratio >= 7.0, "on {level}: {ratio:.2}:1");
    }
}

// ------------------------------------------------------------ pictures

fn out_dir() -> PathBuf {
    let dir = std::env::var_os("TENFOOT_SHOTS_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../shots/slint/dock"));
    std::fs::create_dir_all(&dir).expect("the pictures folder");
    dir
}

fn save(app: &AppRc, name: &str) {
    let shot = app.borrow().ui().window().take_snapshot().expect("a snapshot");
    let file = std::fs::File::create(out_dir().join(format!("{name}.png"))).expect("the picture file");
    let mut enc = png::Encoder::new(std::io::BufWriter::new(file), shot.width(), shot.height());
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    let mut w = enc.write_header().expect("a PNG header");
    w.write_image_data(shot.as_bytes()).expect("the pixels");
}

#[test]
#[ignore = "writes pictures; run with --ignored"]
fn dock_pictures() {
    common::init();
    let app = common::app();
    let ui = app.borrow().ui().clone_strong();
    let config = std::env::var_os("TENFOOT_README_CONFIG").map(PathBuf::from);
    let real =
        config.and_then(|dir| config_rows(&ConfigPaths::new(dir)).ok().map(|c| c.rows)).unwrap_or_else(sample_rows);
    // Every real app in one row, and the rows as they are.
    let all: Vec<Tile> = real.iter().flat_map(|r| &r.tiles).filter(|t| t.action == TileAction::App).cloned().collect();
    let one = |n: usize| {
        vec![Row {
            id: "apps".into(),
            title: "Apps".into(),
            tiles: all.iter().take(n).cloned().collect(),
            most_used: false,
        }]
    };
    let shot = |name: &str| {
        let h = ui.global::<HomeData>();
        h.set_time("7:30".into());
        h.set_period("PM".into());
        common::settle();
        save(&app, name);
    };
    common::show(&app, SHELL, "", common::display(false, 1.0));
    set_rows(&app, one(8));
    act(&app, Action::Home);
    shot("home");
    act(&app, Action::Right);
    act(&app, Action::Right);
    shot("home-third-app");
    act(&app, Action::Up);
    shot("corner");
    act(&app, Action::Ok);
    shot("weather");
    set_options(&app, &[("selected-app", "same")]);
    act(&app, Action::Home);
    shot("same-size");
    set_options(&app, &[("panels", "solid")]);
    shot("solid");
    act(&app, Action::Up);
    act(&app, Action::Ok);
    shot("solid-weather");
    set_options(&app, &[("themed-icons", "on")]);
    act(&app, Action::Home);
    shot("themed-icons");
    set_options(&app, &[]);
    for (view, name) in [("now-playing", "player"), ("now-playing-long", "player-long")] {
        common::show(&app, SHELL, view, common::display(false, 1.0));
        shot(name);
        act(&app, Action::Down);
        shot(&format!("{name}-buttons"));
        act(&app, Action::Down);
        shot(&format!("{name}-closed"));
    }
    common::show(&app, SHELL, "", common::display(false, 1.0));
    set_rows(&app, real);
    act(&app, Action::Home);
    shot("rows");
    act(&app, Action::Down);
    shot("rows-second");
    set_rows(&app, one(12));
    act(&app, Action::Home);
    shot("many");
    for _ in 0..5 {
        act(&app, Action::Right);
    }
    shot("many-middle");
    set_rows(&app, build_rows(&[], &[], Path::new(".")));
    act(&app, Action::Home);
    shot("no-apps");
    set_rows(&app, one(8));
    for scale in [1.25, 1.5, 2.0] {
        for view in ["", "weather", "now-playing-long"] {
            common::show(&app, SHELL, view, common::display(false, scale));
            shot(&format!("{}-{scale}x", if view.is_empty() { "home" } else { view }));
        }
    }
    common::show(&app, SHELL, "", common::display(false, 1.0));
    gray_picture(&app, 235);
    shot("bright-picture");
}
