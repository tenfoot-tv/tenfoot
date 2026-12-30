//! "Add an app" (the app library, slint-rebuild) on the offline link: the
//! built-in catalog stands in for the daemon's `catalog` answers, Steam Big
//! Picture and Kodi are "on this PC", and four made-up apps are the PC's own
//! (`link::offline::sample_installed`). Nothing is scanned, installed or
//! started; input is driven from inside the program.
//!
//!   cargo test -p tenfoot-ui --test add_app
//!   cargo test -p tenfoot-ui --test add_app -- --ignored    # pictures at 1x and 2x text

mod common;

use std::path::PathBuf;

use launcher_core::apps::{Launch, WindowMode};
use launcher_core::protocol::{Action, CatalogReply, CatalogRequest, DaemonMessage, InstallStage, UiMessage};
use slint::platform::Key;
use slint::{ComponentHandle, Model};
use tenfoot_ui::app::AppRc;
use tenfoot_ui::core::input::KeyPress;
use tenfoot_ui::core::keyboard::KeyAct;
use tenfoot_ui::{AddAppState, PickerState};

#[test]
fn add_app() {
    common::init();
    let app = common::one_row_app();
    the_home_tile_opens_the_library(&app);
    the_library_lists_searches_and_filters(&app);
    one_press_adds_a_website(&app);
    a_windows_app_must_be_on_this_pc(&app);
    the_windows_app_store_is_searched_and_installs(&app);
    an_install_says_how_far_it_got(&app);
    apps_on_this_pc_are_added_as_shortcuts_and_store_apps(&app);
    a_website_or_web_app_is_typed(&app);
    a_program_with_options_or_a_shortcut_is_typed(&app);
    a_program_is_chosen_by_browsing(&app);
    its_picture_is_chosen_after_adding(&app);
    back_and_home(&app);
}

// ----- Helpers -----

fn focus(app: &AppRc, id: &str) {
    assert!(common::focus(app, id), "{id} can take the focus");
}

fn ok(app: &AppRc) {
    app.borrow_mut().key(&KeyPress::key(Key::Return));
    common::settle();
}

fn press(app: &AppRc, id: &str) {
    focus(app, id);
    ok(app);
}

fn focused(app: &AppRc) -> String {
    app.borrow().focused().unwrap_or_default()
}

fn last_sent(app: &AppRc) -> Option<UiMessage> {
    app.borrow().sent().last().cloned()
}

fn message(app: &AppRc) -> (String, bool) {
    let a = app.borrow();
    let s = a.ui().global::<AddAppState>();
    (s.get_message().to_string(), s.get_message_warning())
}

fn entry_names(app: &AppRc) -> Vec<String> {
    let a = app.borrow();
    a.ui().global::<AddAppState>().get_entries().iter().map(|e| e.name.to_string()).collect()
}

fn entry_index(app: &AppRc, name: &str) -> usize {
    entry_names(app).iter().position(|n| n == name).unwrap_or_else(|| panic!("{name} is listed"))
}

fn open(app: &AppRc, view: &str) {
    app.borrow_mut().show_view("add-app", view);
    common::settle();
    app.borrow_mut().refresh_focus(false);
}

/// OK on a field opens Tenfoot's keyboard; Clear, then type on a real
/// keyboard, then Done.
fn type_into(app: &AppRc, field: &str, text: &str) {
    press(app, field);
    assert!(app.borrow().keyboard_open(), "OK on {field} opens Tenfoot's keyboard (the default choice)");
    let clear = app.borrow().keyboard().keys().into_iter().find(|k| k.act == KeyAct::Clear).expect("Clear").id;
    app.borrow_mut().click(&clear);
    for c in text.chars() {
        app.borrow_mut().key(&KeyPress::text(&c.to_string()));
    }
    let done = app.borrow().keyboard().keys().into_iter().find(|k| k.act == KeyAct::Done).expect("Done").id;
    app.borrow_mut().click(&done);
    common::settle();
}

fn added_app(app: &AppRc) -> launcher_core::apps::AppEntry {
    match last_sent(app) {
        Some(UiMessage::AddApp { app, .. }) => *app,
        other => panic!("addApp was sent, not {other:?}"),
    }
}

// ----- Scenarios -----

