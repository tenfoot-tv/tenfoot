//! A film of the launcher at work, for showing it to people. The scenes are a
//! text file, so the timing changes without a build. Every frame is drawn by
//! the launcher itself on a stepped clock; the daemon is the offline one
//! (nothing starts, nothing plays, nothing is asked of the internet).
//!
//!   cargo test -p tenfoot-ui --test film -- --ignored
//!
//! `TENFOOT_FILM_SCRIPT` is the scenes, `TENFOOT_FILM` the film,
//! `TENFOOT_FFMPEG` the encoder, `TENFOOT_README_CONFIG` a config folder with
//! the apps. `TENFOOT_FILM_SONG` (a mono 16-bit WAV that starts where the film
//! starts) moves the visualizer. `TENFOOT_FILM_PREVIEW` is a folder: one
//! picture at the end of each step instead of a film.
//!
//! A line of the scenes is `<beats> <what> [...]`: it happens, then that many
//! beats of the song are shown. `gap <beats> <name>` is room for something
//! filmed elsewhere. The list of sounds and gaps goes beside the film.

mod common;

use std::cell::RefCell;
use std::collections::{BTreeMap, VecDeque};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

use launcher_core::apps::{IconSource, TileBackground};
use launcher_core::config::ConfigPaths;
use launcher_core::icons::requests::{BrowseWant, EntryKind, FolderEntry, IconsReply};
use launcher_core::levels::{self, Levels};
use launcher_core::protocol::{self, Action, ConfigFile, DaemonMessage, IconsRequest, SessionState, UiMessage};
use slint::{ComponentHandle, SharedPixelBuffer};
use tenfoot_ui::app::{App, AppRc, Options};
use tenfoot_ui::core::input::KeyPress;
use tenfoot_ui::core::keyboard::KeyAct;
use tenfoot_ui::link::offline::OfflineLink;
use tenfoot_ui::link::{DaemonLink, Inbox};
use tenfoot_ui::screens::visualiser::{levels_message, set_frame_ms};
use tenfoot_ui::{AppWindow, BlueBarState, HomeData, NowPlaying};

/// Frames a beat: 60 a second, 122 beats a minute.
const BEAT: f64 = 60.0 * 60.0 / 122.0;
/// Where the first beat of the song is.
const SONG_STARTS_MS: f64 = 450.8;
/// Where in the video the film comes in.
const VIDEO_MS: f64 = 53_000.0;

/// The offline daemon, in reach of the film too, with folders of films and
/// songs that may be shown.
struct Daemon(Rc<RefCell<OfflineLink>>, Inbox, ConfigPaths);

fn film_folder(path: &str) -> Option<Vec<FolderEntry>> {
    let file = |name: &str, kind, mb: u64| FolderEntry {
        size: Some(mb * 1_048_576),
        ..FolderEntry::new(name, format!("{path}\\{name}"), kind)
    };
    let folder = |name: &str| FolderEntry {
        items: Some(12),
        ..FolderEntry::new(name, format!("{path}\\{name}"), EntryKind::Folder)
    };
    Some(match path.rsplit('\\').next()? {
        "Videos" => vec![
            folder("Family"),
            file("Big Buck Bunny.mp4", EntryKind::Video, 691),
            file("Night of the Living Dead (1968).mp4", EntryKind::Video, 1180),
            file("Sintel.mkv", EntryKind::Video, 1126),
        ],
        "Music" => vec![
            folder("Evening"),
            folder("Road songs"),
            file("Alan Walker - Dreamer.mp3", EntryKind::Music, 6),
            file("First light.flac", EntryKind::Music, 28),
            file("Slow river.mp3", EntryKind::Music, 8),
        ],
        _ => return None,
    })
}

