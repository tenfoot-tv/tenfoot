//! The Music screen and the visualizer, in offline mode (made-up stations,
//! songs and sound; nothing plays and nothing is listened to).
//!
//!   cargo test -p tenfoot-ui --test music
//!
//! `music_pictures` (ignored) draws both. Pictures go to shots/slint/music/ or
//! `TENFOOT_SHOTS_DIR`; `TENFOOT_COVER` is a picture for the made-up song.

mod common;

use std::path::{Path, PathBuf};

use launcher_core::levels::{self, BANDS, Levels};
use launcher_core::protocol::{
    Action, DaemonMessage, FilesReply, RadioReply, RadioRequest, UiMessage, VisualiserRequest,
};
use slint::{ComponentHandle, Model};
use tenfoot_ui::app::{AppRc, Options};
use tenfoot_ui::screens::visualiser::{levels_message, set_frame_ms};
use tenfoot_ui::{MusicState, NowPlaying, VisualiserState};

const PLAY: &str = "visualiser-play";

fn act(app: &AppRc, action: Action) {
    app.borrow_mut().action(action);
    answered(app);
}

/// The answers of the offline daemon are in.
fn answered(app: &AppRc) {
    app.borrow_mut().pump();
    common::settle();
    app.borrow_mut().refresh_focus(false);
}

fn focused(app: &AppRc) -> String {
    app.borrow().focused().unwrap_or_default()
}

fn screen(app: &AppRc) -> &'static str {
    app.borrow().current_screen()
}

fn state<T>(app: &AppRc, read: impl Fn(&VisualiserState) -> T) -> T {
    read(&app.borrow().ui().global::<VisualiserState>())
}

fn music<T>(app: &AppRc, read: impl Fn(&MusicState) -> T) -> T {
    read(&app.borrow().ui().global::<MusicState>())
}

#[test]
fn my_music_is_the_chosen_folder_and_plays() {
    common::init();
    let app = common::app();
    home(&app, "blue-bar", "");
    app.borrow_mut().open("music", "library");
    answered(&app);
    assert!(common::focus(&app, "music-folder"));
    act(&app, Action::Ok);
    assert!(app.borrow().picker_open(), "the one file picker");
    act(&app, Action::Back);
    assert_eq!(focused(&app), "music-folder", "back on its button");
    // The daemon says which folder was chosen.
    let chosen = FilesReply::Settings { music_folder: Some(r"E:\Holiday".into()) };
    app.borrow_mut().receive(DaemonMessage::Files { reply: chosen });
    answered(&app);
    answered(&app);
    let names: Vec<_> = music(&app, |s| s.get_tracks()).iter().map(|r| r.name.to_string()).collect();
    let song = names.iter().position(|n| n == "Evening song").expect("its song, without the ending");
    assert!(!names.iter().any(|n| n.contains("jpg") || n.contains("trip")), "songs and folders only: {names:?}");
    assert!(common::focus(&app, &format!("music-track-{song}")));
    act(&app, Action::Ok);
    let plays = |app: &AppRc| music(app, |s| s.get_tracks()).row_data(song).expect("the song").playing;
    assert!(plays(&app));
    act(&app, Action::Ok);
    assert!(!plays(&app), "OK on the song that plays stops it");
    assert!(common::focus(&app, "music-track-0"));
    act(&app, Action::Ok);
    answered(&app);
    assert_eq!(music(&app, |s| s.get_tracks()).row_data(0).expect("a row").name, "Up one folder");
    act(&app, Action::Back);
}

/// `seconds` of drawn frames, as the film does it: 60 a second.
fn frames(app: &AppRc, seconds: f32, mut levels: impl FnMut(f32) -> Option<Levels>) {
    for i in 0..(seconds * 60.0) as u64 {
        if let Some(l) = levels(i as f32 / 60.0) {
            app.borrow_mut().receive(levels_message(&l));
        }
        i_slint_backend_testing::mock_elapsed_time(std::time::Duration::from_millis(if i % 3 == 2 { 16 } else { 17 }));
        slint::platform::update_timers_and_animations();
    }
}

fn listens(app: &AppRc) -> Vec<bool> {
    let said = |m: &UiMessage| match m {
        UiMessage::Visualiser(VisualiserRequest::Listen { on }) => Some(*on),
        _ => None,
    };
    app.borrow().sent().iter().filter_map(said).collect()
}

fn home(app: &AppRc, shell: &str, view: &str) {
    app.borrow_mut().set_display(common::display(false, 1.0));
    app.borrow_mut().set_home(shell);
    app.borrow_mut().show_view(shell, view);
    answered(app);
}

