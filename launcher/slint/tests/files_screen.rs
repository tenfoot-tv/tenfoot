//! The Files screen and the file picker, on the offline link's made-up
//! folders (`core::browser::sample_folder`): no file is read and nothing
//! plays. Where the focus goes after Back, in both kinds of look.
//!
//!   cargo test -p tenfoot-ui --test files_screen
//!   cargo test -p tenfoot-ui --test files_screen -- --ignored    # pictures

mod common;
mod random;

use std::path::{Path, PathBuf};

use launcher_core::icons::requests::{BrowseWant, EntryKind, IconsReply};
use launcher_core::protocol::{Action, ConfigFile, DaemonMessage, FilesReply, FilesRequest, SessionState, UiMessage};
use slint::{ComponentHandle, Model};
use tenfoot_ui::app::{AppRc, Options};
use tenfoot_ui::core::browser::sample_folder;
use tenfoot_ui::link::offline::Replies;
use tenfoot_ui::{FilesState, HomeData, PickerState, SettingsState};

/// One home screen in the glass look, one with the plain pages.
const LOOKS: [&str; 2] = ["blue-bar", "one-row"];

#[test]
fn files_screen() {
    common::init();
    for home in LOOKS {
        common::set_under(home);
        let replies = Replies::default();
        let app = tenfoot_ui::offline_app_with(Options::default(), common::SIZE, replies.clone()).expect("the window");
        common::settle();
        back_goes_up_then_to_the_place_then_out(&app, home);
        a_picture_comes_back_to_its_row(&app);
        a_video_comes_back_to_its_row(&app);
        a_song_plays_until_it_is_stopped(&app);
        a_stick_taken_out_leaves_the_screen_usable(&app, &replies);
        the_picker_gives_one_answer_or_none(&app);
        the_music_folder_is_chosen(&app);
        the_ways_in(&app);
    }
    the_tile_opens_the_screen();
    every_size_keeps_the_focus_in_view();
}

fn act(app: &AppRc, action: Action) {
    app.borrow_mut().action(action);
    common::settle();
    app.borrow_mut().refresh_focus(false);
}

fn choose(app: &AppRc, id: &str) {
    assert!(common::focus(app, id), "{id} can take the focus");
    act(app, Action::Ok);
}

fn focused(app: &AppRc) -> String {
    app.borrow().focused().unwrap_or_default()
}

fn on(app: &AppRc) -> String {
    app.borrow().current_screen().to_string()
}

fn show(app: &AppRc, screen: &str, view: &str) {
    common::show(app, screen, view, common::display(false, 1.0));
}

fn receive(app: &AppRc, message: DaemonMessage) {
    app.borrow_mut().receive(message);
    common::settle();
    app.borrow_mut().refresh_focus(false);
}

/// The row of a file in the folder that is open.
fn row(app: &AppRc, name: &str) -> String {
    let data = app.borrow().ui().global::<FilesState>().get_folder();
    let at = data.entries.iter().position(|e| e.name == name).unwrap_or_else(|| panic!("{name} is listed"));
    format!("files-entry-{at}")
}

fn sent(app: &AppRc) -> Vec<FilesRequest> {
    let all = app.borrow().sent();
    all.into_iter().filter_map(|m| if let UiMessage::Files(r) = m { Some(r) } else { None }).collect()
}

fn back_goes_up_then_to_the_place_then_out(app: &AppRc, home: &str) {
    show(app, "files", "");
    assert_eq!(focused(app), "group-place-0", "the last folder used comes first");
    // The folder is still on its way when OK comes: it takes the focus then.
    choose(app, "group-place-7");
    let first = focused(app);
    assert!(first == "files-entry-0" || first == "files-up", "{home}: inside the stick, on {first}");
    choose(app, &row(app, "Holiday"));
    choose(app, &row(app, "Empty folder"));
    assert_eq!(focused(app), "files-up", "an empty folder still has a way up");
    act(app, Action::Back);
    assert_eq!(focused(app), row(app, "Empty folder"));
    act(app, Action::Back);
    assert_eq!(focused(app), row(app, "Holiday"));
    act(app, Action::Back);
    assert_eq!(focused(app), "group-place-7", "{home}: the place it is in");
    assert_eq!(on(app), "files");
    act(app, Action::Back);
    assert_eq!(on(app), home);
}

fn a_picture_comes_back_to_its_row(app: &AppRc) {
    show(app, "files", "folder");
    let from = row(app, "Balcony.jpg");
    choose(app, &from);
    let name = || app.borrow().ui().global::<FilesState>().get_picture_name().to_string();
    assert!(app.borrow().ui().global::<FilesState>().get_picture_open());
    assert_eq!((focused(app).as_str(), name().as_str()), ("files-picture", "Balcony.jpg"));
    act(app, Action::Left);
    assert_eq!(name(), "Balcony.jpg", "the first one stays");
    act(app, Action::Right);
    act(app, Action::Right);
    assert_eq!(name(), "Harbour.jpg", "the video and the song are passed over");
    act(app, Action::Right);
    assert_eq!((focused(app).as_str(), name().as_str()), ("files-picture", "Harbour.jpg"));
    act(app, Action::Back);
    assert!(!app.borrow().ui().global::<FilesState>().get_picture_open());
    assert_eq!(focused(app), row(app, "Harbour.jpg"), "on the picture that was seen last");
}