impl Daemon {
    /// Rows are really changed, as the daemon does it.
    fn change_rows(&self, message: &UiMessage) -> bool {
        let (apps, _) = self.2.load_apps().expect("the apps");
        let mut file = self.2.load_rows(&apps).expect("the rows");
        match message {
            UiMessage::AddRow { title, app_id } => {
                for row in &mut file.rows {
                    row.apps.retain(|a| Some(a) != app_id.as_ref());
                }
                let mut row = file.rows[0].clone();
                row.id = title.to_lowercase().replace(' ', "-");
                row.title = title.clone();
                row.apps = app_id.iter().cloned().collect();
                file.rows.push(row);
            }
            UiMessage::MoveApp { app_id, row_id, index: None, by: None } => {
                for row in &mut file.rows {
                    row.apps.retain(|a| a != app_id);
                    if row.id == *row_id {
                        row.apps.push(app_id.clone());
                    }
                }
            }
            _ => return false,
        }
        let text = serde_json::to_string_pretty(&file).expect("the rows as text");
        std::fs::write(self.2.rows_file(), text).expect("the rows are saved");
        self.1.borrow_mut().push_back(DaemonMessage::ConfigChanged { what: ConfigFile::Rows });
        true
    }
}

impl DaemonLink for Daemon {
    fn send(&mut self, message: &UiMessage) {
        if self.change_rows(message) {
            return;
        }
        if let UiMessage::Icons { request: IconsRequest::Browse { path: Some(path), want } } = message
            && let Some(mut entries) = film_folder(path)
        {
            if *want == BrowseWant::Folder {
                entries.retain(|e| e.kind == EntryKind::Folder);
            }
            let reply =
                IconsReply::Folder { path: Some(path.clone()), parent: Some(String::new()), entries, more: false };
            return self.1.borrow_mut().push_back(DaemonMessage::Icons { reply });
        }
        if let UiMessage::Icons { request: IconsRequest::Describe { app_id } } = message {
            let reply = IconsReply::Tile {
                app_id: app_id.clone(),
                source: IconSource::Executable,
                background: TileBackground::Auto,
                auto_colors: serde_json::from_str(r##"{"background":"#1b2a41","foreground":"#ffffff"}"##)
                    .expect("colors"),
                browser: None,
                browsers: Vec::new(),
                block_ads: None,
                keep_open: Some(false),
                online_pictures: false,
            };
            return self.1.borrow_mut().push_back(DaemonMessage::Icons { reply });
        }
        self.0.borrow_mut().send(message);
    }
    fn set_heartbeat(&mut self, on: bool) {
        self.0.borrow_mut().set_heartbeat(on);
    }
    fn heartbeat(&self) -> bool {
        self.0.borrow().heartbeat()
    }
    fn sent(&self) -> Vec<UiMessage> {
        self.0.borrow().sent()
    }
}

fn copy(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).expect("a folder");
    for entry in std::fs::read_dir(from).expect("the folder to copy").flatten() {
        let target = to.join(entry.file_name());
        if entry.path().is_dir() {
            copy(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), target).expect("a copied file");
        }
    }
}

/// A button by its name in the protocol ("ok", "left").
fn action(name: &str) -> Action {
    serde_json::from_value(serde_json::Value::String(name.into())).unwrap_or_else(|_| panic!("no button {name}"))
}

/// The samples of a mono 16-bit WAV, and its rate.
fn mono(path: &Path) -> (Vec<f32>, u32) {
    let bytes = std::fs::read(path).expect("the song");
    let rate = u32::from_le_bytes(bytes[24..28].try_into().expect("a WAV header"));
    let data = bytes.windows(4).position(|w| w == b"data").expect("a data part") + 8;
    let samples = bytes[data..].as_chunks::<2>().0.iter().map(|b| f32::from(i16::from_le_bytes(*b)) / 32768.0);
    (samples.collect(), rate)
}

fn save(shot: &SharedPixelBuffer<slint::Rgba8Pixel>, to: &Path) {
    let file = std::fs::File::create(to).expect("the picture file");
    let mut enc = png::Encoder::new(std::io::BufWriter::new(file), shot.width(), shot.height());
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header().and_then(|mut w| w.write_image_data(shot.as_bytes())).expect("the picture is written");
}

