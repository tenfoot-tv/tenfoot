//! Tile pictures (owner, 20 December 2026, sketches 701-705): the picture
//! menu's sources, App logos (Simple Icons shipped with Tenfoot, searched as
//! the person types), Find a picture online (asked once; the offline link
//! answers like the daemon, never the real network), and themed icons on
//! every home screen with a colour of the look's or the person's own.
//!
//!   cargo test -p tenfoot-ui --test tile_pictures

mod common;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use launcher_core::icons::requests::{IconPick, IconsRequest};
use launcher_core::protocol::{Action, ConnectionKind, DaemonMessage, NetworkStatus, UiMessage};
use slint::{ComponentHandle, Model};
use tenfoot_ui::app::AppRc;
use tenfoot_ui::core::input::KeyPress;
use tenfoot_ui::core::keyboard::KeyAct;
use tenfoot_ui::data::{self, Row, Tile, TileAction, TileColors, TileIcon};
use tenfoot_ui::{IconsState, Keyboard, ThemesState, Tokens};

fn act(app: &AppRc, action: Action) {
    app.borrow_mut().action(action);
    common::settle();
}

fn press(app: &AppRc, id: &str) {
    assert!(common::focus(app, id), "{id} can take the focus");
    common::settle();
    act(app, Action::Ok);
}

fn focused(app: &AppRc) -> String {
    app.borrow().focused().unwrap_or_default()
}

fn icons<R>(app: &AppRc, f: impl FnOnce(&IconsState) -> R) -> R {
    let a = app.borrow();
    f(&a.ui().global::<IconsState>())
}

fn found(app: &AppRc) -> Vec<(String, String)> {
    icons(app, |s| s.get_found().iter().map(|p| (p.name.into(), p.label.replace('\u{200b}', ""))).collect())
}

/// Types on Tenfoot's keyboard, one letter at a time; `done` presses Done.
fn type_letters(app: &AppRc, text: &str, done: bool) {
    let clear = app.borrow().keyboard().keys().into_iter().find(|k| k.act == KeyAct::Clear).expect("Clear").id;
    app.borrow_mut().click(&clear);
    for c in text.chars() {
        app.borrow_mut().key(&KeyPress::text(&c.to_string()));
        common::settle();
    }
    if done {
        let done = app.borrow().keyboard().keys().into_iter().find(|k| k.act == KeyAct::Done).expect("Done").id;
        app.borrow_mut().click(&done);
    }
    common::settle();
}

fn network(app: &AppRc, internet: bool) {
    let status = NetworkStatus { kind: ConnectionKind::Wired, internet, ssid: None, signal: None, wifi_adapter: false };
    app.borrow_mut().receive(DaemonMessage::Network { status });
    common::settle();
}

fn sent_icons(app: &AppRc) -> Vec<IconsRequest> {
    app.borrow()
        .sent()
        .into_iter()
        .filter_map(|m| match m {
            UiMessage::Icons { request } => Some(request),
            _ => None,
        })
        .collect()
}

/// The menu: the picture choices under "Picture", the two from this PC first.
fn the_menu_offers_every_source(app: &AppRc) {
    common::show(app, "icons", "menu", common::display(false, 1.0));
    let count = icons(app, |s| s.get_logo_count().to_string());
    assert!(count.starts_with("Netflix, YouTube and 3,") && count.ends_with(" more"), "{count}");
    assert_eq!(icons(app, |s| s.get_bundled_count().to_string()), "14 pictures");
    assert_eq!(icons(app, |s| s.get_tile_colour().to_string()), "Automatic");
    assert!(icons(app, |s| s.get_online_shown()), "the sample PC is online");
    assert!(!icons(app, |s| s.get_online_ok()), "Off until it is pressed once");
    for id in ["icons-file", "icons-program", "icons-logos", "icons-bundled", "icons-colour", "icons-online"] {
        assert!(common::focus(app, id), "{id} is in the menu");
    }
    // The order down the menu: own picture, program, logos, Tenfoot's, colour, online.
    let order = ["icons-file", "icons-program", "icons-logos", "icons-bundled", "icons-colour", "icons-online"];
    assert!(common::focus(app, order[0]));
    for next in &order[1..] {
        act(app, Action::Down);
        assert_eq!(&focused(app), next);
    }
    network(app, false);
    assert!(!icons(app, |s| s.get_online_shown()), "without internet the row is not shown at all");
    assert!(!common::focus(app, "icons-online"));
    network(app, true);
}