#[test]
fn the_visualizer_opens_from_what_plays_and_keeps_the_style() {
    common::init();
    let app = common::app();
    for (shell, style) in [("blue-bar", "lights"), ("living-room", "lights"), ("one-row", "bars"), ("dock", "bars")] {
        home(&app, shell, "now-playing");
        assert!(common::focus(&app, "now-playing-visualiser"), "{shell}");
        let before = listens(&app).len();
        act(&app, Action::Ok);
        assert_eq!(screen(&app), "visualiser", "{shell}");
        assert_eq!(focused(&app), PLAY, "{shell}");
        assert_eq!(state(&app, |s| s.get_style()), style, "{shell}: its own style first");
        assert_eq!(listens(&app)[before..], [true], "{shell}");
        act(&app, Action::Back);
        assert_eq!(screen(&app), shell);
        assert_eq!(focused(&app), "now-playing-visualiser", "{shell}: back where it was opened");
        assert_eq!(listens(&app)[before..], [true, false], "{shell}: it stops listening");
    }

    // The choice is the home screen's own and is kept.
    home(&app, "blue-bar", "now-playing");
    app.borrow_mut().open("visualiser", "");
    answered(&app);
    let mut seen = Vec::new();
    for action in [Action::Down, Action::Down, Action::Down, Action::Down, Action::Up] {
        act(&app, action);
        assert_eq!(focused(&app), PLAY);
        seen.push(state(&app, |s| s.get_style_name()).to_string());
    }
    assert_eq!(seen, ["Bars", "Rings", "Canyon", "Dream", "Canyon"]);
    act(&app, Action::Back);
    app.borrow_mut().open("visualiser", "");
    answered(&app);
    assert_eq!(state(&app, |s| s.get_style()), "canyon", "kept");
    // Canyon: Left and Right its speed, with an end on both sides; Menu its colors.
    let speed = || state(&app, |s| s.get_speed_name()).to_string();
    let colors = || state(&app, |s| s.get_colors_name()).to_string();
    assert_eq!((speed().as_str(), colors().as_str()), ("1×", "Colors change"));
    act(&app, Action::Right);
    assert_eq!(speed(), "1½×");
    for (key, end) in [(Action::Right, "5×"), (Action::Left, "¼×")] {
        for _ in 0..9 {
            act(&app, key);
        }
        assert_eq!(speed(), end);
        assert_eq!(state(&app, |s| s.get_style()), "canyon", "the picture stays");
    }
    act(&app, Action::Menu);
    assert_eq!(colors(), "Lava");
    assert!(state(&app, |s| s.get_scene().land.size().width) > 0, "it is painted");
    // Dream: painted too, with its own colors, starting with them all.
    act(&app, Action::Down);
    assert_eq!(state(&app, |s| s.get_style()), "dream");
    assert_eq!(colors(), "Colors change");
    act(&app, Action::Menu);
    assert_eq!(colors(), "Aurora");
    common::settle();
    assert!(state(&app, |s| s.get_scene().land.size().width) > 0, "Dream is painted");
    act(&app, Action::Back);
    home(&app, "one-row", "now-playing");
    app.borrow_mut().open("visualiser", "");
    answered(&app);
    assert_eq!(state(&app, |s| s.get_style()), "bars", "another home screen has its own");
    act(&app, Action::Back);

    // Off: no way to it on what plays.
    let options = [("visualiser".to_string(), "off".to_string())].into();
    app.borrow_mut().send(UiMessage::ShellSettings { shell: "living-room".into(), options });
    answered(&app);
    home(&app, "living-room", "now-playing");
    assert!(!common::focus(&app, "now-playing-visualiser"));
    assert!(common::focus(&app, "now-playing-next"));
}

#[test]
fn the_song_leaves_and_comes_back_with_any_button() {
    common::init();
    let app = common::app();
    app.borrow_mut().open("visualiser", "");
    answered(&app);
    let line = || state(&app, |s| s.get_line());
    assert!(line(), "it opens with the song");
    assert_eq!(state(&app, |s| s.get_title()), "Stillwater Tides");
    for action in [Action::Up, Action::Down, Action::Left, Action::Ok, Action::Ok, Action::Menu] {
        frames(&app, 7.5, |_| None);
        assert!(!line(), "the song leaves ({action:?})");
        app.borrow_mut().refresh_focus(false);
        assert_eq!(focused(&app), PLAY, "the focus stays");
        act(&app, action);
        assert!(line(), "{action:?} shows it");
        if action == Action::Ok && !state(&app, |s| s.get_playing()) {
            // Paused: it stays. (The second OK plays again.)
            frames(&app, 9.0, |_| None);
            act(&app, Action::Ok);
        }
    }
    assert!(state(&app, |s| s.get_playing()));
}