struct Film {
    app: AppRc,
    daemon: Rc<RefCell<OfflineLink>>,
    /// Frames drawn, and frames left open for other recordings.
    drawn: u64,
    gaps: u64,
    beat: f64,
    heard: String,
    levels: Vec<Levels>,
    listening: bool,
    song: Option<protocol::NowPlaying>,
    video: protocol::NowPlaying,
    /// The frame a video began on, while it is what plays.
    video_from: Option<u64>,
    out: Out,
}

enum Out {
    Film(std::process::ChildStdin),
    Pictures(PathBuf, u32),
}

impl Film {
    fn say(&self, message: DaemonMessage) {
        self.app.borrow_mut().receive(message);
    }

    fn at(&self) -> u64 {
        self.drawn + self.gaps
    }

    /// What a film can't leave to the real clock.
    fn set_the_scene(&self) {
        let at_ms = SONG_STARTS_MS + self.at() as f64 * 1000.0 / 60.0;
        let a = self.app.borrow();
        let home = a.ui().global::<HomeData>();
        home.set_time("8:30".into());
        home.set_period("PM".into());
        home.set_date_short("Wed, Dec 16".into());
        a.ui().global::<BlueBarState>().set_long_date("Wednesday, December 16".into());
        let at_ms = self.video_from.map_or(at_ms, |from| VIDEO_MS + (self.at() - from) as f64 * 1000.0 / 60.0);
        if self.song.is_some() {
            let p = a.ui().global::<NowPlaying>();
            p.set_position_ms(at_ms as i32);
            p.set_since_ms(0);
        }
    }

    fn show(&mut self, beats: f64) {
        self.beat += beats;
        // Never off the beat: each step ends on the frame nearest to it.
        let end = (self.beat * BEAT).round() as u64;
        while self.at() < end {
            if self.listening
                && let Some(l) = self.levels.get(self.at() as usize)
            {
                self.say(levels_message(l));
            }
            // 60 frames a second: 17, 17 and 16 ms.
            let step = if self.drawn % 3 == 2 { 16 } else { 17 };
            i_slint_backend_testing::mock_elapsed_time(Duration::from_millis(step));
            slint::platform::update_timers_and_animations();
            self.app.borrow_mut().pump();
            self.app.borrow_mut().refresh_focus(false);
            self.set_the_scene();
            self.drawn += 1;
            let last = self.at() >= end;
            let shot = || self.app.borrow().ui().window().take_snapshot().expect("a frame");
            match &mut self.out {
                Out::Film(pipe) => pipe.write_all(shot().as_bytes()).expect("ffmpeg takes the frame"),
                Out::Pictures(dir, n) if last => {
                    save(&shot(), &dir.join(format!("{n:03}-{:.1}.png", self.beat)));
                    *n += 1;
                }
                Out::Pictures(..) => {}
            }
        }
    }

    fn note(&mut self, what: &str) {
        self.heard += &format!("{} {what}\n", self.at());
    }

    fn press(&mut self, name: &str) {
        let pressed = action(name);
        let home = self.app.borrow().home_screen().to_string();
        self.app.borrow_mut().action(pressed);
        if let Some(sound) = tenfoot_ui::sounds::Sound::of(pressed) {
            self.note(&format!("sound {home} {sound:?}"));
        }
    }