fn the_home_tile_opens_the_library(app: &AppRc) {
    app.borrow_mut().set_home("one-row");
    common::settle();
    common::press_add_an_app(app);
    // A settings code is set (offline mode has 1234): adding apps asks for it
    // first, so children can't add apps (owner, 7 December 2026).
    assert_eq!(app.borrow().current_screen(), "settings", "the tile asks for the settings code");
    for d in ["code-1", "code-2", "code-3", "code-4"] {
        press(app, d);
    }
    assert_eq!(app.borrow().current_screen(), "add-app", "the right code opens the library");
    assert_eq!(focused(app), "add-search", "the search field first");
    let sent = app.borrow().sent();
    assert!(sent.contains(&UiMessage::Catalog(CatalogRequest::Categories)));
    assert!(sent.iter().any(|m| matches!(m, UiMessage::Catalog(CatalogRequest::Search { .. }))));
}

fn the_library_lists_searches_and_filters(app: &AppRc) {
    open(app, "");
    let all = entry_names(app);
    assert!(all.len() >= 20, "the whole list: {all:?}");
    let cats = app.borrow().ui().global::<AddAppState>().get_categories().row_count();
    assert!(cats >= 5, "All and the categories");

    type_into(app, "add-search", "radio");
    let found = entry_names(app);
    assert!(found.contains(&"Radio Garden".to_string()), "{found:?}");
    assert!(found.len() < all.len());

    type_into(app, "add-search", "");
    // Games: only games, Steam among them.
    let games = (0..cats - 1)
        .find(|i| app.borrow().ui().global::<AddAppState>().get_categories().row_data(*i + 1).unwrap().label == "Games")
        .expect("a Games category");
    press(app, &format!("add-cat-{games}"));
    let names = entry_names(app);
    assert!(names.contains(&"Steam Big Picture".to_string()) && !names.contains(&"Tubi".to_string()), "{names:?}");
    press(app, "add-cat-all");
    assert_eq!(entry_names(app).len(), all.len());
}

fn one_press_adds_a_website(app: &AppRc) {
    open(app, "");
    let tubi = entry_index(app, "Tubi");
    press(app, &format!("add-entry-{tubi}"));
    assert_eq!(
        last_sent(app),
        Some(UiMessage::Catalog(CatalogRequest::Add { entry_id: "tubi".into(), row_id: "watch".into() }))
    );
    assert_eq!(message(app), ("Tubi is on the home screen now.".into(), false));
    // Another row, chosen first.
    press(app, "add-row-make-it-yours");
    let pluto = entry_index(app, "Pluto TV");
    press(app, &format!("add-entry-{pluto}"));
    assert!(
        matches!(last_sent(app), Some(UiMessage::Catalog(CatalogRequest::Add { row_id, .. })) if row_id == "make-it-yours")
    );
    // Already on the home screen (the sample rows have YouTube): nothing is sent.
    let before = app.borrow().sent().len();
    let youtube = entry_index(app, "YouTube in the browser");
    press(app, &format!("add-entry-{youtube}"));
    assert_eq!(app.borrow().sent().len(), before, "an app already there is not added twice");
    assert!(message(app).0.contains("already on the home screen"));
}

fn a_windows_app_must_be_on_this_pc(app: &AppRc) {
    open(app, "");
    let status =
        |app: &AppRc, i: usize| app.borrow().ui().global::<AddAppState>().get_entries().row_data(i).unwrap().status;
    // Not here, but Tenfoot can install it (winget): OK installs it, then adds it.
    let vlc = entry_index(app, "VLC media player");
    if cfg!(windows) {
        assert_eq!(status(app, vlc), "Install");
        press(app, &format!("add-entry-{vlc}"));
        assert!(
            matches!(last_sent(app), Some(UiMessage::Catalog(CatalogRequest::Install { entry_id, row_id: Some(_), .. })) if entry_id == "vlc"),
            "{:?}",
            last_sent(app)
        );
    } else {
        assert_eq!(status(app, vlc), "Install first", "nothing is installed from the list on other systems yet");
    }
    // Not here, and Tenfoot cannot install it: nothing is sent.
    let before = app.borrow().sent().len();
    let xbox = entry_index(app, "Xbox");
    assert_eq!(status(app, xbox), "Install first");
    press(app, &format!("add-entry-{xbox}"));
    assert_eq!(app.borrow().sent().len(), before, "nothing is installed or sent");
    let (text, warning) = message(app);
    assert!(warning && text.contains("not on this PC"), "{text}");
    let steam = entry_index(app, "Steam Big Picture");
    press(app, &format!("add-entry-{steam}"));
    assert!(
        matches!(last_sent(app), Some(UiMessage::Catalog(CatalogRequest::Add { entry_id, .. })) if entry_id == "steam-big-picture")
    );
}

