//! Files in the run loop, on fakes: a made-up folder in the temp folder, no
//! mpv, no window, no real sound.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, channel};

use launcher_core::config::ConfigPaths;
use launcher_core::files::{FilesMemory, NOT_HERE, NOT_LOCAL, NOT_MEDIA, PLAYLIST};
use launcher_core::icons::requests::{BrowseWant, EntryKind, IconsReply, IconsRequest};
use launcher_core::protocol::{
    Action, DaemonMessage, FilesReply, FilesRequest, PROTOCOL_VERSION, RadioReply, RadioRequest, SessionState,
    UiMessage, VIDEO_APP,
};
use launcherd::ipc::{Incoming, JobDone};
use launcherd::platform::fake::radio::{FakeHiddenProcess, FakeRadioNetwork, FakeSounds};
use launcherd::platform::fake::windows::FakeDesktop;
use launcherd::player::{MPV, Player};
use launcherd::radio::{Directory, RadioEvent};
use launcherd::state::{CLOSE_GRACE, State};
use launcherd::supervisor::{Daemon, NoSession, Options, Services, UiCommand};

struct Rig {
    d: Daemon<FakeDesktop>,
    out: Receiver<DaemonMessage>,
    jobs: Receiver<Incoming>,
    mpv: Arc<FakeHiddenProcess>,
    sounds: Arc<FakeSounds>,
    paths: ConfigPaths,
    media: PathBuf,
}

impl Drop for Rig {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.paths.root);
    }
}

impl Rig {
    fn new(name: &str) -> Rig {
        Rig::build(name, false, true)
    }

