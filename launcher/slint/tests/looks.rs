//! Settings and the other system screens in each home screen's own look
//! (src/look.rs, ui/core/look). The glass look of the Kodi home screens
//! (Blue Bar and Estuary) is tests/glass.rs.
//!
//!   cargo test -p tenfoot-ui --test looks
//!
//! `looks_pictures` (ignored) draws them with DEMO data, to shots/slint/looks/
//! or `TENFOOT_SHOTS_DIR`; `ONLY` picks the pictures whose name contains it.
//!
//!   cargo test -p tenfoot-ui --test looks -- --ignored

mod common;
mod random;

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use launcher_core::protocol::{Action, DaemonMessage};
use slint::ComponentHandle;
use tenfoot_ui::app::{AppRc, Options};
use tenfoot_ui::{HomeData, Tokens};

const ROWS: &[(&str, &[&str])] =
    &[("Movies", &["YouTube", "Jellyfin", "Netflix"]), ("Music", &["Spotify"]), ("Games", &["Steam", "Moonlight"])];

/// Every home screen with this kind of look (Blue Bar and Estuary have the
/// glass look: tests/glass.rs).
fn homes() -> Vec<&'static str> {
    tenfoot_ui::screens::REGISTRY
        .iter()
        .filter(|d| d.home && !matches!(d.id, "blue-bar" | "estuary" | "pack"))
        .map(|d| d.id)
        .collect()
}

fn save(app: &AppRc, out: &Path, name: &str) {
    {
        let a = app.borrow();
        let home = a.ui().global::<HomeData>();
        home.set_time("10:09".into());
        home.set_period("PM".into());
    }
    common::settle();
    let buf = app.borrow().ui().window().take_snapshot().expect("a snapshot");
    let file = std::fs::File::create(out.join(format!("{name}.png"))).expect("the picture file");
    let mut enc = png::Encoder::new(std::io::BufWriter::new(file), buf.width(), buf.height());
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header().and_then(|mut w| w.write_image_data(buf.as_bytes())).expect("the picture is saved");
}

/// (picture, screen, view, the item to focus or "", text size)
const PICTURES: &[(&str, &str, &str, &str, f64)] = &[
    ("settings", "settings", "list", "", 1.0),
    ("general", "settings", "general", "general-lite", 1.0),
    ("general-top", "settings", "general", "", 1.0),
    ("general-2x", "settings", "general", "general-lite", 2.0),
    ("code", "settings", "code", "", 1.0),
    ("network", "network", "", "", 1.0),
    ("buttons", "buttons", "", "", 1.0),
    ("tiles", "icons", "", "", 1.0),
    ("themes", "themes", "", "", 1.0),
    ("music", "music", "", "", 1.0),
    ("games", "games", "", "games-card-1", 1.0),
    ("add-app", "add-app", "", "", 1.0),
    ("updates", "settings", "updates", "", 1.0),
    ("widgets", "settings", "widgets", "", 1.0),
    ("voice", "settings", "voice", "", 1.0),
    ("setup", "setup", "welcome", "", 1.0),
];

#[test]
#[ignore = "writes pictures; run with --ignored"]
fn looks_pictures() {
    common::init();
    let out = std::env::var_os("TENFOOT_SHOTS_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../../shots/slint/looks"));
    std::fs::create_dir_all(&out).expect("the folder");
    let only = std::env::var("ONLY").unwrap_or_default();
    let rig = random::Rig::named(ROWS, Options::default());
    let app = &rig.app;
    for home in homes() {
        common::set_under(home);
        if format!("{home}-home").contains(&only) {
            common::show(app, home, "", common::display(false, 1.0));
            save(app, &out, &format!("{home}-home"));
        }
        for (name, screen, view, id, text) in PICTURES {
            let name = format!("{home}-{name}");
            if !name.contains(&only) {
                continue;
            }
            common::show(app, screen, view, common::display(false, *text));
            if !id.is_empty() {
                assert!(common::focus(app, id), "{name}: {id} is there");
            }
            save(app, &out, &name);
        }
    }
}