fn package_names(app: &AppRc) -> Vec<String> {
    let a = app.borrow();
    a.ui().global::<AddAppState>().get_packages().iter().map(|e| e.name.to_string()).collect()
}

fn store_message(app: &AppRc) -> String {
    app.borrow().ui().global::<AddAppState>().get_store_message().to_string()
}

fn packages_asked(app: &AppRc) -> Vec<String> {
    let sent = app.borrow().sent();
    sent.iter()
        .filter_map(|m| match m {
            UiMessage::Catalog(CatalogRequest::Packages { query }) => Some(query.clone()),
            _ => None,
        })
        .collect()
}

/// App search and install from the TV (owner, 12 December 2026): a finished
/// search also asks the Windows app store; its packages are a second list;
/// OK installs one through the daemon, which says how far it got.
fn the_windows_app_store_is_searched_and_installs(app: &AppRc) {
    open(app, "");
    let s = || app.borrow().ui().global::<AddAppState>().get_store_shown();
    assert!(!s(), "no store list before a search");
    let asked = packages_asked(app).len();
    // One letter: Tenfoot's list is searched, the store is not.
    type_into(app, "add-search", "v");
    assert_eq!(packages_asked(app).len(), asked, "one letter is not sent to the store");
    assert!(!s());
    // A finished search of two letters or more: asked once, not at every key.
    type_into(app, "add-search", "vlc");
    assert_eq!(packages_asked(app)[asked..], ["vlc".to_string()], "asked once, after Done");
    assert!(s());
    assert_eq!(package_names(app), ["VLC media player", "VLC"]);
    let row = app.borrow().ui().global::<AddAppState>().get_packages().row_data(1).unwrap();
    assert_eq!((row.about.as_str(), row.status.as_str()), ("From the Microsoft Store", "Install"));
    // A late answer to an older search is dropped.
    app.borrow_mut().receive(DaemonMessage::Catalog {
        reply: CatalogReply::Packages { query: "vl".into(), packages: vec![], message: None },
    });
    common::settle();
    assert_eq!(package_names(app).len(), 2, "the stale answer changed nothing");
    // OK on a package installs it, in the chosen row; the progress and the
    // result show under the store's list.
    press(app, "add-pkg-0");
    assert_eq!(
        last_sent(app),
        Some(UiMessage::Catalog(CatalogRequest::Install {
            entry_id: "winget:VideoLAN.VLC".into(),
            row_id: Some("watch".into()),
            name: Some("VLC media player".into()),
        }))
    );
    assert_eq!(store_message(app), "VLC media player is installed and on your home screen.");
    assert_eq!(message(app).0, "", "not in the line over Tenfoot's list");
    let status = app.borrow().ui().global::<AddAppState>().get_packages().row_data(0).unwrap().status;
    assert_eq!(status, "Added");
    // Installed already: OK sends nothing more.
    let before = app.borrow().sent().len();
    press(app, "add-pkg-0");
    assert_eq!(app.borrow().sent().len(), before);
    // No winget: a plain line in place of the list.
    app.borrow_mut().receive(DaemonMessage::Catalog {
        reply: CatalogReply::Packages {
            query: "vlc".into(),
            packages: vec![],
            message: Some("This PC has no winget, so Tenfoot can't look in the Windows app store.".into()),
        },
    });
    common::settle();
    let note = app.borrow().ui().global::<AddAppState>().get_store_note().to_string();
    assert!(note.contains("no winget"), "{note}");
    // Nothing found.
    type_into(app, "add-search", "Quilting club");
    let note = app.borrow().ui().global::<AddAppState>().get_store_note().to_string();
    assert_eq!(note, "Nothing in the Windows app store for that.");
    type_into(app, "add-search", "");
    assert!(!s(), "an empty search hides the store's list");
}

/// The daemon's progress and its "one at a time" answer show under the
/// store's list (the offline link itself finishes an install at once).
fn an_install_says_how_far_it_got(app: &AppRc) {
    open(app, "store");
    assert_eq!(focused(app), "add-pkg-0", "the store view focuses the first package");
    press(app, "add-pkg-1");
    assert!(matches!(last_sent(app), Some(UiMessage::Catalog(CatalogRequest::Install { entry_id, .. }))
        if entry_id == "msstore:XPDM1ZW6815MQM"));
    app.borrow_mut().receive(DaemonMessage::Catalog {
        reply: CatalogReply::Progress {
            entry_id: "msstore:XPDM1ZW6815MQM".into(),
            stage: InstallStage::Downloading,
            message: "Downloading VLC…".into(),
        },
    });
    common::settle();
    assert_eq!(store_message(app), "Downloading VLC…");
    app.borrow_mut().receive(DaemonMessage::Catalog {
        reply: CatalogReply::Failed {
            entry_id: Some("winget:Other.App".into()),
            message: "Another app is still being added. Try again when it is done.".into(),
        },
    });
    common::settle();
    assert!(store_message(app).starts_with("Another app"), "{}", store_message(app));
}

