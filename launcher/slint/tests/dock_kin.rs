//! No Dock and App Grid, the two home screens made of the Dock's parts (the
//! owner's picks of 29 and 30 December 2026): the way of the arrows where it
//! differs from the Dock's, and the words on the bare picture. tests/dock.rs
//! checks what they share; the shell contract tests cover the rest.
//!
//!   cargo test -p tenfoot-ui --test dock_kin
//!
//! `dock_kin_pictures` (ignored) draws both with real apps (the folder that
//! `readme_shots readme_apps` makes) into shots/slint/dock-kin/ or
//! `TENFOOT_SHOTS_DIR`.

mod common;

use std::path::{Path, PathBuf};

use launcher_core::config::ConfigPaths;
use launcher_core::protocol::Action;
use launcher_core::skin::HexColor;
use slint::{ComponentHandle, Image, Rgba8Pixel, SharedPixelBuffer};
use tenfoot_ui::app::AppRc;
use tenfoot_ui::data::{Row, Tile, TileAction, TileColors, build_rows, config_rows, monogram, sample_rows};
use tenfoot_ui::{AppGridState, DockState, HomeData, Tokens};

const KIN: [&str; 2] = ["no-dock", "app-grid"];

fn act(app: &AppRc, action: Action) -> String {
    app.borrow_mut().action(action);
    common::settle();
    app.borrow_mut().refresh_focus(false);
    app.borrow().focused().unwrap_or_default()
}

fn row(id: &str, title: &str, count: usize) -> Row {
    let tile = |i: usize| Tile {
        id: format!("{id}-{i}"),
        name: format!("App {i}"),
        icon: monogram("App"),
        colors: TileColors::Plain,
        action: TileAction::App,
        running: false,
    };
    Row { id: id.into(), title: title.into(), tiles: (0..count).map(tile).collect(), most_used: false }
}

fn set_rows(app: &AppRc, rows: Vec<Row>) {
    app.borrow_mut().set_rows_for_test(rows);
    common::settle();
    app.borrow_mut().refresh_focus(false);
}

#[test]
fn dock_kin() {
    common::init();
    let app = common::app();
    lines_of_the_grid(&app);
    ways_of_no_dock(&app);
    readable_on_any_picture(&app);
}

/// Up and Down go line by line, the page follows, and Home goes back up.
fn lines_of_the_grid(app: &AppRc) {
    common::show(app, "app-grid", "", common::display(false, 1.0));
    set_rows(app, vec![row("favorites", "Favorites", 3), row("apps", "Apps", 40)]);
    let ui = app.borrow().ui().clone_strong();
    assert_eq!(ui.global::<AppGridState>().get_across(), 6);
    act(app, Action::Home);
    assert_eq!(act(app, Action::Right), "tile-0-1");
    assert_eq!(act(app, Action::Down), "tile-1-1");
    assert_eq!(act(app, Action::Down), "tile-1-7");
    for _ in 0..5 {
        act(app, Action::Down);
    }
    assert_eq!(act(app, Action::Down), "tile-1-37", "the last, short line");
    let height = ui.window().size().height as f32;
    let shown = app.borrow().items().into_iter().find(|i| i.id == "tile-1-37").expect("the last app").rect;
    assert!(shown.y > 0.0 && shown.y + shown.height < height, "the page followed: {shown:?}");
    assert_eq!(act(app, Action::Home), "tile-0-0");
    // The corner: the weather, Settings, then the time.
    assert_eq!(act(app, Action::Up), "dock-weather");
    assert_eq!(act(app, Action::Right), "dock-settings");
    assert_eq!(act(app, Action::Down), "tile-0-0");
}

/// The weather stands at the left, the network and Settings at the right.
fn ways_of_no_dock(app: &AppRc) {
    common::show(app, "no-dock", "", common::display(false, 1.0));
    act(app, Action::Home);
    assert_eq!(act(app, Action::Up), "dock-weather");
    assert_eq!(act(app, Action::Right), "dock-network");
    assert_eq!(act(app, Action::Right), "dock-settings");
    assert_eq!(act(app, Action::Left), "dock-network");
    assert_eq!(act(app, Action::Left), "dock-weather");
    act(app, Action::Ok);
    let open = || app.borrow().ui().global::<DockState>().get_open().to_string();
    assert_eq!(open(), "weather");
    assert_eq!(act(app, Action::Back), "dock-weather");
    assert_eq!(open(), "");
    assert_eq!(act(app, Action::Down), "tile-0-0");
}

fn gray_picture(app: &AppRc, level: u8) {
    let mut buf = SharedPixelBuffer::<Rgba8Pixel>::new(64, 36);
    buf.make_mut_slice().fill(Rgba8Pixel::new(level, level, level, 255));
    let ui = app.borrow().ui().clone_strong();
    tenfoot_ui::skin::set_wallpaper(&ui, Some(Image::from_rgba8(buf)));
    common::settle();
}