    fn step(&mut self, what: &str, rest: &[&str]) {
        let arg = |i: usize| *rest.get(i).unwrap_or(&"");
        match what {
            "wait" => {}
            "press" => self.press(arg(0)),
            "shell" => {
                self.note(&format!("look {}", arg(0)));
                let mut a = self.app.borrow_mut();
                a.set_display(common::display(false, 1.0));
                a.set_home(arg(0));
                drop(a);
                self.app.borrow_mut().action(Action::Home);
            }
            "colours" => {
                let shell = self.app.borrow().home_screen().to_string();
                let skin = (arg(0) != "own").then(|| {
                    Box::new(launcher_core::theme::presets::preset_skin(&shell, arg(0)).expect("a set of colours"))
                });
                self.say(DaemonMessage::Skin { shell, skin, safe: false });
            }
            "option" => {
                let options: BTreeMap<_, _> = [(arg(1).to_string(), arg(2).to_string())].into();
                let shell = arg(0).to_string();
                self.daemon.borrow_mut().send(&UiMessage::ShellSettings { shell, options });
            }
            "open" => self.app.borrow_mut().open(arg(0), arg(1)),
            "focus" => {
                self.app.borrow_mut().focus(arg(0));
                assert_eq!(self.app.borrow().focused().as_deref(), Some(arg(0)), "at beat {}", self.beat);
            }
            "style" => {
                let style = match arg(0) {
                    "soft" => tenfoot_ui::FocusStyle::Soft,
                    "accent" => tenfoot_ui::FocusStyle::Accent,
                    "bold" => tenfoot_ui::FocusStyle::Bold,
                    _ => tenfoot_ui::FocusStyle::Lift,
                };
                self.app.borrow().ui().global::<tenfoot_ui::Tokens>().set_focus_style(style);
            }
            "song" => {
                self.video_from = (arg(0) == "video").then(|| self.at());
                let session = match arg(0) {
                    "on" => self.song.clone(),
                    "video" => Some(self.video.clone()),
                    _ => None,
                };
                self.say(DaemonMessage::NowPlaying { session });
            }
            // One letter each time on the keyboard that is open; "done" ends it.
            "type" => {
                let key = |act: KeyAct| {
                    self.app.borrow().keyboard().keys().into_iter().find(|k| k.act == act).expect("a key").id
                };
                match arg(0) {
                    "clear" | "done" => {
                        let key = key(if arg(0) == "clear" { KeyAct::Clear } else { KeyAct::Done });
                        self.app.borrow_mut().click(&key);
                    }
                    letter => {
                        let (letter, act) = match letter {
                            "space" => (" ", KeyAct::Space),
                            _ => {
                                let small = letter.to_lowercase().chars().next().expect("a letter");
                                (letter, KeyAct::Char(small))
                            }
                        };
                        // The highlight goes along, as with a remote.
                        let key = key(act);
                        self.app.borrow_mut().focus(&key);
                        assert!(self.app.borrow_mut().key(&KeyPress::text(letter)), "{letter} is typed");
                    }
                }
            }
            "levels" => {
                self.listening = arg(0) == "on";
                set_frame_ms(self.app.borrow().ui(), if self.listening { 16 } else { 0 });
            }
            "running" => self.say(DaemonMessage::Running {
                app_ids: rest.iter().map(|s| s.to_string()).collect(),
                background: vec![],
            }),
            // An app is in front for that long; then it is Home again.
            "gap" => {
                let beats: f64 = arg(0).parse().expect("beats");
                let app_ids = vec![arg(1).to_string()];
                self.say(DaemonMessage::State { state: SessionState::App { app_ids } });
                let frames = ((self.beat + beats) * BEAT).round() as u64 - self.at();
                self.note(&format!("gap {frames} {}", arg(1)));
                self.gaps += frames;
                self.beat += beats;
                self.daemon.borrow_mut().send(&UiMessage::Home);
                self.app.borrow_mut().pump();
            }
            "mark" => self.note(&format!("mark {}", rest.join(" "))),
            _ => panic!("no step called {what}"),
        }
    }
}