/// The system screens, and the pages of Settings.
fn pages() -> Vec<(&'static str, &'static str)> {
    let home = |s: &str| tenfoot_ui::screens::find(s).is_some_and(|d| d.home);
    common::views().into_iter().filter(|(s, _)| !home(s) && *s != "visualiser").collect()
}

/// The home screen in a ready-made colour set (None: its own), as the daemon says it.
fn in_colours(app: &AppRc, home: &str, set: Option<&str>) {
    let skin = set.map(|id| Box::new(launcher_core::theme::presets::preset_skin(home, id).expect("the set")));
    app.borrow_mut().receive(DaemonMessage::Skin { shell: home.into(), skin, safe: false });
    common::settle();
}

/// A home screen's own colours, then its ready-made sets.
fn sets(home: &str) -> Vec<Option<&'static str>> {
    std::iter::once(None).chain(launcher_core::theme::presets::presets(home).into_iter().map(|p| Some(p.id))).collect()
}

/// The focus is seen on every kind of item in every look: in its own colours
/// and one set's, in the default style and the strong outline.
#[test]
fn the_focus_is_plain_to_see() {
    common::init();
    let app = &common::app();
    let mut failures = Vec::new();
    for home in homes() {
        common::set_under(home);
        for set in sets(home).into_iter().take(2) {
            for (screen, view, items) in [
                ("settings", "list", &["settings-general", "settings-keyboard-off"][..]),
                ("settings", "general", &["settings-back", "general-lite"][..]),
                ("settings", "code", &["code-5"][..]),
                ("themes", "", &["themes-back"][..]),
            ] {
                common::show(app, screen, view, common::display(false, 1.0));
                in_colours(app, home, set);
                for (name, style) in common::FOCUS_STYLES.into_iter().filter(|(n, _)| matches!(*n, "bold" | "c-accent"))
                {
                    common::set_focus_style(app, style);
                    for id in items {
                        if !common::focus(app, id) {
                            failures.push(format!("{home} {screen} {view}: no {id}"));
                            continue;
                        }
                        let seen = common::appearance::measure(app, id);
                        if !seen.as_ref().is_some_and(common::appearance::Appearance::passes) {
                            failures.push(format!("{home} {set:?} {name}: {id} ({:?})", seen.map(|s| s.ratio())));
                        }
                    }
                }
                common::set_focus_style(app, tenfoot_ui::FocusStyle::Lift);
            }
            in_colours(app, home, None);
        }
    }
    assert!(failures.is_empty(), "{} failures:\n  {}", failures.len(), failures.join("\n  "));
}

/// The words on a focused row keep 7:1 on its fill as it is drawn, in the
/// default focus style (lift). Its soft gray once lay over Nebula's teal fill
/// too and took the row's title down to 5.2:1.
#[test]
fn words_on_the_focused_row_keep_their_contrast() {
    common::init();
    let app = &common::app();
    let mut failures = Vec::new();
    for home in homes() {
        common::set_under(home);
        for set in sets(home).into_iter().take(2) {
            common::show(app, "settings", "list", common::display(false, 1.0));
            in_colours(app, home, set);
            if !app.borrow().ui().global::<Tokens>().get_own_look() {
                continue;
            }
            assert!(common::focus(app, "settings-general"), "{home}");
            common::settle();
            let a = app.borrow();
            let rect = tenfoot_ui::core::walk::focusable_items(a.ui())
                .into_iter()
                .find(|i| i.id == "settings-general")
                .map(|i| i.rect)
                .expect("the row");
            let t = a.ui().global::<Tokens>();
            let ink = t.get_color_on_lit();
            let buf = a.ui().window().take_snapshot().expect("a snapshot");
            // In the row's left padding, half way down: the fill, no words.
            let (x, y) = ((rect.x + t.get_rem() * 0.5) as usize, (rect.y + rect.height / 2.0) as usize);
            let p = buf.as_slice()[y * buf.width() as usize + x];
            let ratio = common::appearance::contrast([ink.red(), ink.green(), ink.blue()], [p.r, p.g, p.b]);
            if ratio < 7.0 {
                failures.push(format!("{home} {set:?}: {ratio:.2} on ({}, {}, {})", p.r, p.g, p.b));
            }
        }
        in_colours(app, home, None);
    }
    assert!(failures.is_empty(), "{} failures:\n  {}", failures.len(), failures.join("\n  "));
}