fn a_video_comes_back_to_its_row(app: &AppRc) {
    show(app, "files", "folder");
    let video = row(app, "Road trip.mkv");
    choose(app, &video);
    let last = sent(app).pop();
    assert!(matches!(&last, Some(FilesRequest::Open { path }) if path.ends_with("Road trip.mkv")), "{last:?}");
    receive(app, DaemonMessage::State { state: SessionState::App { app_ids: vec!["@video".into()] } });
    receive(app, DaemonMessage::AppExited { app_id: "@video".into(), code: Some(0) });
    receive(app, DaemonMessage::State { state: SessionState::Home });
    assert_eq!((on(app).as_str(), focused(app)), ("files", video.clone()));

    // Refused: said plainly, and the screen can be used again.
    choose(app, &video);
    let message = "Playing videos needs mpv.".to_string();
    receive(app, DaemonMessage::Files { reply: FilesReply::Failed { path: r"E:\x.mkv".into(), message } });
    receive(app, DaemonMessage::State { state: SessionState::Home });
    let before = sent(app).len();
    choose(app, &video);
    assert_eq!(sent(app).len(), before + 1, "a second try is sent");
    receive(app, DaemonMessage::AppExited { app_id: "@video".into(), code: Some(0) });
    receive(app, DaemonMessage::State { state: SessionState::Home });
}

fn a_song_plays_until_it_is_stopped(app: &AppRc) {
    show(app, "files", "folder");
    let song = row(app, "Evening song.mp3");
    choose(app, &song);
    let playing = || app.borrow().ui().global::<FilesState>().get_song().to_string();
    assert_eq!((playing().as_str(), focused(app)), ("Evening song.mp3", song.clone()));
    choose(app, "files-stop");
    assert_eq!(sent(app).last(), Some(&FilesRequest::Stop));
    assert_eq!(playing(), "");
    assert!(!focused(app).is_empty(), "the button is gone, something else has the focus");
}

fn a_stick_taken_out_leaves_the_screen_usable(app: &AppRc, replies: &Replies) {
    show(app, "files", "folder");
    choose(app, &row(app, "Day 1 - The coast"));
    let mut places = sample_folder(BrowseWant::Media, None).entries;
    assert!(places.pop().is_some_and(|e| e.kind == EntryKind::Usb));
    let reply = IconsReply::Folder { path: None, parent: None, entries: places, more: false };
    replies.push("icons", vec![DaemonMessage::Icons { reply }]);
    receive(app, DaemonMessage::Usb { drives: Vec::new() });
    let said = app.borrow().ui().global::<FilesState>().get_said().to_string();
    assert_eq!(said, "The USB stick was taken out.");
    assert_eq!((on(app).as_str(), focused(app).as_str()), ("files", "group-place-0"));
    act(app, Action::Back);
    assert_ne!(on(app), "files");
}

fn the_picker_gives_one_answer_or_none(app: &AppRc) {
    show(app, "settings", "general");
    assert!(open_music_folder(app), "the row is on the page");
    assert!(app.borrow().picker_open());
    let ids: Vec<String> = app.borrow().items().into_iter().map(|i| i.id).collect();
    assert!(ids.iter().all(|i| i.starts_with("pick-")), "only the picker can have the focus: {ids:?}");
    choose(app, "pick-cancel");
    assert!(!app.borrow().picker_open());
    assert_eq!(focused(app), "general-music-folder", "Cancel goes back to the row");
    act(app, Action::Ok);
    act(app, Action::Back);
    assert_eq!(focused(app), "general-music-folder", "so does Back");
    assert!(!sent(app).iter().any(|r| matches!(r, FilesRequest::MusicFolder { path: Some(_) })));
    act(app, Action::Ok);
    act(app, Action::Home);
    assert!(!app.borrow().picker_open(), "Home closes it");
    assert!(tenfoot_ui::screens::find(&on(app)).is_some_and(|d| d.home));
}

/// Opens the folder picker from General; in the glass look its row is in the
/// Sound group.
fn open_music_folder(app: &AppRc) -> bool {
    common::focus(app, "group-general-sound");
    common::focus(app, "general-music-folder") && {
        act(app, Action::Ok);
        true
    }
}

