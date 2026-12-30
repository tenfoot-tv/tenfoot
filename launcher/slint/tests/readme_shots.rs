//! Pictures for the repository's README: every home screen with real
//! apps of this PC and the icons Tenfoot itself finds for them, Living Room
//! at 2x text and with the now-playing card, and every other screen and
//! dialog the README shows. Pictures go to shots/slint/readme/ or
//! `TENFOOT_SHOTS_DIR`; `scripts/make_readme_images.py` turns them into the
//! compressed files in docs/images/. Driven from inside the program, on the
//! software renderer: nothing is sent to the desktop. The clock is fixed at
//! 7:30 PM.
//!
//! Three steps, all ignored by default:
//!
//!   cargo test -p tenfoot-ui --test readme_shots readme_apps -- --ignored
//!   cargo test -p tenfoot-ui --test readme_shots readme_pictures -- --ignored
//!   cargo test -p tenfoot-ui --test readme_shots readme_features -- --ignored
//!
//! `readme_apps` (Windows) makes a config folder of its own,
//! shots/slint/readme-config/ (gitignored; `TENFOOT_README_CONFIG` to move
//! it), never the real one. It adds the apps as Tenfoot's app library does
//! (`launcherd::library`: the catalog's websites, and the catalog's or a
//! known program's .exe when it is on this PC; a missing one is left out)
//! and finds each icon with Tenfoot's own icon order
//! (`launcher_core::icons::resolve::resolve_auto`): for a website it reads the
//! site's own start page and web manifest to find the site's icon and
//! downloads only that; for a program it reads the icon inside the .exe. It
//! starts nothing, signs in nowhere and reads no browser profile.
//! `readme_pictures` then draws the rows from that folder exactly as the
//! launcher does (`data::config_rows`).

mod common;

use std::path::{Path, PathBuf};

use launcher_core::config::ConfigPaths;
use launcher_core::protocol::{Action, AutolaunchMethod, AutolaunchStatus, DaemonMessage};
use slint::ComponentHandle;
use tenfoot_ui::HomeData;
use tenfoot_ui::app::AppRc;
use tenfoot_ui::core::keyboard::{TextMode, TextRequest};
use tenfoot_ui::data::{config_rows, sample_rows};
use tenfoot_ui::link::offline::Replies;

const SHELLS: [&str; 15] = [
    "living-room",
    "dock",
    "one-row",
    "lavender",
    "guide",
    "split",
    "pop-sticker",
    "rainy-window",
    "split-horizon",
    "horizon-minimal",
    "discover-rail",
    "crossbar",
    "nebula",
    "blue-bar",
    "estuary",
];

/// (screen, view, picture name) over the default home with the README's rows.
const SYSTEM: [(&str, &str, &str); 5] = [
    ("settings", "list", "settings"),
    ("icons", "", "icons"),
    ("icons", "bundled", "icons-bundled"),
    ("add-app", "", "add-app"),
    ("setup", "look", "setup-look"),
];

/// The rows: (row id, title, catalog entries). Websites and the catalog's
/// Windows apps, added as the app library adds them.
#[cfg(windows)]
const ROWS: [(&str, &str, &[&str]); 3] = [
    ("watch", "Watch", &["youtube", "netflix", "stremio", "twitch", "plex-web"]),
    ("listen", "Listen", &["spotify", "youtube-music", "tunein", "radio-garden"]),
    ("play", "Play", &["steam-big-picture"]),
];

/// Programs that are not in the catalog, added as "Add a program" adds them
/// (`catalog::program_app`) to the Play row when one of their usual places
/// is on this PC: (id, name, places with `%VARIABLES%`).
#[cfg(windows)]
const PROGRAMS: [(&str, &str, &[&str]); 3] = [
    ("battle-net", "Battle.net", &[r"%ProgramFiles(x86)%\Battle.net\Battle.net Launcher.exe"]),
    (
        "epic-games",
        "Epic Games",
        &[r"%ProgramFiles(x86)%\Epic Games\Launcher\Portal\Binaries\Win64\EpicGamesLauncher.exe"],
    ),
    ("gog-galaxy", "GOG Galaxy", &[r"%ProgramFiles(x86)%\GOG Galaxy\GalaxyClient.exe"]),
];

