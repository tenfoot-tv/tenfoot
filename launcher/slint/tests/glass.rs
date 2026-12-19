//! Settings and the other system screens in the glass look, which Blue Bar
//! chooses (skin.rs `system_look`).
//!
//!   cargo test -p tenfoot-ui --test glass
//!
//! `glass_pictures` (ignored) draws them with DEMO data for comparing with the
//! approved pictures; they go to shots/slint/glass/ or `TENFOOT_SHOTS_DIR`.
//!
//!   cargo test -p tenfoot-ui --test glass -- --ignored

mod common;
mod random;

use std::collections::{BTreeSet, HashSet, VecDeque};
use std::path::{Path, PathBuf};

use launcher_core::protocol::{self, Action, DaemonMessage};
use slint::ComponentHandle;
use tenfoot_ui::app::{AppRc, Options};
use tenfoot_ui::{GlassNav, HomeData, SystemLook, Tokens};

const SHELL: &str = "blue-bar";

const ROWS: &[(&str, &[&str])] =
    &[("Movies", &["YouTube", "Jellyfin", "Netflix"]), ("Music", &["Spotify"]), ("Games", &["Steam", "Moonlight"])];

fn act(app: &AppRc, action: Action) {
    app.borrow_mut().action(action);
    common::settle();
    app.borrow_mut().refresh_focus(false);
}

fn focused(app: &AppRc) -> String {
    app.borrow().focused().unwrap_or_default()
}

fn show(app: &AppRc, screen: &str, view: &str, text: f64) {
    common::show(app, screen, view, common::display(false, text));
}

/// The home screen in a ready-made colour set (None: its own), as the daemon says it.
fn in_colours(app: &AppRc, set: Option<&str>) {
    in_colours_of(app, SHELL, set);
}

/// A glass home screen in a ready-made colour set (None: its own).
fn in_colours_of(app: &AppRc, home: &str, set: Option<&str>) {
    let skin = set.map(|id| Box::new(launcher_core::theme::presets::preset_skin(home, id).expect("the set")));
    app.borrow_mut().receive(DaemonMessage::Skin { shell: home.into(), skin, safe: false });
    common::settle();
}

/// Blue Bar's own colours and its five colour sets, each with its own light.
const BAR_SETS: [Option<&str>; 6] =
    [None, Some("silver-bar"), Some("emerald-bar"), Some("ruby-bar"), Some("violet-bar"), Some("amber-bar")];

/// Each home screen with the glass look and the colours it is checked in:
/// Blue Bar's sets above, Estuary's own colours and every ready-made set.
fn glass_homes() -> Vec<(&'static str, Option<&'static str>)> {
    let estuary = std::iter::once(None)
        .chain(launcher_core::theme::presets::presets("estuary").into_iter().map(|p| Some(p.id)))
        .map(|set| ("estuary", set));
    BAR_SETS.into_iter().map(|set| (SHELL, set)).chain(estuary).collect()
}

fn out_dir() -> PathBuf {
    let dir = std::env::var_os("TENFOOT_SHOTS_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../../shots/slint/glass"));
    std::fs::create_dir_all(&dir).expect("the folder");
    dir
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

/// The screens that draw with the shared frames and rows (the setup wizard
/// has its own look on every home screen), and the pages of Settings.
fn pages() -> Vec<(&'static str, &'static str)> {
    let home = |s: &str| tenfoot_ui::screens::find(s).is_some_and(|d| d.home);
    common::views().into_iter().filter(|(s, _)| !home(s) && *s != "setup").collect()
}

fn group(app: &AppRc) -> String {
    app.borrow().ui().global::<GlassNav>().get_group().into()
}

fn hint(app: &AppRc) -> String {
    app.borrow().ui().global::<GlassNav>().get_hint().into()
}

fn ids(app: &AppRc) -> BTreeSet<String> {
    app.borrow().items().into_iter().map(|i| i.id).collect()
}