/// The file picker covers the screen that asked: with that screen gone, the
/// picture is the same. (The looks' pages have no background of their own.)
#[test]
fn nothing_shows_through_the_file_picker() {
    common::init();
    let app = &common::app();
    for home in homes() {
        common::set_under(home);
        common::show(app, "settings", "general", common::display(false, 1.0));
        in_colours(app, home, None);
        assert!(common::focus(app, "general-music-folder"), "{home}");
        app.borrow_mut().action(Action::Ok);
        common::settle();
        assert!(app.borrow().picker_open(), "{home}");
        let picture = || app.borrow().ui().window().take_snapshot().expect("a snapshot");
        let with = picture();
        app.borrow().ui().global::<tenfoot_ui::Nav>().set_screen("nothing".into());
        common::settle();
        let without = picture();
        let shown = with.as_bytes().iter().zip(without.as_bytes()).filter(|(a, b)| a != b).count();
        assert_eq!(shown, 0, "{home}: the settings show through the picker");
        app.borrow().ui().global::<tenfoot_ui::Nav>().set_screen("settings".into());
        app.borrow_mut().action(Action::Back);
        common::settle();
    }
}

/// No text is cut off in any look: each font has its own widths.
#[test]
fn text_fits_in_every_look() {
    common::init();
    let mut failures = Vec::new();
    let app = &common::app();
    for home in homes().into_iter().filter(|h| *h != "one-row") {
        common::set_under(home);
        for (screen, view) in pages() {
            for scale in [1.0, 2.0] {
                let mut found = Vec::new();
                common::checks::no_clipped_text(app, screen, view, scale, &mut found);
                failures.extend(found.into_iter().map(|f| format!("{home}: {f}")));
            }
        }
    }
    // The widest face and the stickers on the smallest and the largest screens.
    for (size, scale) in [((1024, 768), 1.0), ((1024, 768), 2.0), ((3840, 2160), 2.0)] {
        let app = &tenfoot_ui::offline_app(Options::default(), size).expect("the window");
        common::settle();
        for home in ["pop-sticker", "horizon-minimal"] {
            common::set_under(home);
            for (screen, view) in [("settings", "list"), ("settings", "general"), ("settings", "code"), ("buttons", "")]
            {
                let mut found = Vec::new();
                common::checks::no_clipped_text(app, screen, view, scale, &mut found);
                failures.extend(found.into_iter().map(|f| format!("{home} at {size:?}: {f}")));
            }
        }
    }
    assert!(failures.is_empty(), "{} failures:\n  {}", failures.len(), failures.join("\n  "));
}