fn the_music_folder_is_chosen(app: &AppRc) {
    show(app, "settings", "general");
    assert!(open_music_folder(app));
    choose(app, "pick-entry-6");
    let path = app.borrow().ui().global::<PickerState>().get_path().to_string();
    assert_eq!(path, r"D:\");
    choose(app, "pick-ok");
    let want = FilesRequest::MusicFolder { path: Some(r"D:\".into()) };
    assert_eq!(sent(app).last(), Some(&want));
    assert_eq!(focused(app), "general-music-folder");
    assert_ne!(app.borrow().ui().global::<SettingsState>().get_music_folder(), "");
}

fn the_ways_in(app: &AppRc) {
    show(app, "settings", "list");
    choose(app, "settings-files");
    assert_eq!(on(app), "files");
    act(app, Action::Back);
    assert_eq!(on(app), "settings");
}

/// The tile from Add an app (an app entry with `launch {kind: builtIn}`)
/// opens the screen: the daemon is never asked to start it, and Back goes
/// home.
fn the_tile_opens_the_screen() {
    use launcher_core::apps::Launch;
    let rig = random::Rig::named(&[("Watch", &["Films", "Files"])], Options::default());
    let app = &rig.app;
    let paths = launcher_core::config::ConfigPaths::new(&rig.root);
    let (apps, _) = paths.load_apps().expect("the apps");
    let mut entry = apps.into_iter().find(|a| a.name == "Files").expect("the tile");
    entry.launch = Launch::BuiltIn { screen: "files".into() };
    paths.save_app(&entry).expect("saved");
    receive(app, DaemonMessage::ConfigChanged { what: ConfigFile::Apps });
    app.borrow_mut().set_home("one-row");
    choose(app, "tile-0-1");
    assert_eq!(on(app), "files");
    assert!(!app.borrow().sent().iter().any(|m| matches!(m, UiMessage::Launch { .. })));
    act(app, Action::Back);
    assert_eq!(on(app), "one-row");
}

fn every_size_keeps_the_focus_in_view() {
    for size in [(1024, 768), (1280, 720), (3840, 2160)] {
        for text in [1.0, 2.0] {
            let app = tenfoot_ui::offline_app(Options::default(), size).expect("the window");
            for home in LOOKS {
                common::set_under(home);
                common::show(&app, "files", "folder", common::display(true, text));
                for _ in 0..12 {
                    act(&app, Action::Down);
                    in_view(&app, size);
                }
                common::show(&app, "settings", "general", common::display(true, text));
                assert!(open_music_folder(&app));
                for _ in 0..9 {
                    act(&app, Action::Down);
                    in_view(&app, size);
                }
                act(&app, Action::Home);
            }
        }
    }
}

fn in_view(app: &AppRc, (_, h): (u32, u32)) {
    let a = app.borrow();
    let id = a.focused().unwrap_or_default();
    let item = a.items().into_iter().find(|i| i.id == id).unwrap_or_else(|| panic!("{id:?} is on the screen"));
    let r = item.rect;
    assert!(r.y >= -1.0 && r.y + r.height <= h as f32 + 1.0, "{id} at {r:?} is inside the {h} high window");
}

// ----- Pictures -----

fn out_dir() -> PathBuf {
    let dir = std::env::var_os("TENFOOT_SHOTS_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../../shots/slint/files"));
    std::fs::create_dir_all(&dir).expect("the folder");
    dir
}

fn save(app: &AppRc, name: &str) {
    app.borrow().ui().global::<HomeData>().set_time("10:09".into());
    common::settle();
    let buf = app.borrow().ui().window().take_snapshot().expect("a snapshot");
    let file = std::fs::File::create(out_dir().join(format!("{name}.png"))).expect("the picture file");
    let mut enc = png::Encoder::new(std::io::BufWriter::new(file), buf.width(), buf.height());
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header().and_then(|mut w| w.write_image_data(buf.as_bytes())).expect("the picture is saved");
}

#[test]
#[ignore = "pictures"]
fn files_pictures() {
    common::init();
    let app = common::app();
    for (home, name) in [("blue-bar", "blue-bar"), ("one-row", "one-row")] {
        common::set_under(home);
        for (scale, tag) in [(1.0, ""), (2.0, "-2x")] {
            let show = |screen: &str, view: &str| common::show(&app, screen, view, common::display(false, scale));
            show("files", "");
            save(&app, &format!("{name}-places{tag}"));
            show("files", "folder");
            assert!(common::focus(&app, &row(&app, "Road trip.mkv")));
            save(&app, &format!("{name}-files{tag}"));
            choose(&app, &row(&app, "Evening song.mp3"));
            save(&app, &format!("{name}-files-song{tag}"));
            choose(&app, "files-stop");
            show("files", "picture");
            save(&app, &format!("{name}-picture{tag}"));
            show("settings", "general");
            assert!(open_music_folder(&app));
            choose(&app, "pick-entry-7");
            common::focus(&app, "pick-entry-2");
            save(&app, &format!("{name}-picker-folder{tag}"));
            common::focus(&app, "pick-ok");
            save(&app, &format!("{name}-picker-ok{tag}"));
            act(&app, Action::Home);
            show("themes", "");
            choose(&app, "themes-own-picture");
            choose(&app, "pick-entry-1");
            common::focus(&app, "pick-entry-0");
            act(&app, Action::Down);
            save(&app, &format!("{name}-picker-file{tag}"));
            act(&app, Action::Home);
        }
    }
}