/// Everything the remote finds on a page, opening every row with options.
fn all_by_remote(app: &AppRc, screen: &str, view: &str) -> HashSet<String> {
    show(app, screen, view, 1.0);
    // Each group on its own: a row may stand in several.
    let start = (group(app), focused(app));
    let mut seen = HashSet::from([start.clone()]);
    let mut queue = VecDeque::from([start]);
    while let Some((of, from)) = queue.pop_front() {
        let mut keys = common::checks::ARROWS.to_vec();
        if from.starts_with("choice-") {
            keys.push(Action::Ok);
        }
        for key in keys {
            assert!(of.is_empty() || common::focus_group(app, &of), "{screen} {view}: {of} can have the focus");
            assert!(common::focus(app, &from), "{screen} {view}: {from} can have the focus");
            if key == Action::Ok {
                // Closed by Back if it was left open.
                let open = app.borrow().ui().global::<GlassNav>().get_open();
                if format!("choice-{open}") == from {
                    act(app, Action::Back);
                    assert_eq!(focused(app), from);
                }
            }
            act(app, key);
            let to = focused(app);
            assert!(ids(app).contains(&to), "{screen} {view}: {key:?} from {from} loses the focus");
            assert_eq!(app.borrow().current_screen(), screen, "{view}: {key:?} from {from} leaves");
            let to = (group(app), to);
            if seen.insert(to.clone()) {
                queue.push_back(to);
            }
        }
    }
    seen.into_iter().map(|(_, id)| id).collect()
}

#[test]
fn every_setting_of_the_plain_look_is_there_with_the_remote() {
    common::init();
    let app = common::app();
    for (screen, view) in pages() {
        // What Themes offers depends on the home screen in use.
        if screen == "themes" {
            continue;
        }
        common::set_under(tenfoot_ui::screens::DEFAULT_HOME);
        show(&app, screen, view, 1.0);
        let plain = ids(&app);
        common::set_under(SHELL);
        let reached: BTreeSet<String> = all_by_remote(&app, screen, view).into_iter().collect();
        let mut missing: Vec<String> = plain.difference(&reached).cloned().collect();
        // Music's sections are the groups at the left here.
        missing
            .retain(|id| !id.strip_prefix("music-section-").is_some_and(|s| reached.contains(&format!("group-{s}"))));
        // The remote's own Back leaves a page with groups, and Settings' list
        // keeps the keyboard choice in General.
        missing.retain(|id| !(id.ends_with("-back") && !group(&app).is_empty()));
        // Each home screen has its own places for widgets.
        missing.retain(|id| !id.starts_with("widgets-place-"));
        if screen == "settings" && matches!(view, "" | "list") {
            let general = all_by_remote(&app, "settings", "general");
            missing.retain(|id| !general.contains(id));
        }
        assert!(missing.is_empty(), "{screen} {view}: the arrows and OK never reach {missing:?}");
    }
}

#[test]
fn groups_show_their_settings() {
    common::init();
    common::set_under(SHELL);
    let app = &common::app();
    show(app, "settings", "general", 1.0);
    assert_eq!(focused(app), "group-general-starting", "General opens on its first group");
    assert!(ids(app).contains("general-autolaunch"));
    act(app, Action::Down);
    assert_eq!((focused(app).as_str(), group(app).as_str()), ("group-general-screen", "group-general-screen"));
    assert!(ids(app).contains("general-lite"), "moving onto a group shows its settings");
    assert!(!ids(app).contains("general-autolaunch"), "and only its");
    // Right and OK go in; Left comes back to the same group.
    for key in [Action::Right, Action::Ok] {
        act(app, key);
        assert_eq!(focused(app), "choice-general-text-smaller", "{key:?} goes into the settings");
        act(app, Action::Down);
        assert_eq!(focused(app), "general-lite");
        assert!(hint(app).starts_with("Simpler pictures"), "the focused row is explained: {:?}", hint(app));
        act(app, Action::Left);
        assert_eq!((focused(app).as_str(), group(app).as_str()), ("group-general-screen", "group-general-screen"));
    }
    // A choice opens under its row, at the chosen option; Back closes it first.
    assert!(common::focus(app, "choice-settings-keyboard"));
    act(app, Action::Ok);
    assert!(focused(app).starts_with("settings-keyboard-"), "{}", focused(app));
    act(app, Action::Back);
    assert_eq!(focused(app), "choice-settings-keyboard");
    assert!(!ids(app).contains("settings-keyboard-off"));
    // Choosing closes it too, and tells the daemon.
    assert!(common::focus(app, "settings-keyboard-off"), "a screen can ask for a closed option");
    act(app, Action::Ok);
    assert_eq!(focused(app), "choice-settings-keyboard");
    let said = app.borrow().sent().iter().any(|m| format!("{m:?}").contains("on_screen_keyboard: Some(Off)"));
    assert!(said, "{:?}", app.borrow().sent().last());
    // A step keeps its row open, for the next press.
    assert!(common::focus(app, "general-text-bigger"));
    act(app, Action::Ok);
    assert_eq!(focused(app), "general-text-bigger");
    act(app, Action::Back);
    // Back leaves the page, to its section.
    act(app, Action::Back);
    assert_eq!(focused(app), "settings-general");
    // Another page starts on its own first group.
    show(app, "settings", "code-asks", 1.0);
    assert_eq!(group(app), "group-code-asks");
    show(app, "network", "", 1.0);
    assert_eq!(group(app), "", "no groups here");
}