/// The words lie on the picture itself, darkened behind them: 7:1 on black to
/// white pictures, measured at the edge of every place with words.
fn readable_on_any_picture(app: &AppRc) {
    for shell in KIN {
        common::show(app, shell, "", common::display(false, 1.0));
        act(app, Action::Home);
        let ui = app.borrow().ui().clone_strong();
        let hex = |r: u8, g: u8, b: u8| HexColor::parse(&format!("#{r:02x}{g:02x}{b:02x}")).expect("a color");
        let text = ui.global::<Tokens>().get_color_text();
        let ink = hex(text.red(), text.green(), text.blue());
        let words: Vec<_> = app.borrow().items().into_iter().filter(|i| i.id.starts_with("dock-")).collect();
        assert!(words.len() >= 2, "{shell}: {words:?}");
        for level in [0u8, 110, 210, 255] {
            gray_picture(app, level);
            let shot = ui.window().take_snapshot().expect("a snapshot");
            let at = |x: f32, y: f32| {
                let p = shot.as_slice()[y as usize * shot.width() as usize + x as usize];
                ink.contrast(&hex(p.r, p.g, p.b))
            };
            for i in &words {
                let ratio = at(i.rect.x + 2.0, i.rect.y + i.rect.height - 2.0);
                assert!(ratio >= 7.0, "{shell}, {} on {level}: {ratio:.2}:1", i.id);
            }
            // The left edge beside the row's name and the selected app's.
            let bottom = [0.68, 0.8, 0.97].map(|y| at(20.0, y * shot.height() as f32));
            assert!(bottom.iter().all(|r| *r >= 7.0), "{shell} on {level}: {bottom:?}");
        }
    }
}

// ------------------------------------------------------------ pictures

fn save(app: &AppRc, name: &str) {
    let dir = std::env::var_os("TENFOOT_SHOTS_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../shots/slint/dock-kin"));
    std::fs::create_dir_all(&dir).expect("the pictures folder");
    let h = app.borrow().ui().clone_strong();
    h.global::<HomeData>().set_time("7:30".into());
    h.global::<HomeData>().set_period("PM".into());
    common::settle();
    let shot = h.window().take_snapshot().expect("a snapshot");
    let file = std::fs::File::create(dir.join(format!("{name}.png"))).expect("the picture file");
    let mut enc = png::Encoder::new(std::io::BufWriter::new(file), shot.width(), shot.height());
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    let mut w = enc.write_header().expect("a PNG header");
    w.write_image_data(shot.as_bytes()).expect("the pixels");
}

#[test]
#[ignore = "writes pictures; run with --ignored"]
fn dock_kin_pictures() {
    common::init();
    let app = common::app();
    let config = std::env::var_os("TENFOOT_README_CONFIG").map(PathBuf::from);
    let real =
        config.and_then(|dir| config_rows(&ConfigPaths::new(dir)).ok().map(|c| c.rows)).unwrap_or_else(sample_rows);
    for shell in KIN {
        let shot = |name: &str| save(&app, &format!("{shell}-{name}"));
        common::show(&app, shell, "", common::display(false, 1.0));
        set_rows(&app, real.clone());
        act(&app, Action::Home);
        shot("home");
        act(&app, Action::Right);
        act(&app, Action::Right);
        shot("third-app");
        act(&app, Action::Down);
        shot("next-row");
        act(&app, Action::Home);
        act(&app, Action::Up);
        shot("corner");
        act(&app, Action::Ok);
        shot("weather");
        common::show(&app, shell, "now-playing", common::display(false, 1.0));
        shot("player");
        common::show(&app, shell, "", common::display(false, 1.0));
        set_rows(&app, vec![row("favorites", "Favorites", 3), row("apps", "Apps", 40)]);
        act(&app, Action::Home);
        for _ in 0..4 {
            act(&app, Action::Down);
        }
        shot("many");
        set_rows(&app, build_rows(&[], &[], Path::new(".")));
        act(&app, Action::Home);
        shot("no-apps");
        set_rows(&app, real.clone());
        for scale in [1.5, 2.0] {
            common::show(&app, shell, "", common::display(false, scale));
            act(&app, Action::Home);
            act(&app, Action::Right);
            shot(&format!("{scale}x"));
            common::show(&app, shell, "now-playing-long", common::display(false, scale));
            shot(&format!("{scale}x-player"));
        }
        common::show(&app, shell, "", common::display(false, 1.0));
        act(&app, Action::Home);
        gray_picture(&app, 235);
        shot("bright-picture");
        let meadow = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../themes/default/wallpapers/meadow.jpg");
        let ui = app.borrow().ui().clone_strong();
        tenfoot_ui::skin::set_wallpaper(&ui, Image::load_from_path(&meadow).ok());
        shot("meadow");
    }
}