/// The clock in every picture.
const TIME: (&str, &str, &str, &str) = ("7:30", "PM", "Wednesday, December 9", "Wed, Dec 9");

fn config_dir() -> PathBuf {
    std::env::var_os("TENFOOT_README_CONFIG")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../shots/slint/readme-config"))
}

fn out_dir() -> PathBuf {
    let dir = std::env::var_os("TENFOOT_SHOTS_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../shots/slint/readme"));
    std::fs::create_dir_all(&dir).expect("the pictures folder");
    dir
}

/// Step 1: the apps and their icons, in a config folder of its own.
#[cfg(windows)]
#[test]
#[ignore = "reads site icons from the internet and program icons from this PC; run with --ignored"]
fn readme_apps() {
    use launcher_core::apps::{Row, RowsFile};
    use launcher_core::catalog::{self, Catalog};
    use launcher_core::icons::resolve::{IconSources, resolve_auto, source_name};
    use launcher_core::icons::{BundledSet, HttpFetcher, IconStore, platform_exe_icons};
    use launcherd::platform::AppScan;
    use launcherd::platform::windows::apps::WinAppScan;

    let dir = config_dir();
    let _ = std::fs::remove_dir_all(&dir);
    let paths = ConfigPaths::new(&dir);
    let catalog = Catalog::builtin();
    let scan = WinAppScan::default();
    let mut rows: Vec<Row> = Vec::new();
    let mut apps = Vec::new();
    for (id, title, entries) in ROWS {
        let mut row = Row { id: id.into(), title: title.into(), apps: Vec::new(), order: Default::default() };
        for entry_id in entries {
            let entry = catalog.find(entry_id).expect("a catalog entry");
            match launcherd::library::find(entry, &scan).and_then(|found| catalog::entry_app(entry, &found)) {
                Some(mut app) => {
                    // Renamed as a person would: "YouTube", not "YouTube in the browser".
                    if let Some(short) = app.name.strip_suffix(" in the browser") {
                        app.name = short.to_string();
                    }
                    row.apps.push(app.id.clone());
                    apps.push(app);
                }
                None => println!("{entry_id}: not on this PC, left out"),
            }
        }
        rows.push(row);
    }
    for (id, name, places) in PROGRAMS {
        let places: Vec<String> = places.iter().map(|p| p.to_string()).collect();
        let Some(path) = scan.find_program(&places) else {
            println!("{id}: not on this PC, left out");
            continue;
        };
        let mut app = catalog::program_app(name, &path, Vec::new());
        app.id = id.into();
        rows.last_mut().expect("the Play row").apps.push(app.id.clone());
        apps.push(app);
    }

    let fetcher = HttpFetcher::new().expect("an HTTP client");
    let bundled = BundledSet::locate();
    let sources =
        IconSources { fetcher: &fetcher, exe: platform_exe_icons(), bundled: bundled.as_ref(), pack_dir: None };
    let store = IconStore::new(&paths);
    for mut app in apps {
        let found = resolve_auto(&app, &sources, &store);
        // The app and where its icon came from; never a path.
        println!("{}: {}", app.name, source_name(found.icon.source));
        app.icon.resolved = Some(found.icon);
        paths.save_app(&app).expect("the app file");
    }
    launcherd::supervisor::save_rows(
        &paths,
        &RowsFile { schema: launcher_core::apps::APP_SCHEMA_VERSION, rows, recently_used: false },
    )
    .expect("rows.json");
}

fn save(app: &AppRc, out: &Path, name: &str) {
    {
        let a = app.borrow();
        let home = a.ui().global::<HomeData>();
        home.set_time(TIME.0.into());
        home.set_period(TIME.1.into());
        home.set_date(TIME.2.into());
        home.set_date_short(TIME.3.into());
    }
    common::settle();
    let buf = app.borrow().ui().window().take_snapshot().expect("a snapshot");
    let file = std::fs::File::create(out.join(format!("{name}.png"))).expect("the picture file");
    let mut enc = png::Encoder::new(std::io::BufWriter::new(file), buf.width(), buf.height());
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header().and_then(|mut w| w.write_image_data(buf.as_bytes())).expect("the picture is written");
}