/// Nothing runs when nothing changes (rule 5): with the song line gone and
/// no time to count, the once-a-second timer rests until a button.
#[test]
fn the_second_timer_rests_when_the_line_has_left_and_no_time_shows() {
    common::init();
    let app = common::app();
    app.borrow_mut().open("visualiser", "");
    answered(&app);
    app.borrow().ui().global::<VisualiserState>().set_timed(false);
    frames(&app, 7.5, |_| None);
    assert!(!state(&app, |s| s.get_line()), "the song leaves");
    let idle = state(&app, |s| s.get_idle());
    frames(&app, 5.0, |_| None);
    assert_eq!(state(&app, |s| s.get_idle()), idle, "no ticks once there is nothing to do");
    act(&app, Action::Up);
    assert!(state(&app, |s| s.get_line()), "a button brings the line back");
}

/// The arrows beside the speed change it, as Left and Right do, so a mouse
/// or a touch reaches it too (rule 10).
#[test]
fn the_speed_arrows_change_the_speed() {
    common::init();
    let app = common::app();
    app.borrow_mut().open("visualiser", "bars");
    answered(&app);
    let speed = || state(&app, |s| s.get_speed_name().to_string());
    let usual = speed();
    // As a click does: with the app free to answer.
    let click = |by: i32| {
        let ui = app.borrow().ui().clone_strong();
        ui.global::<VisualiserState>().invoke_speed(by);
    };
    click(1);
    answered(&app);
    let faster = speed();
    assert_ne!(faster, usual, "the right arrow makes it faster");
    act(&app, Action::Left);
    assert_eq!(speed(), usual, "Left undoes it");
    click(-1);
    answered(&app);
    assert_ne!(speed(), usual, "the left arrow makes it slower");
    assert_eq!(state(&app, |s| s.get_style()), "bars", "the picture stays");
}

#[test]
fn the_picture_follows_the_levels_and_is_calm_without() {
    common::init();
    let app = common::app();
    app.borrow_mut().open("visualiser", "bars");
    answered(&app);
    set_frame_ms(app.borrow().ui(), 16);
    let band = |i: usize| state(&app, |s| s.get_scene().bands.row_data(i).unwrap_or_default());
    let mut loud = Levels { bass: 1.0, beat: 1.0, ..Levels::default() };
    loud.bands[3] = 1.0;
    frames(&app, 0.5, |_| Some(loud));
    assert!(band(3) > 0.9 && band(20) < 0.05, "{} {}", band(3), band(20));
    frames(&app, 0.5, |_| Some(Levels::default()));
    assert!(band(3) < 0.05, "silence lies flat: {}", band(3));
    // Paused in offline mode: no made-up music either.
    act(&app, Action::Ok);
    frames(&app, 3.0, |_| None);
    let calm: Vec<f32> = (0..BANDS).map(band).collect();
    assert!(calm.iter().all(|b| (0.02..0.5).contains(b)), "{calm:?}");
    assert!(state(&app, |s| s.get_scene().beat) < 0.01, "and no beat");
    act(&app, Action::Back);
    let closed = band(5);
    frames(&app, 1.0, |_| None);
    assert_eq!(band(5), closed, "nothing moves once it is closed");
    set_frame_ms(app.borrow().ui(), 0);
}

#[test]
fn no_movement_is_one_still_picture() {
    common::init();
    let app = common::app();
    app.borrow_mut().set_display(tenfoot_ui::skin::Display { reduce_motion: true, ..common::display(false, 1.0) });
    answered(&app);
    app.borrow_mut().open("visualiser", "bars");
    answered(&app);
    let bands = || state(&app, |s| s.get_scene().bands.iter().collect::<Vec<_>>());
    let before = bands();
    assert!(before.iter().any(|b| *b > 0.4), "something to see: {before:?}");
    frames(&app, 2.0, |t| Some(levels::sample(t)));
    assert_eq!(bands(), before);
    assert!(listens(&app).is_empty(), "nothing is listened to");
}

