//! Pictures for the repository's README: the five home shells with real
//! apps of this PC and the icons Tenfoot itself finds for them, Living Room
//! at 2x text and with the now-playing card, and the system screens shown in
//! the README's gallery. Pictures go to shots/slint/readme/ or
//! `TENFOOT_SHOTS_DIR`; `scripts/make_readme_images.py` turns them into the
//! compressed files in docs/images/. Driven from inside the program, on the
//! software renderer: nothing is sent to the desktop. The clock is fixed at
//! 7:30 PM.
//!
//! Two steps, both ignored by default:
//!
//!   cargo test -p tenfoot-ui --test readme_shots readme_apps -- --ignored
//!   cargo test -p tenfoot-ui --test readme_shots readme_pictures -- --ignored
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
use launcher_core::protocol::Action;
use slint::ComponentHandle;
use tenfoot_ui::HomeData;
use tenfoot_ui::app::AppRc;
use tenfoot_ui::data::{config_rows, sample_rows};

const SHELLS: [&str; 14] = [
    "living-room",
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
const SYSTEM: [(&str, &str, &str); 7] = [
    ("settings", "list", "settings"),
    ("icons", "", "icons"),
    ("icons", "bundled", "icons-bundled"),
    ("themes", "colours", "themes-colours"),
    ("themes", "share", "themes-share"),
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