fn home(app: &AppRc, shell: &str, view: &str, text: f64) {
    common::show(app, shell, view, common::display(false, text));
    if view.is_empty() {
        app.borrow_mut().action(Action::Home);
        common::settle();
    }
    app.borrow_mut().refresh_focus(false);
}

/// Step 2: the pictures, with the rows of step 1.
#[test]
#[ignore = "writes pictures; run with --ignored after readme_apps"]
fn readme_pictures() {
    common::init();
    let paths = ConfigPaths::new(config_dir());
    assert!(
        paths.rows_file().is_file(),
        "MISSING: the README's apps  How to fix: cargo test -p tenfoot-ui --test readme_shots readme_apps -- --ignored"
    );
    let loaded = config_rows(&paths).expect("the README's apps");
    assert!(loaded.broken.is_empty(), "{:?}", loaded.broken);
    let mut rows = loaded.rows;
    rows.extend(sample_rows().into_iter().filter(|r| r.id == "make-it-yours"));
    let out = out_dir();
    let app = common::app();
    app.borrow_mut().set_rows_for_test(rows);

    for shell in SHELLS {
        home(&app, shell, "", 1.0);
        save(&app, &out, shell);
    }
    home(&app, "living-room", "", 2.0);
    save(&app, &out, "living-room-2x");
    // The now-playing card with the demo track (no album art: the note shows).
    home(&app, "living-room", tenfoot_ui::screens::now_playing::VIEWS[0], 1.0);
    save(&app, &out, "now-playing");
    // Lavender's banner with the same track: the note in place of the art.
    home(&app, "lavender", tenfoot_ui::screens::now_playing::VIEWS[0], 1.0);
    save(&app, &out, "lavender-now-playing");

    for (screen, view, name) in SYSTEM {
        common::show(&app, screen, view, common::display(false, 1.0));
        save(&app, &out, name);
    }
}

/// The other screens in the README, under the same names as their pictures.
const MORE: [(&str, &str, &str); 22] = [
    ("music", "radio", "radio"),
    ("visualiser", "canyon", "visualizer-canyon"),
    ("visualiser", "dream", "visualizer-dream"),
    ("visualiser", "", "visualizer-lights"),
    ("visualiser", "bars", "visualizer-bars"),
    ("visualiser", "rings", "visualizer-rings"),
    ("files", "folder", "files"),
    ("icons", "menu", "tile-menu"),
    ("icons", "logos", "app-logos"),
    ("icons", "row", "row-menu"),
    ("add-app", "installed", "add-installed"),
    ("add-app", "website", "add-website"),
    ("add-app", "store", "add-store"),
    ("settings", "widgets", "widgets"),
    ("settings", "code", "code"),
    ("settings", "code-asks", "code-asks"),
    ("settings", "computer", "computer"),
    ("settings", "exit", "power"),
    ("network", "", "network"),
    ("buttons", "", "buttons"),
    ("setup", "input", "setup-input"),
    ("setup", "weather", "setup-weather"),
];

fn set_option(app: &AppRc, home: &str, option: &str, value: &str) {
    use std::collections::BTreeMap;
    let list = BTreeMap::from([(option.to_string(), value.to_string())]);
    let options = BTreeMap::from([(home.to_string(), list)]);
    app.borrow_mut().receive(DaemonMessage::ShellSettings { options, skins: BTreeMap::new() });
    common::settle();
}