fn apps_on_this_pc_are_added_as_shortcuts_and_store_apps(app: &AppRc) {
    open(app, "");
    press(app, "add-open-installed");
    assert_eq!(focused(app), "add-installed-filter");
    assert_eq!(last_sent(app), Some(UiMessage::InstalledApps));
    let names: Vec<String> =
        app.borrow().ui().global::<AddAppState>().get_installed().iter().map(|e| e.name.to_string()).collect();
    assert_eq!(names, ["Arcade Classics", "Family Photos", "Home Movies Player", "Puzzle Time"]);
    press(app, "add-installed-0");
    assert!(matches!(added_app(app).launch, Launch::Shortcut { ref path } if path.ends_with("Arcade Classics.lnk")));
    let status = app.borrow().ui().global::<AddAppState>().get_installed().row_data(0).unwrap().status;
    assert_eq!(status, "Added");
    type_into(app, "add-installed-filter", "puzzle");
    let shown = app.borrow().ui().global::<AddAppState>().get_installed().row_count();
    assert_eq!(shown, 1, "the filter");
    press(app, "add-installed-0");
    assert!(
        matches!(added_app(app).launch, Launch::StoreApp { ref app_user_model_id } if app_user_model_id.ends_with("!App"))
    );
}

fn a_website_or_web_app_is_typed(app: &AppRc) {
    open(app, "website");
    assert_eq!(focused(app), "add-web-address");
    let before = app.borrow().sent().len();
    press(app, "add-web-add");
    assert_eq!(app.borrow().sent().len(), before, "no address, nothing sent");
    assert!(message(app).1);
    type_into(app, "add-web-address", "music.example.com");
    press(app, "add-web-mode-app");
    press(app, "add-web-add");
    let added = added_app(app);
    assert_eq!(added.name, "Example");
    assert!(
        matches!(added.launch, Launch::Website { ref url, window_mode: WindowMode::App, .. } if url == "https://music.example.com")
    );
    assert_eq!(message(app), ("Example is on the home screen now.".into(), false));
}