/// What a page's words may lie on, measured: the backdrop where no card
/// covers it and the rail between its words, in every colour set. The worst
/// pixel keeps text at 7:1 and quiet words at 4.5:1.
#[test]
fn words_keep_their_contrast_on_every_backdrop() {
    common::init();
    let app = &common::app();
    let rgb = |c: slint::Color| [c.red(), c.green(), c.blue()];
    let mut failures = Vec::new();
    for home in homes() {
        common::set_under(home);
        let mut pages = HashSet::new();
        for set in sets(home) {
            // The code screen: a card in the middle, nothing else on the page.
            common::show(app, "settings", "code", common::display(false, 1.0));
            in_colours(app, home, set);
            let page = app.borrow().ui().window().take_snapshot().expect("a snapshot");
            common::show(app, "settings", "list", common::display(false, 1.0));
            let list = app.borrow().ui().window().take_snapshot().expect("a snapshot");
            let a = app.borrow();
            let t = a.ui().global::<Tokens>();
            let (text, quiet) = (rgb(t.get_color_text()), rgb(t.get_color_text_muted()));
            let w = page.width() as usize;
            let worst = |buf: &slint::SharedPixelBuffer<slint::Rgba8Pixel>, x: std::ops::Range<usize>| {
                buf.as_slice()
                    .iter()
                    .enumerate()
                    .filter(|(i, _)| x.contains(&(i % w)))
                    .map(|(_, p)| [p.r, p.g, p.b])
                    .min_by(|a, b| {
                        common::appearance::contrast(text, *a).total_cmp(&common::appearance::contrast(text, *b))
                    })
                    .expect("pixels")
            };
            for (what, on) in [
                ("the page, left", worst(&page, 0..560)),
                ("the page, right", worst(&page, 1360..1920)),
                ("the rail", worst(&list, 2..36)),
            ] {
                for (words, ink, least) in [("text", text, 7.0), ("quiet words", quiet, 4.5)] {
                    let ratio = common::appearance::contrast(ink, on);
                    if ratio < least {
                        failures.push(format!("{home} {set:?}: {words} on {what} {ratio:.2} ({on:?})"));
                    }
                }
            }
            pages.insert(rgb(t.get_color_background()));
        }
        assert!(pages.len() > 1, "{home}: a colour set changes its settings");
        in_colours(app, home, None);
    }
    assert!(failures.is_empty(), "{} failures:\n  {}", failures.len(), failures.join("\n  "));
}

/// The shell contract over two looks far apart: the light stickers and the
/// plain words. One focus, every item reachable, Home.
#[test]
fn looks_contract() {
    common::init();
    let app = &common::app();
    let mut failures = Vec::new();
    for (home, lite, text) in [("pop-sticker", false, 1.0), ("lavender", true, 2.0)] {
        common::set_under(home);
        for (screen, view) in pages() {
            let name = format!("{home}: {} ({text}x{})", common::label(screen, view), if lite { " lite" } else { "" });
            common::show(app, screen, view, common::display(lite, text));
            common::checks::check_view(app, &name, screen, view, lite, &mut failures);
        }
    }
    assert!(failures.is_empty(), "{} failures:\n  {}", failures.len(), failures.join("\n  "));
}

/// "Add an app" waits behind Settings on the home screens that had it on
/// show all the time (owner, 16 December 2026).
#[test]
fn editing_shows_only_while_settings_is_chosen() {
    common::init();
    let rig = random::Rig::named(ROWS, Options::default());
    let app = &rig.app;
    let has = |id: &str| app.borrow().items().iter().any(|i| i.id == id);
    for home in ["lavender", "guide", "split"] {
        let (add, settings) = (format!("{home}-add-app"), format!("{home}-settings"));
        for text in [1.0, 2.0] {
            common::show(app, home, "", common::display(false, text));
            assert!(has(&settings) && !has(&add), "{home}: only the apps and Settings");
            assert!(common::focus(app, &settings));
            assert!(has(&add), "{home}: with Settings chosen");
            app.borrow_mut().action(Action::Left);
            common::settle();
            assert_eq!(app.borrow().focused().as_deref(), Some(add.as_str()), "{home}: Left from Settings");
            app.borrow_mut().refresh_focus(false);
            assert!(has(&add) && has(&settings), "{home}: it stays while it is chosen");
            app.borrow_mut().action(Action::Up);
            common::settle();
            app.borrow_mut().refresh_focus(false);
            assert!(!has(&add), "{home}: gone with the focus back on the apps");
        }
    }
}