#[test]
fn the_list_explains_the_section_and_keeps_the_rest() {
    common::init();
    common::set_under(SHELL);
    let app = &common::app();
    show(app, "settings", "list", 1.0);
    assert_eq!(focused(app), "settings-general");
    assert!(hint(app).ends_with("Now: Text size Normal"), "{:?}", hint(app));
    let mut seen = vec![focused(app)];
    loop {
        act(app, Action::Down);
        if seen.last() == Some(&focused(app)) {
            break;
        }
        assert!(!hint(app).is_empty(), "{} is explained", focused(app));
        seen.push(focused(app));
    }
    assert_eq!(
        seen[12..],
        ["settings-computer", "settings-setup", "settings-about", "settings-close"],
        "after the twelve sections: what else the list offers"
    );
    act(app, Action::Up);
    let about = |app: &AppRc| app.borrow().ui().global::<tenfoot_ui::SettingsState>().get_about();
    assert!(about(app), "the licence and the support code show");
    act(app, Action::Up);
    assert!(!about(app));
    assert!(common::focus(app, "settings-close"));
    act(app, Action::Ok);
    assert_eq!(app.borrow().current_screen(), SHELL);
}

#[test]
fn only_the_kodi_home_screens_change_the_look() {
    common::init();
    let app = &common::app();
    let look = |app: &AppRc| app.borrow().ui().global::<Tokens>().get_system_look();
    for home in tenfoot_ui::screens::REGISTRY.iter().filter(|d| d.home).map(|d| d.id) {
        common::set_under(home);
        show(app, "settings", "general", 1.0);
        let glass = home == SHELL || home == "estuary";
        assert_eq!(look(app) == SystemLook::Glass, glass, "{home}");
        assert_eq!(ids(app).contains("settings-back"), !glass, "{home}");
        assert!(app.borrow().items().iter().all(|i| i.place.is_some() == glass), "{home}");
    }
}

/// The shell contract over this look: one focus, every item reachable, Home.
#[test]
fn glass_contract() {
    common::init();
    common::set_under(SHELL);
    let app = &common::app();
    let mut failures = Vec::new();
    for (lite, text) in [(false, 1.0), (true, 2.0)] {
        for (screen, view) in pages() {
            let name = format!("{} ({text}x{})", common::label(screen, view), if lite { " lite" } else { "" });
            common::show(app, screen, view, common::display(lite, text));
            common::checks::check_view(app, &name, screen, view, lite, &mut failures);
        }
    }
    assert!(failures.is_empty(), "{} failures:\n  {}", failures.len(), failures.join("\n  "));
}

/// No text is cut off, at the sizes far from each other and in every group.
#[test]
fn glass_text_fits() {
    common::init();
    common::set_under(SHELL);
    let mut failures = Vec::new();
    for (size, scales) in [
        ((1920, 1080), &[1.0, 2.0][..]),
        ((640, 480), &[1.0][..]),
        ((1024, 768), &[1.0][..]),
        ((2560, 1080), &[1.0][..]),
        ((3840, 2160), &[2.0][..]),
    ] {
        let app = &tenfoot_ui::offline_app(Options::default(), size).expect("the window");
        common::settle();
        for (screen, view) in pages() {
            for &scale in scales {
                let mut found = Vec::new();
                common::checks::no_clipped_text(app, screen, view, scale, &mut found);
                failures.extend(found.into_iter().map(|f| format!("{f} at {size:?}")));
            }
        }
        for (view, groups) in [
            ("general", &["starting", "screen", "sound", "weather", "filling", "tv", "desktop"][..]),
            ("widgets", &["date", "weather", "network", "playing"][..]),
        ] {
            for group in groups {
                for &scale in scales {
                    failures.extend(clipped_in(app, view, &format!("group-{view}-{group}"), scale, size));
                }
            }
        }
        for &scale in scales {
            failures.extend(clipped_in(app, "list", "settings-about", scale, size));
            failures.extend(clipped_in(app, "general", "settings-keyboard-off", scale, size));
        }
    }
    failures.sort();
    failures.dedup();
    assert!(failures.is_empty(), "{} failures:\n  {}", failures.len(), failures.join("\n  "));
}