/// App logos: the field, the count, and the logos found as the person types.
fn app_logos_search_while_typing(app: &AppRc) {
    common::show(app, "icons", "menu", common::display(false, 1.0));
    press(app, "icons-logos");
    assert_eq!(icons(app, |s| s.get_view().to_string()), "logos");
    assert_eq!(focused(app), "icons-logo-netflix", "the most used logos first, the first in focus");
    assert_eq!(found(app).len(), 18.min(found(app).len()));
    press(app, "icons-logo-search");
    assert!(app.borrow().keyboard_open());
    assert!(app.borrow().ui().global::<Keyboard>().get_docked(), "the keys sit at the bottom: the logos stay in sight");
    type_letters(app, "net", false);
    let titles: Vec<String> = found(app).into_iter().map(|(_, t)| t).collect();
    assert_eq!(titles.first().map(String::as_str), Some("Netflix"), "{titles:?}");
    assert!(titles.iter().any(|t| t == "NETGEAR"), "{titles:?}");
    let count = icons(app, |s| s.get_found_count().to_string());
    assert!(count.ends_with(" found"), "{count}");
    type_letters(app, "youtube", true);
    assert!(!app.borrow().keyboard_open());
    assert_eq!(found(app).first().map(|(n, _)| n.as_str()), Some("youtube"));
    assert_eq!(focused(app), "icons-logo-youtube", "Done goes to the first logo");
    act(app, Action::Ok);
    let set = sent_icons(app).into_iter().rev().find_map(|r| match r {
        IconsRequest::Set { pick: IconPick::Logo { name, ink, plate }, .. } => Some((name, ink, plate)),
        _ => None,
    });
    let (name, ink, plate) = set.expect("the logo is saved");
    assert_eq!(name, "youtube");
    assert_eq!(ink.as_str(), "#ffffff", "white on a dark plate");
    assert!(plate.rgb().0 < 0x40 && plate.rgb().2 < 0x50, "{plate:?}");
    assert_eq!(icons(app, |s| s.get_view().to_string()), "menu", "saved straight away");
    // Nothing found says so plainly.
    press(app, "icons-logos");
    press(app, "icons-logo-search");
    type_letters(app, "zzqqx", true);
    assert!(found(app).is_empty());
    assert_eq!(icons(app, |s| s.get_found_count().to_string()), "None found");
}

/// Find a picture online: asked once, "Not now" sends nothing, OK is
/// remembered, the word goes out on Done, a choice goes to the crop view.
fn online_asks_once_then_searches(app: &AppRc) {
    common::show(app, "icons", "menu", common::display(false, 1.0));
    let before = sent_icons(app).len();
    press(app, "icons-online");
    assert_eq!(icons(app, |s| s.get_view().to_string()), "online-ask");
    assert_eq!(focused(app), "icons-online-ok", "the person just asked for it");
    act(app, Action::Down);
    act(app, Action::Ok);
    assert_eq!(icons(app, |s| s.get_view().to_string()), "menu");
    assert_eq!(focused(app), "icons-online");
    assert!(
        !sent_icons(app)[before..].iter().any(|r| matches!(r, IconsRequest::AllowOnline | IconsRequest::Search { .. })),
        "Not now sends nothing"
    );

    press(app, "icons-online");
    press(app, "icons-online-ok");
    assert!(sent_icons(app).contains(&IconsRequest::AllowOnline));
    assert_eq!(icons(app, |s| s.get_view().to_string()), "online");
    assert_eq!(focused(app), "icons-online-search");
    press(app, "icons-online-search");
    type_letters(app, "film", false);
    assert!(
        !sent_icons(app).iter().any(|r| matches!(r, IconsRequest::Search { .. })),
        "nothing goes out letter by letter"
    );
    type_letters(app, "film", true);
    assert!(sent_icons(app).contains(&IconsRequest::Search { query: "film".into() }));
    let results = found(app);
    assert_eq!(results.first().map(|(_, l)| l.as_str()), Some("Film"));
    assert!(results.iter().any(|(_, l)| l == "Film reel"), "names made readable: {results:?}");
    assert_eq!(focused(app), "icons-found-0");
    act(app, Action::Ok);
    assert_eq!(icons(app, |s| s.get_view().to_string()), "crop", "as a photo does");
    assert!(sent_icons(app).iter().any(|r| matches!(
        r,
        IconsRequest::Preview { pick: IconPick::Online { id, .. }, .. } if id == "mdi:film"
    )));
    press(app, "icons-back");
    assert_eq!(icons(app, |s| s.get_view().to_string()), "online", "Choose a different one: the results again");

    // The next time: no question (the daemon's Describe says OK was given).
    common::show(app, "icons", "menu", common::display(false, 1.0));
    assert!(icons(app, |s| s.get_online_ok()));
    press(app, "icons-online");
    assert_eq!(icons(app, |s| s.get_view().to_string()), "online");
}