fn a_program_with_options_or_a_shortcut_is_typed(app: &AppRc) {
    open(app, "program");
    type_into(app, "add-prog-path", r"C:\Games\My Game.exe");
    type_into(app, "add-prog-args", r#"--tv --profile "Living room""#);
    press(app, "add-prog-add");
    let added = added_app(app);
    assert_eq!(added.name, "My Game");
    assert!(matches!(&added.launch, Launch::Program { command, args, .. }
        if command == r"C:\Games\My Game.exe" && args == &["--tv", "--profile", "Living room"]));
    type_into(app, "add-prog-path", r"C:\Users\Public\Desktop\Game.url");
    type_into(app, "add-prog-name", "Weekend game");
    press(app, "add-prog-add");
    let added = added_app(app);
    assert_eq!(added.name, "Weekend game");
    assert!(matches!(added.launch, Launch::Shortcut { .. }));
}

/// Saturday item 4: Browse beside the path, with the remote. The offline
/// link's folders stand in for the daemon's (`icons browse`).
fn a_program_is_chosen_by_browsing(app: &AppRc) {
    open(app, "program");
    press(app, "add-prog-browse");
    assert!(app.borrow().picker_open());
    assert_eq!(focused(app), "pick-entry-0", "the places, Start menu first");
    ok(app);
    assert_eq!(focused(app), "pick-up", "inside a folder, Up comes first");
    assert_eq!(entry_count(app), 2, "Games and Notepad");
    press(app, "pick-entry-0");
    press(app, "pick-up");
    assert_eq!(focused(app), "pick-entry-0", "on the folder one came from");
    // Back goes up, then leaves the picker for the form, the path unchanged.
    for _ in 0..2 {
        assert!(app.borrow().picker_open());
        app.borrow_mut().action(Action::Back);
        common::settle();
    }
    assert!(!app.borrow().picker_open());
    assert_eq!((state_view(app).as_str(), focused(app).as_str()), ("program", "add-prog-browse"));
    // A shortcut chosen: the path is filled in and the focus is on Add.
    press(app, "add-prog-browse");
    press(app, "pick-entry-0");
    press(app, "pick-entry-1");
    assert_eq!((state_view(app).as_str(), focused(app).as_str()), ("program", "add-prog-add"));
    press(app, "add-prog-add");
    let added = added_app(app);
    assert_eq!(added.name, "Notepad");
    assert!(
        matches!(&added.launch, Launch::Shortcut { path, .. } if path.ends_with("Notepad.lnk")),
        "{:?}",
        added.launch
    );
}

/// Saturday item 6: a tile added by hand gets a lettered picture; right after
/// adding, "Choose its picture" opens that tile in Tiles, and Back comes
/// back to the form.
fn its_picture_is_chosen_after_adding(app: &AppRc) {
    open(app, "program");
    press(app, "add-prog-browse");
    press(app, "pick-entry-0");
    press(app, "pick-entry-1");
    let pictured = || app.borrow().ui().global::<AddAppState>().get_picture_for().to_string();
    assert_eq!(pictured(), "", "nothing added yet");
    press(app, "add-prog-add");
    assert_ne!(pictured(), "");
    assert_eq!(focused(app), "add-picture", "the next step has the focus");
    press(app, "add-picture");
    let screen = app.borrow().current_screen().to_string();
    if screen == "settings" {
        // The offline sample's code guards adding apps.
        for d in [Action::Digit1, Action::Digit2, Action::Digit3, Action::Digit4] {
            app.borrow_mut().action(d);
            common::settle();
        }
    }
    assert_eq!(app.borrow().current_screen(), "icons");
    app.borrow_mut().action(Action::Back);
    common::settle();
    assert_eq!(app.borrow().current_screen(), "add-app");
    assert_eq!(state_view(app), "program");
}

fn state_view(app: &AppRc) -> String {
    app.borrow().ui().global::<AddAppState>().get_view().to_string()
}

fn entry_count(app: &AppRc) -> usize {
    app.borrow().ui().global::<PickerState>().get_browser().entries.row_count()
}

fn back_and_home(app: &AppRc) {
    open(app, "");
    press(app, "add-open-website");
    app.borrow_mut().action(Action::Back);
    common::settle();
    assert_eq!(app.borrow().current_screen(), "add-app", "Back leaves the website view only");
    assert_eq!(focused(app), "add-open-website", "the focus returns to its button");
    press(app, "add-back");
    assert_ne!(app.borrow().current_screen(), "add-app", "Back in the library closes it");
    open(app, "program");
    app.borrow_mut().action(Action::Home);
    common::settle();
    assert_eq!(app.borrow().current_screen(), app.borrow().home_screen(), "Home goes home");
    // A late "added" answer while the library is closed leaves the home screen and its focus alone.
    let before = focused(app);
    let pictured = || app.borrow().ui().global::<AddAppState>().get_picture_for().to_string();
    let pictured_before = pictured();
    app.borrow_mut().receive(DaemonMessage::AppAdded {
        ok: true,
        message: "Added.".into(),
        app_id: Some("late-app".into()),
    });
    common::settle();
    assert_eq!(app.borrow().current_screen(), app.borrow().home_screen());
    assert_eq!(focused(app), before, "a closed screen never moves the focus");
    assert_eq!(pictured(), pictured_before, "a closed screen is not redrawn");
}

// ----- Pictures -----

#[test]
#[ignore = "writes pictures; run with --ignored"]
fn pictures() {
    common::init();
    let out = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../shots/slint/add-app");
    std::fs::create_dir_all(&out).expect("shots/slint/add-app");
    let app = common::one_row_app();
    let save = |name: &str| {
        let buf = app.borrow().ui().window().take_snapshot().expect("a snapshot");
        let file = std::fs::File::create(out.join(format!("add-app-{name}.png"))).expect("the file");
        let mut enc = png::Encoder::new(std::io::BufWriter::new(file), buf.width(), buf.height());
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        enc.write_header().and_then(|mut w| w.write_image_data(buf.as_bytes())).expect("written");
    };
    for view in tenfoot_ui::screens::add_app::VIEWS {
        for (scale, text) in [("1x", 1.0), ("2x", 2.0)] {
            common::show(&app, "add-app", view, common::display(false, text));
            let name = if view.is_empty() { "library" } else { view };
            save(&format!("{name}-{scale}"));
            if view.is_empty() {
                // The list itself: the focus on the second entry scrolls it into view.
                common::focus(&app, "add-entry-1");
                save(&format!("library-list-{scale}"));
            }
        }
    }
}