/// Text cut off in Settings with this item focused.
fn clipped_in(app: &AppRc, view: &str, id: &str, scale: f64, size: (u32, u32)) -> Vec<String> {
    use std::{cell::RefCell, rc::Rc};
    show(app, "settings", view, scale);
    assert!(common::focus(app, id), "{id}");
    let ui = app.borrow().ui().clone_strong();
    let diagnostics = ui.global::<tenfoot_ui::Diagnostics>();
    let clipped = Rc::new(RefCell::new(Vec::<String>::new()));
    let sink = clipped.clone();
    diagnostics.on_clipped(move |text| sink.borrow_mut().push(text.to_string()));
    diagnostics.set_check_text(true);
    common::settle();
    let _ = ui.window().take_snapshot();
    diagnostics.set_check_text(false);
    common::settle();
    clipped.take().into_iter().map(|t| format!("{id} ({scale}x): {t:?} at {size:?}")).collect()
}

/// The focus is seen on every kind of item, in every focus style and colour set.
#[test]
fn the_focus_is_plain_to_see() {
    common::init();
    let app = &common::app();
    let mut failures = Vec::new();
    for (home, set) in glass_homes() {
        common::set_under(home);
        for (screen, view, items) in [
            ("settings", "list", &["settings-general", "settings-close"][..]),
            ("settings", "general", &["group-general-screen", "general-lite", "settings-keyboard-off"][..]),
            ("settings", "code", &["code-5"][..]),
            ("network", "", &["network-back"][..]),
            ("add-app", "", &["add-search"][..]),
        ] {
            show(app, screen, view, 1.0);
            in_colours_of(app, home, set);
            for (name, style) in common::FOCUS_STYLES {
                common::set_focus_style(app, style);
                for id in items {
                    if !common::focus(app, id) {
                        failures.push(format!("{home} {screen} {view}: no {id}"));
                        continue;
                    }
                    let seen = common::appearance::measure(app, id);
                    if !seen.as_ref().is_some_and(common::appearance::Appearance::passes) {
                        let ratio = seen.map(|s| s.ratio());
                        failures.push(format!("{home} {set:?} {name}: {id} ({ratio:?})"));
                    }
                }
            }
            common::set_focus_style(app, tenfoot_ui::FocusStyle::Lift);
        }
        in_colours_of(app, home, None);
    }
    assert!(failures.is_empty(), "{} failures:\n  {}", failures.len(), failures.join("\n  "));
}