#[test]
fn tile_pictures() {
    common::init();
    let app = common::one_row_app();
    the_menu_offers_every_source(&app);
    app_logos_search_while_typing(&app);
    online_asks_once_then_searches(&app);
}

// ----- Themed icons -----

/// A 64 square PNG: a red glyph on nothing.
fn glyph(dir: &Path, name: &str) -> PathBuf {
    let mut pixels = Vec::with_capacity(64 * 64 * 4);
    for y in 0..64 {
        for x in 0..64 {
            let inside = (16..48).contains(&x) && (16..48).contains(&y);
            pixels.extend_from_slice(if inside { &[230, 30, 30, 255] } else { &[0, 0, 0, 0] });
        }
    }
    let path = dir.join(format!("{name}.png"));
    let mut encoder = png::Encoder::new(std::fs::File::create(&path).unwrap(), 64, 64);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.write_header().unwrap().write_image_data(&pixels).unwrap();
    path
}

/// A picture the person chose is never recoloured; an app's own icon is.
#[test]
fn an_own_picture_keeps_its_colours() {
    common::init();
    let dir = std::env::temp_dir().join(format!("tenfoot-tile-pictures-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let app = common::one_row_app();
    let tile = |id: &str, icon: TileIcon| Tile {
        id: id.into(),
        name: id.into(),
        icon,
        colors: TileColors::Plain,
        action: TileAction::App,
        running: false,
    };
    let row = Row {
        id: "watch".into(),
        title: "Watch".into(),
        tiles: vec![
            tile("app", TileIcon::Picture(glyph(&dir, "app"))),
            tile("own", TileIcon::OwnPicture(glyph(&dir, "own"))),
        ],
        most_used: false,
    };
    let ui = app.borrow().ui().clone_strong();
    let tones = data::tones_of(slint::Color::from_rgb_u8(0xff, 0xc2, 0x66));
    let plain = data::rows_model_in(&ui, std::slice::from_ref(&row), None);
    let themed = data::rows_model_in(&ui, std::slice::from_ref(&row), Some(tones));
    let tiles = |m: &slint::ModelRc<tenfoot_ui::RowData>| m.row_data(0).unwrap().tiles.iter().collect::<Vec<_>>();
    let (plain, themed) = (tiles(&plain), tiles(&themed));
    let [r, g, b] = tones.plate();
    assert_eq!(themed[0].fill, slint::Color::from_rgb_u8(r, g, b), "the app's icon is on the look's plate");
    assert_ne!(themed[0].icon.size(), slint::Image::default().size());
    assert_eq!(themed[1].fill, plain[1].fill, "the own picture is drawn as it is");
    assert_eq!(themed[1].bare, plain[1].bare);
    assert_eq!(themed[1].face, plain[1].face);
    let _ = std::fs::remove_dir_all(&dir);
}

fn one_row_faces(app: &AppRc) -> Vec<slint::Color> {
    let rows = app.borrow().ui().global::<tenfoot_ui::OneRowState>().get_rows();
    rows.row_data(0).unwrap().tiles.iter().map(|t| t.face).collect()
}

fn options(app: &AppRc, list: &[(&str, &str)]) {
    let set: BTreeMap<String, String> = list.iter().map(|(k, v)| ((*k).into(), (*v).into())).collect();
    let all = [("one-row".to_string(), set)].into();
    app.borrow_mut().receive(DaemonMessage::ShellSettings { options: all, skins: Default::default() });
    common::settle();
}

/// Themed icons on One row: off by default; on, every icon in the
/// look's colour; a colour picked wins; off again, their own colours.
#[test]
fn themed_icons_follow_the_look_or_a_picked_colour() {
    common::init();
    let app = common::one_row_app();
    app.borrow_mut().set_home("one-row");
    act(&app, Action::Home);
    let own = one_row_faces(&app);
    options(&app, &[("themed-icons", "on")]);
    let looks = one_row_faces(&app);
    assert_ne!(own, looks, "the icons take the look's colours");
    let accent = app.borrow().ui().global::<Tokens>().get_skin_color_accent();
    let [r, g, b] = data::tones_of(accent).plate();
    assert!(looks.contains(&slint::Color::from_rgb_u8(r, g, b)), "{looks:?}");
    options(&app, &[("themed-icons", "on"), ("icon-color", "#5fe0a0")]);
    let green = one_row_faces(&app);
    let [r, g, b] = data::tones_of(slint::Color::from_rgb_u8(0x5f, 0xe0, 0xa0)).plate();
    assert!(green.contains(&slint::Color::from_rgb_u8(r, g, b)), "the colour picked: {green:?}");
    options(&app, &[]);
    assert_eq!(one_row_faces(&app), own, "off: their own colours again");
}

/// The setting on One row's page: Themed icons (On, Off; off), and
/// once on, an Icon color with the colour editor's swatches.
#[test]
fn the_themed_icons_setting() {
    common::init();
    let app = common::one_row_app();
    common::show(&app, "themes", "options", common::display(false, 1.0));
    let ids = |app: &AppRc| -> Vec<(String, String, bool)> {
        let a = app.borrow();
        a.ui()
            .global::<ThemesState>()
            .get_options()
            .iter()
            .map(|o| (o.id.to_string(), o.value.to_string(), o.swatches))
            .collect()
    };
    let list = ids(&app);
    let themed = list.iter().position(|(id, _, _)| id == "themed-icons").expect("Themed icons is offered");
    assert_eq!(list[themed - 1].0, "row-names", "under Row names");
    assert_eq!(list[themed].1, "off", "off at first");
    assert!(!list.iter().any(|(id, _, _)| id == "icon-color"), "the colour only while it is on");

    assert!(common::focus(&app, "themes-opt-themed-icons-on"));
    act(&app, Action::Ok);
    let list = ids(&app);
    let colour = list.iter().find(|(id, _, _)| id == "icon-color").expect("Icon color shows");
    assert_eq!((colour.1.as_str(), colour.2), ("look", false), "the look's colour first");

    assert!(common::focus(&app, "themes-opt-icon-color-own"));
    act(&app, Action::Ok);
    let list = ids(&app);
    let colour = list.iter().find(|(id, _, _)| id == "icon-color").unwrap();
    assert_eq!((colour.1.as_str(), colour.2), ("own", true), "the swatches show");
    assert!(common::focus(&app, "themes-optswatch-icon-color-5"));
    act(&app, Action::Ok);
    let swatch = app.borrow().ui().global::<Tokens>().get_swatches().row_data(4).unwrap();
    let hex = format!("#{:02x}{:02x}{:02x}", swatch.red(), swatch.green(), swatch.blue());
    let sent = app.borrow().sent().into_iter().rev().find_map(|m| match m {
        UiMessage::ShellSettings { shell, options } => Some((shell, options)),
        _ => None,
    });
    let (shell, options) = sent.expect("saved");
    assert_eq!((shell.as_str(), options["icon-color"].as_str()), ("one-row", hex.as_str()));
    assert_eq!(options["themed-icons"], "on");
    let chosen = {
        let a = app.borrow();
        a.ui().global::<ThemesState>().get_options().iter().find(|o| o.id == "icon-color").map(|o| o.swatch_chosen)
    };
    assert_eq!(chosen, Some(4), "the swatch in use wears the check");
}