#[test]
fn radio_with_the_remote() {
    common::init();
    let app = common::app();
    for shell in ["blue-bar", "living-room"] {
        home(&app, shell, "");
        app.borrow_mut().open("music", "radio");
        answered(&app);
        let stations = || music(&app, |s| s.get_stations().iter().collect::<Vec<_>>());
        assert_eq!(stations().len(), 12, "{shell}: the popular stations");
        assert!(stations()[0].favorite && !stations()[5].favorite, "{shell}: the favorites first");

        // OK plays, OK again stops.
        assert!(common::focus(&app, "music-station-2"), "{shell}");
        act(&app, Action::Ok);
        assert!(stations()[2].playing, "{shell}");
        assert_eq!(music(&app, |s| s.get_source()), "Internet radio");
        act(&app, Action::Ok);
        assert!(!stations()[2].playing, "{shell}");

        // What goes wrong is said; "Connecting" until then.
        app.borrow_mut().receive(DaemonMessage::Radio { reply: RadioReply::Failed { message: "No.".into() } });
        assert_eq!(music(&app, |s| (s.get_status().to_string(), s.get_warning())), ("No.".to_string(), true));

        // Menu keeps it in Favorites.
        assert!(common::focus(&app, "music-station-4"), "{shell}");
        act(&app, Action::Menu);
        let saved = || music(&app, |s| s.get_saved().iter().map(|r| r.name.to_string()).collect::<Vec<_>>());
        assert_eq!(saved(), ["Harbour Jazz", "Night Drive FM", "Rock Garage"], "{shell}");
        act(&app, Action::Menu);
        assert_eq!(saved().len(), 2, "{shell}");

        // A kind of music.
        assert!(common::focus(&app, "music-kind-jazz"), "{shell}");
        act(&app, Action::Ok);
        assert_eq!(stations().iter().map(|r| r.name.to_string()).collect::<Vec<_>>(), ["Harbour Jazz"], "{shell}");
        assert_eq!(saved().len(), 2, "{shell}: the favorites stay");
        let last = app.borrow().sent().into_iter().rfind(|m| matches!(m, UiMessage::Radio(_)));
        let asked = RadioRequest::Search { query: None, country: None, tag: Some("jazz".into()) };
        assert_eq!(last, Some(UiMessage::Radio(asked)), "{shell}");
        assert!(common::focus(&app, "music-kind-popular"), "{shell}");
        act(&app, Action::Ok);
        act(&app, Action::Home);
        assert_eq!(screen(&app), shell);
    }
}

#[test]
fn the_sections_of_music() {
    common::init();
    let app = common::app();
    home(&app, "blue-bar", "now-playing");
    app.borrow_mut().open("music", "");
    answered(&app);
    assert_eq!(focused(&app), "group-now");
    act(&app, Action::Right);
    assert_eq!(focused(&app), "music-player", "the player is the first choice");
    act(&app, Action::Down);
    assert_eq!(focused(&app), "music-visualiser", "the visualizer next");
    act(&app, Action::Ok);
    assert_eq!(screen(&app), "visualiser");
    act(&app, Action::Back);
    assert_eq!((screen(&app), focused(&app).as_str()), ("music", "music-visualiser"));
    act(&app, Action::Left);
    for group in ["group-radio", "group-favorites", "group-library"] {
        act(&app, Action::Down);
        assert_eq!(focused(&app), group);
    }
    assert!(common::focus(&app, "music-folder"));
    act(&app, Action::Back);
    if screen(&app) == "music" {
        act(&app, Action::Back);
    }
    assert_eq!(screen(&app), "blue-bar");
    // The plain look: the same sections over the list.
    home(&app, "living-room", "now-playing");
    app.borrow_mut().open("music", "");
    answered(&app);
    assert!(common::focus(&app, "music-visualiser"));
    assert!(common::focus(&app, "music-section-library"));
    act(&app, Action::Ok);
    assert!(common::focus(&app, "music-track-0"));
    assert!(!common::focus(&app, "music-visualiser"));
}

// ----- Pictures -----

fn out_dir() -> PathBuf {
    let dir = std::env::var_os("TENFOOT_SHOTS_DIR")
        .map_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../../shots/slint/music"), PathBuf::from);
    std::fs::create_dir_all(&dir).expect("the folder");
    dir
}

fn save(app: &AppRc, name: &str) {
    let buf = app.borrow().ui().window().take_snapshot().expect("a snapshot");
    let file = std::fs::File::create(out_dir().join(format!("{name}.png"))).expect("the picture file");
    let mut enc = png::Encoder::new(std::io::BufWriter::new(file), buf.width(), buf.height());
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header().and_then(|mut w| w.write_image_data(buf.as_bytes())).expect("the picture is written");
}