#[test]
#[ignore = "writes a film; see the top of the file"]
fn film() {
    let var = |name: &str| std::env::var_os(name).map(PathBuf::from);
    let (Some(script), Some(apps)) = (var("TENFOOT_FILM_SCRIPT"), var("TENFOOT_README_CONFIG")) else { return };
    common::init();
    let root = std::env::temp_dir().join(format!("tenfoot-film-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    copy(&apps, &root);

    let inbox: Inbox = Rc::new(RefCell::new(VecDeque::new()));
    let daemon = Rc::new(RefCell::new(OfflineLink::new(inbox.clone(), 1.0, false, false)));
    let ui = AppWindow::new().expect("the window");
    ui.window().set_size(slint::PhysicalSize::new(common::SIZE.0, common::SIZE.1));
    ui.show().expect("shown");
    let options = Options {
        config_dir: Some(root.clone()),
        weather_get: Some(|_| Err("the film asks nobody".into())),
        ..Options::default()
    };
    let app = App::new(ui, options, Box::new(Daemon(daemon.clone(), inbox.clone(), ConfigPaths::new(&root))), inbox);
    app.borrow_mut().start();
    common::settle();
    app.borrow_mut().pump();

    let mut encoder = None;
    let film = var("TENFOOT_FILM");
    let out = if let Some(dir) = var("TENFOOT_FILM_PREVIEW") {
        std::fs::create_dir_all(&dir).expect("the pictures folder");
        Out::Pictures(dir, 0)
    } else {
        let mut ffmpeg = std::process::Command::new(var("TENFOOT_FFMPEG").expect("TENFOOT_FFMPEG"))
            .args(["-y", "-loglevel", "error", "-f", "rawvideo", "-pix_fmt", "rgba", "-r", "60", "-s"])
            .arg(format!("{}x{}", common::SIZE.0, common::SIZE.1))
            .args(["-i", "-", "-c:v", "libx264", "-preset", "veryfast", "-crf", "14", "-pix_fmt", "yuv420p"])
            .arg(film.as_ref().expect("TENFOOT_FILM"))
            .stdin(std::process::Stdio::piped())
            .spawn()
            .expect("ffmpeg starts");
        let pipe = ffmpeg.stdin.take().expect("its input");
        encoder = Some(ffmpeg);
        Out::Film(pipe)
    };
    let levels = var("TENFOOT_FILM_SONG").map_or_else(Vec::new, |song| {
        let (samples, rate) = mono(&song);
        levels::levels_of(&samples, rate, 60)
    });
    let cover = ConfigPaths::new(&root).now_playing_dir();
    let song = protocol::NowPlaying {
        source: Some("Spotify.exe".into()),
        title: Some("Dreamer".into()),
        artist: Some("Alan Walker".into()),
        playing: true,
        can_play_pause: true,
        can_next: true,
        can_previous: true,
        can_stop: true,
        can_seek: true,
        position_ms: Some(0),
        duration_ms: Some(155_000),
        art: Some(cover.join("art-1.jpg").display().to_string()),
        ..protocol::NowPlaying::default()
    };
    let video = protocol::NowPlaying {
        source: Some("VacuumTube".into()),
        title: Some("Big Buck Bunny".into()),
        artist: Some("Blender".into()),
        duration_ms: Some(634_000),
        art: Some(cover.join("art-3.jpg").display().to_string()),
        ..song.clone()
    };
    daemon.borrow_mut().send(&UiMessage::UiSettings {
        on_screen_keyboard: None,
        home_widgets: None,
        code_asks: None,
        show_now_playing: Some(true),
        ui_sounds: Some(true),
    });
    let mut film_ = Film {
        app,
        daemon,
        drawn: 0,
        gaps: 0,
        beat: 0.0,
        heard: String::new(),
        levels,
        listening: false,
        song: Some(song),
        video,
        video_from: None,
        out,
    };
    let text = std::fs::read_to_string(&script).expect("the scenes");
    for (n, line) in text.lines().enumerate() {
        let line = line.split('#').next().unwrap_or_default();
        let mut words = line.split_whitespace();
        let Some(beats) = words.next() else { continue };
        let beats: f64 = beats.parse().unwrap_or_else(|_| panic!("line {}: beats first", n + 1));
        let what = words.next().unwrap_or("wait");
        let rest: Vec<&str> = words.collect();
        film_.step(what, &rest);
        film_.show(beats);
        println!("{:6.1} {line} -> {}", film_.beat, film_.app.borrow().focused().unwrap_or_default());
    }
    let heard = std::mem::take(&mut film_.heard);
    drop(film_);
    if let Some(mut encoder) = encoder {
        assert!(encoder.wait().expect("ffmpeg ends").success());
    }
    if let Some(film) = film {
        std::fs::write(film.with_extension("txt"), heard).expect("the list of sounds");
    }
    let _ = std::fs::remove_dir_all(&root);
}