    fn build(name: &str, threaded: bool, has_mpv: bool) -> Rig {
        let root = std::env::temp_dir().join(format!("tenfoot-files-loop-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let media = root.join("stick");
        std::fs::create_dir_all(media.join("Trip")).unwrap();
        for (file, bytes) in [
            ("--fs film.mkv", "film"),
            ("song.mp3", "ID3"),
            ("other.flac", "fLaC"),
            ("list.mp4", "#EXTM3U\nhttp://a.example/x"),
            ("run.exe", "MZ"),
        ] {
            std::fs::write(media.join(file), bytes).unwrap();
        }
        let blue = [90, 140, 200, 255].repeat(640 * 360);
        launcher_core::icons::RgbaImage::from_raw(640, 360, blue).unwrap().save(media.join("beach.png")).unwrap();
        let paths = ConfigPaths::new(&root);
        // The program is started by the daemon itself, so it must be there.
        let program = root.join(MPV);
        std::fs::write(&program, "").unwrap();
        let opts = Options {
            paths: paths.clone(),
            profiles_root: root.join("profiles"),
            ui: UiCommand { program: "tenfoot.exe".into(), args: vec![] },
            browsers: HashMap::new(),
            too_old: vec![],
            echo_log: false,
        };
        let (tx, out) = channel();
        let (jobs_tx, jobs) = channel();
        let (mpv, sounds) = (Arc::<FakeHiddenProcess>::default(), Arc::<FakeSounds>::default());
        let mut d = Daemon::new(FakeDesktop::new(), opts, tx, Box::new(NoSession), 0);
        d.set_services(Services {
            jobs: threaded.then_some(jobs_tx),
            radio: Arc::new(Directory::new(Box::new(Arc::<FakeRadioNetwork>::default()))),
            player: Player::new(mpv.clone(), Arc::new(move || has_mpv.then(|| program.clone())), true),
            sounds: sounds.clone(),
            ..Services::default()
        });
        let mut rig = Rig { d, out, jobs, mpv, sounds, paths, media };
        rig.ui(UiMessage::Ready { protocol: PROTOCOL_VERSION, shell: "living-room".into() });
        assert_eq!(*rig.d.state(), State::Home);
        rig
    }

    fn ui(&mut self, message: UiMessage) -> Vec<DaemonMessage> {
        self.d.handle(Incoming::Ui(message), 0);
        self.out.try_iter().collect()
    }

    fn ask(&mut self, request: FilesRequest) -> Vec<FilesReply> {
        files(&self.ui(UiMessage::Files(request)))
    }

    fn path(&self, name: &str) -> String {
        self.media.join(name).to_string_lossy().into_owned()
    }

    fn open(&mut self, name: &str) -> Vec<FilesReply> {
        let path = self.path(name);
        self.ask(FilesRequest::Open { path })
    }

    fn browse(&mut self, path: Option<String>, want: BrowseWant) -> Vec<IconsReply> {
        let said = self.ui(UiMessage::Icons { request: IconsRequest::Browse { path, want } });
        icons(said)
    }
}

fn files(said: &[DaemonMessage]) -> Vec<FilesReply> {
    said.iter()
        .filter_map(|m| if let DaemonMessage::Files { reply } = m { Some(reply.clone()) } else { None })
        .collect()
}

fn icons(said: Vec<DaemonMessage>) -> Vec<IconsReply> {
    said.into_iter().filter_map(|m| if let DaemonMessage::Icons { reply } = m { Some(reply) } else { None }).collect()
}

fn radio_states(said: &[DaemonMessage]) -> Vec<bool> {
    let playing = |m: &DaemonMessage| match m {
        DaemonMessage::Radio { reply: RadioReply::State { playing, .. } } => Some(*playing),
        _ => None,
    };
    said.iter().filter_map(playing).collect()
}

fn playing(path: Option<String>) -> FilesReply {
    FilesReply::Playing { path }
}

// ----- refused ---------------------------------------------------------------------

#[test]
fn nothing_but_a_local_media_file_reaches_a_player() {
    let mut r = Rig::new("refused");
    let cases = [
        ("https://a.example/film.mp4".to_string(), NOT_LOCAL),
        ("file:///C:/film.mp4".into(), NOT_LOCAL),
        (r"\\server\share\film.mp4".into(), NOT_LOCAL),
        (r"\\?\C:\film.mp4".into(), NOT_LOCAL),
        (r"\\.\C:\film.mp4".into(), NOT_LOCAL),
        (r"C:\NUL.mp4".into(), NOT_LOCAL),
        ("film.mp4".into(), NOT_LOCAL),
        ("--script=evil.mp4".into(), NOT_LOCAL),
        (r.path("run.exe"), NOT_MEDIA),
        (r.path("list.m3u"), NOT_MEDIA),
        (r.path("Trip"), NOT_MEDIA),
        (r.path("list.mp4"), PLAYLIST),
    ];
    for (path, why) in cases {
        let said = r.ask(FilesRequest::Open { path: path.clone() });
        assert_eq!(said, [FilesReply::Failed { path, message: why.into() }]);
    }
    let gone = r.open("gone.mp4");
    assert!(matches!(&gone[..], [FilesReply::Failed { message, .. }] if message.contains("not there any more")));
    assert!(matches!(&r.open("beach.png")[..], [FilesReply::Failed { .. }]), "a picture is not played");
    assert!(r.mpv.starts().is_empty());
    assert!(r.d.desktop().spawned.iter().all(|s| s.app != VIDEO_APP));
    assert_eq!(*r.d.state(), State::Home);
}

#[test]
fn without_mpv_the_screen_says_how_to_get_it() {
    let mut r = Rig::build("no-mpv", false, false);
    for name in ["song.mp3", "--fs film.mkv"] {
        let said = r.open(name);
        let [FilesReply::Failed { message, .. }] = &said[..] else { panic!("{said:?}") };
        assert!(message.contains("mpv") && message.contains("Settings, This computer"), "{message}");
    }
    assert!(r.d.log_lines().any(|l| l.contains("MISSING: mpv") && l.contains("How to fix")));
}

// ----- a video ---------------------------------------------------------------------

#[test]
fn resume_rechecks_a_moved_film_before_launch() {
    let mut r = Rig::new("moved-film");
    let path = r.path("--fs film.mkv");
    let new = r.path("moved.mkv");
    std::fs::rename(&path, &new).unwrap();
    let count = r.d.desktop().spawned.len();
    let said = r.ui(UiMessage::ResumeFilm { path: path.clone(), seconds: 2530 });
    assert!(matches!(&files(&said)[..], [FilesReply::Failed { path: failed, .. }] if failed == &path));
    assert_eq!(r.d.desktop().spawned.len(), count);
    assert_eq!(*r.d.state(), State::Home);
    assert!(
        r.ui(UiMessage::FilmPosition { path: new.clone() })
            .contains(&DaemonMessage::FilmPosition { path: new.clone(), seconds: 0 })
    );
    r.open("moved.mkv");
    let video = r.d.desktop().spawned.last().unwrap();
    assert_eq!(video.app, VIDEO_APP);
    assert!(!video.args.iter().any(|arg| arg.starts_with("--start=")));
}

#[test]
fn a_video_is_an_ordinary_app_that_home_closes() {
    let mut r = Rig::new("video");
    r.ui(UiMessage::Radio(RadioRequest::Play { station_uuid: "aaaa-1".into() }));
    assert!(r.mpv.running());
    let path = r.path("--fs film.mkv");
    let said = r.ui(UiMessage::Files(FilesRequest::Open { path: path.clone() }));
    assert_eq!(radio_states(&said), [false], "the radio makes way");
    assert!(!r.mpv.running());
    let launching = DaemonMessage::State { state: SessionState::Launching { app_id: VIDEO_APP.into() } };
    assert!(said.contains(&launching), "{said:?}");
    let spawned = r.d.desktop().spawned.last().unwrap().clone();
    assert_eq!(spawned.app, VIDEO_APP);
    assert_eq!(spawned.args[spawned.args.len() - 2..], ["--".to_string(), path]);
    assert!(spawned.args.iter().any(|a| a == "--no-config"));
    assert!(spawned.args.iter().any(|a| a == "--ao=null"), "the test player is silent");
    let keys = spawned.args.iter().find_map(|a| a.strip_prefix("--input-conf=")).expect("the remote's keys");
    assert!(std::fs::read_to_string(keys).unwrap().contains("ESC quit"));

    r.d.desktop_mut().open_sized(70, spawned.pid, MPV, 1920, 1080);
    r.d.tick(500);
    assert_eq!(*r.d.state(), State::App { apps: vec![VIDEO_APP.into()] });
    // Another file waits for this one.
    assert!(matches!(&r.open("--fs film.mkv")[..], [FilesReply::Failed { .. }]));

    r.d.handle(Incoming::Input(Action::Home), 1_000);
    r.d.tick(1_000 + CLOSE_GRACE + 500);
    r.d.desktop_mut().end_tree(VIDEO_APP, 0);
    r.d.tick(1_000 + CLOSE_GRACE + 1_000);
    assert_eq!(*r.d.state(), State::Home);
    assert!(r.paths.load_launches().unwrap().count(VIDEO_APP) == 0, "a video is not a tile: not counted");
    assert_eq!(FilesMemory::load(&r.paths).last_folder.as_deref(), Some(r.media.as_path()));
}

#[test]
fn a_video_that_ends_by_itself_goes_home() {
    let mut r = Rig::new("video-ends");
    r.open("--fs film.mkv");
    let pid = r.d.desktop().spawned.last().unwrap().pid;
    r.d.desktop_mut().open_sized(70, pid, MPV, 1920, 1080);
    r.d.tick(500);
    r.d.desktop_mut().end_process(VIDEO_APP, pid);
    r.d.tick(1_000);
    r.d.tick(1_500);
    assert_eq!(*r.d.state(), State::Home);
}

// ----- one sound at a time ------------------------------------------------------------

#[test]
fn a_song_stops_the_radio_and_a_station_stops_the_song() {
    let mut r = Rig::new("one-sound");
    r.sounds.set(&["Spotify.exe"]);
    r.ui(UiMessage::Radio(RadioRequest::Play { station_uuid: "aaaa-1".into() }));
    let song = r.path("song.mp3");
    let said = r.ui(UiMessage::Files(FilesRequest::Open { path: song.clone() }));
    assert_eq!(radio_states(&said), [false]);
    assert_eq!(files(&said), [playing(Some(song.clone()))]);
    let starts = r.mpv.starts();
    assert_eq!(starts.len(), 2, "one player, started again");
    assert_eq!(starts[1][starts[1].len() - 2..], ["--".to_string(), song.clone()]);
    assert_eq!(r.sounds.pauses(), 2, "the other players are asked to pause each time");
    assert_eq!(*r.d.state(), State::Home, "music is not an app");

    let said = r.ui(UiMessage::Radio(RadioRequest::Play { station_uuid: "aaaa-1".into() }));
    assert_eq!(files(&said), [playing(None)]);
    assert_eq!(radio_states(&said), [true]);

    r.open("song.mp3");
    let other = r.path("other.flac");
    assert_eq!(r.open("other.flac"), [playing(Some(other))]);
    assert_eq!(r.ask(FilesRequest::Stop), [playing(None)]);
    assert!(!r.mpv.running());
}

#[test]
fn a_video_another_programs_sound_and_the_end_all_stop_the_song() {
    let mut r = Rig::new("song-stops");
    r.open("song.mp3");
    let said = r.ui(UiMessage::Files(FilesRequest::Open { path: r.path("--fs film.mkv") }));
    assert!(files(&said).contains(&playing(None)));
    assert!(!r.mpv.running());

    let mut r = Rig::new("song-stops-2");
    r.open("song.mp3");
    let radio = Some(RadioEvent::OtherSound { play: 1, source: "chrome".into() });
    r.d.handle(Incoming::JobDone(JobDone { radio, ..JobDone::default() }), 0);
    assert_eq!(files(&r.out.try_iter().collect::<Vec<_>>()), [playing(None)]);

    r.open("song.mp3");
    r.mpv.end(0);
    r.d.tick(500);
    assert_eq!(files(&r.out.try_iter().collect::<Vec<_>>()), [playing(None)], "the end of the song");

    r.open("song.mp3");
    r.mpv.end(2);
    r.d.tick(1_000);
    let said = files(&r.out.try_iter().collect::<Vec<_>>());
    assert!(matches!(&said[..], [FilesReply::Playing { path: None }, FilesReply::Failed { .. }]), "{said:?}");
}

/// The video was opened while the song was still being checked: no song over it.
#[test]
fn a_song_still_being_checked_does_not_start_over_a_stop() {
    let mut r = Rig::build("late-song", true, true);
    r.open("song.mp3");
    r.ask(FilesRequest::Stop);
    let job = r.jobs.recv_timeout(std::time::Duration::from_secs(10)).unwrap();
    r.d.handle(job, 0);
    assert!(r.mpv.starts().is_empty());
}

// ----- folders, pictures, the music folder --------------------------------------------------

#[test]
fn folders_come_from_a_job_and_only_the_newest_is_answered() {
    let mut r = Rig::build("browse", true, true);
    let (stick, trip) = (r.media.to_string_lossy().into_owned(), r.path("Trip"));
    assert!(r.browse(Some(stick.clone()), BrowseWant::Media).is_empty(), "nothing on the run loop");
    r.browse(Some(trip.clone()), BrowseWant::Media);
    let mut said = Vec::new();
    for _ in 0..2 {
        let job = r.jobs.recv_timeout(std::time::Duration::from_secs(10)).unwrap();
        r.d.handle(job, 0);
        said.extend(icons(r.out.try_iter().collect()));
    }
    assert!(matches!(&said[..], [IconsReply::Folder { path: Some(p), .. }] if *p == trip), "{said:?}");

    let mut r = Rig::new("browse-2");
    let said = r.browse(Some(r.media.to_string_lossy().into_owned()), BrowseWant::Media);
    let [IconsReply::Folder { entries, .. }] = &said[..] else { panic!("{said:?}") };
    let kinds: Vec<EntryKind> = entries.iter().map(|e| e.kind).collect();
    use EntryKind::{Folder, Music, Picture, Video};
    assert_eq!(kinds, [Folder, Video, Picture, Video, Music, Music]);
    let said = r.browse(Some(r.path("pulled-out")), BrowseWant::Media);
    assert_eq!(said, [IconsReply::Failed { app_id: None, message: NOT_HERE.into() }]);
}

#[test]
fn a_picture_is_made_ready_in_the_cache() {
    let mut r = Rig::new("picture");
    let path = r.path("beach.png");
    let said = r.ask(FilesRequest::Picture { path: path.clone(), width: 320, height: 320 });
    let [FilesReply::Picture { path: about, file }] = &said[..] else { panic!("{said:?}") };
    assert_eq!(*about, path);
    assert!(PathBuf::from(file).starts_with(r.paths.pictures_cache_dir()));
    assert!(std::fs::read(file).unwrap().starts_with(&[0xff, 0xd8, 0xff]), "a JPEG");
    let network = r"\\server\share\a.jpg".to_string();
    let said = r.ask(FilesRequest::Picture { path: network.clone(), width: 320, height: 320 });
    assert_eq!(said, [FilesReply::Failed { path: network, message: NOT_LOCAL.into() }]);
}

#[test]
fn the_music_folder_is_saved_only_when_it_is_a_folder_here() {
    let mut r = Rig::new("music-folder");
    assert_eq!(r.ask(FilesRequest::MusicFolder { path: None }), [FilesReply::Settings { music_folder: None }]);
    let network = r"\\server\music".to_string();
    let said = r.ask(FilesRequest::MusicFolder { path: Some(network.clone()) });
    assert_eq!(said, [FilesReply::Failed { path: network, message: NOT_LOCAL.into() }]);
    let trip = r.path("Trip");
    let said = r.ask(FilesRequest::MusicFolder { path: Some(trip.clone()) });
    assert_eq!(said, [FilesReply::Settings { music_folder: Some(trip.clone()) }]);
    assert_eq!(r.paths.load_config().unwrap().music_folder, Some(PathBuf::from(trip)));
}