fn colours(app: &AppRc, shell: &str, set: Option<&str>) {
    let skin = set.map(|id| Box::new(launcher_core::theme::presets::preset_skin(shell, id).expect("the set")));
    app.borrow_mut().receive(DaemonMessage::Skin { shell: shell.into(), skin, safe: false });
    common::settle();
}

/// The made-up song's cover, if there is one.
fn cover(app: &AppRc) {
    let Some(path) = std::env::var_os("TENFOOT_COVER") else { return };
    let art = slint::Image::load_from_path(Path::new(&path)).expect("the cover");
    {
        let a = app.borrow();
        let p = a.ui().global::<NowPlaying>();
        p.set_art(art);
        p.set_has_art(true);
    }
    // The screens read it again.
    app.borrow_mut().receive(DaemonMessage::Radio { reply: RadioReply::State { station: None, playing: false } });
    common::settle();
}

fn visualiser(app: &AppRc, style: &str, name: &str) {
    app.borrow_mut().open("visualiser", style);
    answered(app);
    cover(app);
    set_frame_ms(app.borrow().ui(), 16);
    // A little after a beat, where much is lit at once.
    frames(app, 4.5, |t| Some(levels::sample(t)));
    save(app, &format!("{name}-{style}-song"));
    frames(app, 5.0, |t| Some(levels::sample(t + 4.5)));
    save(app, &format!("{name}-{style}"));
    set_frame_ms(app.borrow().ui(), 0);
    act(app, Action::Back);
}

#[test]
#[ignore = "writes pictures; run with --ignored"]
fn music_pictures() {
    common::init();
    let app = common::app();
    let only = std::env::var("TENFOOT_ONLY").unwrap_or_default();
    home(&app, "blue-bar", "now-playing");
    cover(&app);
    if only.is_empty() || only == "music" {
        save(&app, "home-blue-bar");
        common::focus(&app, "now-playing-visualiser");
        save(&app, "home-blue-bar-song-chosen");
        app.borrow_mut().open("music", "");
        answered(&app);
        act(&app, Action::Right);
        save(&app, "music-now");
        act(&app, Action::Left);
        act(&app, Action::Down);
        save(&app, "music-radio");
        common::focus(&app, "music-station-3");
        save(&app, "music-radio-station");
        app.borrow_mut().receive(DaemonMessage::Radio {
            reply: RadioReply::Failed {
                message: "Quiet Room is not answering. Choose another station, or try again later.".into(),
            },
        });
        answered(&app);
        save(&app, "music-radio-failed");
        act(&app, Action::Left);
        act(&app, Action::Down);
        common::focus(&app, "music-saved-0");
        save(&app, "music-favorites");
        common::focus(&app, "music-track-5");
        save(&app, "music-library");
        act(&app, Action::Home);
    }
    if only.is_empty() || only == "blue" {
        for style in ["lights", "bars", "rings", "canyon", "dream"] {
            visualiser(&app, style, "blue");
        }
    }
    if only.is_empty() || only == "others" {
        colours(&app, "blue-bar", Some("amber-bar"));
        visualiser(&app, "lights", "amber");
        visualiser(&app, "rings", "amber");
        colours(&app, "blue-bar", None);
        home(&app, "pop-sticker", "");
        visualiser(&app, "rings", "pop-sticker");
        home(&app, "living-room", "now-playing");
        cover(&app);
        save(&app, "home-living-room");
        visualiser(&app, "bars", "living-room");
        home(&app, "living-room", "now-playing");
        cover(&app);
        app.borrow_mut().open("music", "");
        answered(&app);
        save(&app, "living-room-music-now");
        app.borrow_mut().open("music", "radio");
        answered(&app);
        common::focus(&app, "music-station-0");
        save(&app, "living-room-music-radio");
    }
    // Large text, and a small old screen.
    if only.is_empty() || only == "sizes" {
        for (w, h, scale, name) in [(1920, 1080, 2.0, "large-text"), (1024, 768, 1.0, "1024x768")] {
            let app = tenfoot_ui::offline_app(Options::default(), (w, h)).expect("the window");
            home(&app, "blue-bar", "now-playing");
            app.borrow_mut().set_display(common::display(false, scale));
            cover(&app);
            for (screen, view) in [("music", ""), ("music", "radio"), ("visualiser", "bars"), ("visualiser", "rings")] {
                app.borrow_mut().open(screen, view);
                answered(&app);
                save(&app, &format!("{name}-{screen}{view}"));
                act(&app, Action::Home);
            }
        }
    }
}