/// Step 3: every other screen and dialog the README shows, with the rows of
/// step 1 and the sample's made-up songs, folders, stations and networks.
#[test]
#[ignore = "writes pictures; run with --ignored after readme_apps"]
fn readme_features() {
    use common::seven::choose;
    common::init();
    let loaded = config_rows(&ConfigPaths::new(config_dir())).expect("the README's apps");
    let mut rows = loaded.rows;
    rows.extend(sample_rows().into_iter().filter(|r| r.id == "make-it-yours"));
    let out = out_dir();
    let replies = Replies::default();
    let app = tenfoot_ui::offline_app_with(Default::default(), common::SIZE, replies.clone()).expect("the window");
    common::settle();
    app.borrow_mut().set_rows_for_test(rows);
    let normal = || common::display(false, 1.0);

    for (screen, view, name) in MORE {
        common::show(&app, screen, view, normal());
        save(&app, &out, name);
    }
    // This version and the one before it, as an updated PC shows them.
    common::show(&app, "settings", "updates", normal());
    let mut status = tenfoot_ui::link::offline::sample_update();
    status.current = env!("CARGO_PKG_VERSION").into();
    status.previous = Some("0.1.3".into());
    app.borrow_mut().receive(DaemonMessage::UpdateStatus { status });
    common::settle();
    save(&app, &out, "updates");

    common::show(&app, "settings", "general", normal());
    let status = AutolaunchStatus { enabled: true, method: AutolaunchMethod::ScheduledTask, auto_sign_in: Some(true) };
    app.borrow_mut().receive(DaemonMessage::Autolaunch { status });
    common::settle();
    save(&app, &out, "general");
    for (item, name) in [
        ("general-screen-tvBox", "tv-box"),
        ("general-lite", "lite-mode"),
        ("general-sounds", "sounds"),
        ("general-weather-find", "weather"),
    ] {
        assert!(common::focus(&app, item), "{item}");
        save(&app, &out, name);
    }

    common::show(&app, "themes", "", normal());
    save(&app, &out, "themes");
    common::show(&app, "themes", "colours", normal());
    choose(&app, "themes-role-accent");
    save(&app, &out, "themes-colours");
    common::show(&app, "themes", "share", normal());
    choose(&app, "themes-export");
    save(&app, &out, "themes-share");

    common::show(&app, "settings", "exit", normal());
    choose(&app, "general-timer");
    save(&app, &out, "sleep-timer");

    common::show(&app, "settings", "general", normal());
    choose(&app, "general-phone");
    choose(&app, "phone-switch");
    app.borrow_mut()
        .receive(DaemonMessage::PhoneRemote { url: "http://192.168.1.20:49155/0341".into(), code: "0341".into() });
    common::settle();
    save(&app, &out, "phone-code");
    app.borrow_mut().receive(DaemonMessage::PhoneRemote { url: String::new(), code: String::new() });

    common::show(&app, "settings", "general", normal());
    choose(&app, "general-backup");
    choose(&app, "pick-entry-6");
    choose(&app, "pick-ok");
    app.borrow_mut().action(Action::Up);
    common::settle();
    save(&app, &out, "backup");

    common::show(&app, "files", "folder", normal());
    let path = r"E:\Holiday\Road trip.mkv".to_string();
    replies.push("filmPosition", vec![DaemonMessage::FilmPosition { path, seconds: 2530 }]);
    choose(&app, "files-entry-8");
    save(&app, &out, "resume-film");

    common::show(&app, "themes", "", normal());
    choose(&app, "themes-fit");
    for _ in 0..10 {
        app.borrow_mut().action(Action::Right);
    }
    save(&app, &out, "fit-tv");
    app.borrow_mut().action(Action::Back);
    common::settle();

    common::show(&app, "add-app", "", normal());
    app.borrow_mut().request_text_for_test(TextRequest {
        key: "search".into(),
        mode: TextMode::Text,
        title: "Search Tenfoot’s app list".into(),
        initial: "music".into(),
        max_len: None,
    });
    save(&app, &out, "keyboard");

    for (shell, option, value, name) in [
        ("crossbar", "background", "cat", "background-cat"),
        ("living-room", "background", "dream", "background-dream"),
        ("rainy-window", "rain", "on", "rainy-window-rain"),
        ("living-room", "themed-icons", "on", "themed-icons"),
    ] {
        home(&app, shell, "", 1.0);
        set_option(&app, shell, option, value);
        for _ in 0..6 {
            common::settle();
        }
        save(&app, &out, name);
        set_option(&app, shell, option, "");
    }

    home(&app, "living-room", "", 1.0);
    set_option(&app, "living-room", "screensaver", "logo-2");
    for _ in 0..6 {
        i_slint_backend_testing::mock_elapsed_time(std::time::Duration::from_secs(30));
        slint::platform::update_timers_and_animations();
    }
    for _ in 0..8 {
        common::settle();
    }
    save(&app, &out, "screensaver");
}