/// Text against the brightest the panel gets behind it: rows and menus (large
/// text) 4.5:1, paragraphs and the explanation 7:1. Colour sets change the
/// light, the dots and the bar.
#[test]
fn text_keeps_its_contrast_in_every_colour_set() {
    common::init();
    let app = &common::app();
    let mut lights = HashSet::new();
    let mut failures = Vec::new();
    for (home, set) in glass_homes() {
        common::set_under(home);
        show(app, "settings", "general", 1.0);
        in_colours_of(app, home, set);
        assert!(common::focus(app, "group-general-sound"));
        let buf = app.borrow().ui().window().take_snapshot().expect("a snapshot");
        let rgb = |c: slint::Color| [c.red(), c.green(), c.blue()];
        // The empty part of the plate under the rows, then of the column.
        let brightest = |x: std::ops::Range<u32>, y: std::ops::Range<u32>| {
            let w = buf.width();
            let at = |(x, y): (u32, u32)| {
                let p = buf.as_slice()[(y * w + x) as usize];
                [p.r, p.g, p.b]
            };
            y.flat_map(|y| x.clone().map(move |x| (x, y)))
                .map(at)
                .max_by(|a, b| common::appearance::luminance(*a).total_cmp(&common::appearance::luminance(*b)))
                .expect("pixels")
        };
        let plate = brightest(600..1690, 300..800);
        let column = brightest(160..220, 190..350);
        let a = app.borrow();
        let g = a.ui().global::<tenfoot_ui::GlassTokens>();
        for (what, ink, on, least) in [
            ("a row", g.get_grey(), plate, 4.5),
            ("a menu item", g.get_grey(), column, 4.5),
            ("a paragraph", g.get_note(), plate, 7.0),
            ("the explanation", g.get_text(), plate, 7.0),
        ] {
            let ratio = common::appearance::contrast(rgb(ink), on);
            if ratio < least {
                failures.push(format!("{home} {set:?}: {what} {ratio:.2} on {on:?}"));
            }
        }
        if home == SHELL {
            lights.insert(rgb(g.get_glow()));
        }
        drop(a);
        in_colours_of(app, home, None);
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    assert_eq!(lights.len(), 6, "every colour set has its own light");
}

/// On Wi-Fi, with two other networks around (made-up names).
fn on_wifi(app: &AppRc) {
    let network = |(ssid, signal, secure, known): (&str, u8, bool, bool)| protocol::WifiNetwork {
        ssid: ssid.into(),
        signal,
        secure,
        known,
        connected: known,
    };
    let status = protocol::NetworkStatus {
        kind: protocol::ConnectionKind::Wifi,
        internet: true,
        ssid: Some("Home-5G".into()),
        signal: Some(80),
        wifi_adapter: true,
    };
    let networks =
        [("Home-5G", 80, true, true), ("Upstairs", 62, true, false), ("Cafe-Guest", 45, false, false)].map(network);
    app.borrow_mut().receive(DaemonMessage::Network { status });
    app.borrow_mut().receive(DaemonMessage::WifiNetworks { networks: networks.to_vec() });
    common::settle();
}

/// (picture, screen, view, the item to focus or "")
const PICTURES: &[(&str, &str, &str, &str)] = &[
    ("settings-list", "settings", "list", ""),
    ("settings-list-about", "settings", "list", "settings-about"),
    ("settings-general", "settings", "general", "general-lite"),
    ("settings-general-start", "settings", "general", ""),
    ("settings-general-choice", "settings", "general", "general-text-bigger"),
    ("settings-general-weather", "settings", "general", "general-weather-name"),
    ("settings-general-tv", "settings", "general", "group-general-tv"),
    ("settings-widgets", "settings", "widgets", ""),
    ("settings-widgets-network", "settings", "widgets", "group-widgets-network"),
    ("settings-code", "settings", "code-asks", ""),
    ("settings-voice", "settings", "voice", ""),
    ("settings-updates", "settings", "updates", ""),
    ("settings-computer", "settings", "computer", ""),
    ("code-screen", "settings", "code", ""),
    ("buttons", "buttons", "", ""),
    ("tiles", "icons", "", ""),
    ("look-and-colors", "themes", "", ""),
    ("add-an-app", "add-app", "", ""),
    ("lock", "lock", "", ""),
];

#[test]
#[ignore = "writes pictures; run with --ignored"]
fn glass_pictures() {
    common::init();
    common::set_under(SHELL);
    let out = out_dir();
    let rig = random::Rig::named(ROWS, Options::default());
    let app = &rig.app;
    let only = std::env::var("ONLY").unwrap_or_default();
    for (name, screen, view, id) in PICTURES.iter().filter(|p| p.0.contains(&only)) {
        for (size, text) in [("1x", 1.0), ("2x", 2.0)] {
            show(app, screen, view, text);
            if !id.is_empty() {
                assert!(common::focus(app, id), "{name}: {id} is there");
            }
            save(app, &out, &format!("{name}-{size}"));
        }
    }
    // Made-up networks: the offline mode's answers.
    let offline = &common::app();
    for (size, text) in [("1x", 1.0), ("2x", 2.0)] {
        show(offline, "network", "", text);
        on_wifi(offline);
        save(offline, &out, &format!("network-{size}"));
        assert!(common::focus(offline, "network-row-1"));
        save(offline, &out, &format!("network-row-{size}"));
    }
    for (w, h) in [(640, 480), (1024, 768), (2560, 1080), (3840, 2160)] {
        let sized = &tenfoot_ui::offline_app(Options::default(), (w, h)).expect("the window");
        for (screen, view) in [("settings", "list"), ("settings", "general"), ("settings", "code"), ("network", "")] {
            show(sized, screen, view, 1.0);
            save(sized, &out, &format!("{w}x{h}-{}", common::label(screen, view)));
        }
    }
    show(app, SHELL, "", 1.0);
    act(app, Action::Home);
    save(app, &out, "home-row-1x");
    act(app, Action::Left);
    save(app, &out, "home-system-1x");
    act(app, Action::Down);
    save(app, &out, "home-system-button-1x");
    for set in ["emerald-bar", "ruby-bar"] {
        for (name, view, id) in [("list", "list", ""), ("general", "general", "general-lite")] {
            show(app, "settings", view, 1.0);
            in_colours(app, Some(set));
            if !id.is_empty() {
                assert!(common::focus(app, id));
            }
            save(app, &out, &format!("settings-{name}-{set}"));
        }
        in_colours(app, None);
    }
}
