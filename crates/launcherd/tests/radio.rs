//! Radio in the run loop, on fakes: no network, no mpv, no real sound.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, channel};

use launcher_core::apps::{AppEntry, FullscreenMode, Launch};
use launcher_core::config::ConfigPaths;
use launcher_core::protocol::{
    CtlRequest, DaemonMessage, NetworkStatus, NowPlaying, PROTOCOL_VERSION, RadioReply, RadioRequest, Station,
    UiMessage,
};
use launcherd::ipc::{Incoming, JobDone};
use launcherd::platform::WindowSystem;
use launcherd::platform::fake::radio::{FakeHiddenProcess, FakeRadioNetwork, FakeSounds};
use launcherd::platform::fake::windows::FakeDesktop;
use launcherd::player::{MPV, Player};
use launcherd::radio::{self, Directory, Favourites, RadioEvent};
use launcherd::state::State;
use launcherd::supervisor::{Daemon, NoSession, Options, Services, UiCommand};

struct Rig {
    d: Daemon<FakeDesktop>,
    out: Receiver<DaemonMessage>,
    /// What the jobs said, when they run on threads (`Rig::threaded`).
    jobs: Receiver<Incoming>,
    net: Arc<FakeRadioNetwork>,
    mpv: Arc<FakeHiddenProcess>,
    sounds: Arc<FakeSounds>,
    paths: ConfigPaths,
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

    /// Jobs run on threads, so a test can let something happen meanwhile.
    fn threaded(name: &str) -> Rig {
        Rig::build(name, true, true)
    }

    fn build(name: &str, threaded: bool, has_mpv: bool) -> Rig {
        let root = std::env::temp_dir().join(format!("tenfoot-radio-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let paths = ConfigPaths::new(&root);
        let game = AppEntry {
            schema: 1,
            id: "game".into(),
            name: "Game".into(),
            launch: Launch::Program { command: "game.exe".into(), args: vec![], working_dir: None },
            icon: Default::default(),
            tile: Default::default(),
            fullscreen: FullscreenMode::Auto,
            keep_open: false,
            start_hidden: false,
        };
        paths.save_app(&game).unwrap();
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
        let (net, mpv, sounds) =
            (Arc::<FakeRadioNetwork>::default(), Arc::<FakeHiddenProcess>::default(), Arc::<FakeSounds>::default());
        let mut d = Daemon::new(FakeDesktop::new(), opts, tx, Box::new(NoSession), 0);
        d.set_services(Services {
            jobs: threaded.then_some(jobs_tx),
            radio: Arc::new(Directory::new(Box::new(net.clone()))),
            player: Player::new(mpv.clone(), Arc::new(move || has_mpv.then(|| PathBuf::from(MPV))), false),
            sounds: sounds.clone(),
            ..Services::default()
        });
        let mut rig = Rig { d, out, jobs, net, mpv, sounds, paths };
        rig.ready();
        assert_eq!(*rig.d.state(), State::Home);
        rig.said();
        rig
    }

    fn ready(&mut self) {
        self.d.handle(Incoming::Ui(UiMessage::Ready { protocol: PROTOCOL_VERSION, shell: "living-room".into() }), 0);
    }

    fn ask(&mut self, request: RadioRequest) -> Vec<RadioReply> {
        self.d.handle(Incoming::Ui(UiMessage::Radio(request)), 0);
        self.said()
    }

    fn play(&mut self, uuid: &str) -> Vec<RadioReply> {
        self.ask(RadioRequest::Play { station_uuid: uuid.into() })
    }

    fn event(&mut self, event: RadioEvent) -> Vec<RadioReply> {
        self.d.handle(Incoming::JobDone(JobDone { radio: Some(event), ..JobDone::default() }), 0);
        self.said()
    }

    fn message(&mut self, message: DaemonMessage) -> Vec<DaemonMessage> {
        self.d.handle(Incoming::JobDone(JobDone { messages: vec![message], ..JobDone::default() }), 0);
        self.out.try_iter().collect()
    }

    /// The next job's answer, handled.
    fn next_job(&mut self) -> Vec<RadioReply> {
        let job = self.jobs.recv_timeout(std::time::Duration::from_secs(10)).expect("a job's answer");
        self.d.handle(job, 0);
        self.said()
    }

    fn tick(&mut self) -> Vec<RadioReply> {
        self.d.tick(500);
        self.said()
    }

    fn said(&mut self) -> Vec<RadioReply> {
        let replies = self.out.try_iter().filter_map(|m| match m {
            DaemonMessage::Radio { reply } => Some(reply),
            _ => None,
        });
        replies.collect()
    }

    fn launch_game(&mut self) {
        self.d.handle(Incoming::Ui(UiMessage::Launch { app_id: "game".into() }), 0);
    }
}

fn search() -> RadioRequest {
    RadioRequest::Search { query: None, country: None, tag: None }
}

fn stopped() -> RadioReply {
    RadioReply::State { station: None, playing: false }
}

fn failed(message: &str) -> RadioReply {
    RadioReply::Failed { message: message.into() }
}

fn playing(replies: &[RadioReply]) -> &Station {
    match replies {
        [RadioReply::State { station: Some(station), playing: true }] => station,
        other => panic!("not playing: {other:?}"),
    }
}

#[test]
fn a_station_plays_pauses_the_others_is_counted_and_stops() {
    let mut r = Rig::new("plays");
    r.sounds.set(&["Spotify.exe"]);
    let found = r.ask(RadioRequest::Search { query: Some("jazz".into()), country: None, tag: None });
    assert!(matches!(&found[..], [RadioReply::Results { stations }] if stations.len() == 2));
    assert_eq!(r.sounds.pauses(), 0, "a search pauses nothing");
    let said = r.play("aaaa-1");
    assert_eq!(playing(&said).name, "Jazz One");
    assert_eq!(r.sounds.pauses(), 1);
    let args = &r.mpv.starts()[0];
    assert_eq!(args[args.len() - 2..], ["--", "https://one.example/live.mp3"]);
    let asked = r.net.asked();
    assert!(asked.last().unwrap().ends_with("/json/url/aaaa-1"), "counted");
    assert!(!asked.iter().any(|a| a.contains("byuuid")), "a station on the screen needs no lookup");
    assert_eq!(r.tick(), []);
    assert!(r.mpv.running());
    assert_eq!(r.ask(RadioRequest::Stop), [stopped()]);
    assert!(!r.mpv.running());
    assert_eq!(r.ask(RadioRequest::Stop), [stopped()], "stopping nothing is answered too");
}

#[test]
fn the_players_mpv_is_not_an_app() {
    let mut r = Rig::new("not-an-app");
    r.play("aaaa-1");
    let (reply, status) = channel();
    r.d.handle(Incoming::ctl(CtlRequest::Status, reply), 0);
    assert!(status.recv().unwrap().status.unwrap().running.is_empty());
    assert!(r.d.desktop().windows().iter().all(|w| w.process != MPV));
    assert_eq!(*r.d.state(), State::Home);
}

#[test]
fn an_app_that_starts_stops_the_radio() {
    let mut r = Rig::new("app");
    r.play("aaaa-1");
    r.launch_game();
    assert_eq!(r.said(), [stopped()]);
    assert!(!r.mpv.running());
}

/// The app was opened while the station was looked up: no radio over it, and
/// the app's own sound is not paused.
#[test]
fn a_station_still_looked_up_does_not_start_over_an_app() {
    let mut r = Rig::threaded("late");
    assert_eq!(r.play("aaaa-1"), []);
    r.launch_game();
    assert_eq!(r.said(), [stopped()]);
    assert_eq!(r.next_job(), []);
    assert!(r.mpv.starts().is_empty());
}

#[test]
fn only_the_last_search_is_answered() {
    let mut r = Rig::threaded("last-search");
    r.ask(search());
    r.ask(RadioRequest::Search { query: Some("jazz".into()), country: None, tag: None });
    let said: Vec<RadioReply> = [r.next_job(), r.next_job()].concat();
    assert_eq!(said.len(), 1, "{said:?}");
}

#[test]
fn another_programs_sound_stops_the_radio_but_an_old_watch_does_not() {
    let mut r = Rig::new("others");
    r.play("aaaa-1");
    assert_eq!(r.event(RadioEvent::OtherSound { play: 99, source: "chrome".into() }), []);
    assert!(r.mpv.running());
    assert_eq!(r.event(RadioEvent::OtherSound { play: 1, source: "chrome".into() }), [stopped()]);
    assert!(!r.mpv.running());
}

/// The whole way with the real watch thread.
#[test]
fn the_watch_hears_spotify_and_not_our_own_mpv() {
    let mut r = Rig::threaded("watch");
    r.sounds.set(&["Chrome"]);
    r.sounds.stubborn();
    r.play("aaaa-1");
    playing(&r.next_job());
    assert_eq!(r.next_job(), [], "the play was counted");
    r.sounds.set(&["Chrome", MPV]);
    std::thread::sleep(radio::LOOK * 2);
    assert!(r.jobs.try_recv().is_err(), "Chrome played before, mpv is ours");
    r.sounds.set(&["Chrome", MPV, "Spotify.exe"]);
    assert_eq!(r.next_job(), [stopped()]);
}

#[test]
fn a_station_that_does_not_answer_is_said_in_plain_words() {
    let mut r = Rig::new("ended");
    r.play("aaaa-1");
    r.mpv.end(2);
    assert_eq!(r.tick(), [stopped(), failed(&radio::not_answering("Jazz One"))]);
    assert_eq!(r.tick(), [], "said once");
    // Stopped from the now-playing card: mpv ends with 0, nothing to explain.
    r.play("aaaa-1");
    r.mpv.end(0);
    assert_eq!(r.tick(), [stopped()]);
    // Without internet that is the reason.
    r.play("aaaa-1");
    r.message(DaemonMessage::Network { status: NetworkStatus { internet: false, ..NetworkStatus::default() } });
    r.mpv.end(0);
    assert_eq!(r.tick(), [stopped(), failed(radio::NO_INTERNET)]);
}

#[test]
fn missing_things_are_failures_and_leave_what_plays_alone() {
    let mut r = Rig::build("no-mpv", false, false);
    assert_eq!(r.play("aaaa-1"), [failed(radio::NO_MPV)]);
    assert_eq!(r.sounds.pauses(), 0);

    let mut r = Rig::new("missing");
    r.play("aaaa-1");
    assert_eq!(r.play("gone-9"), [failed(radio::NO_STATION)]);
    r.net.down("radio-browser.info");
    assert_eq!(r.play("bbbb-1"), [failed(radio::NO_DIRECTORY)]);
    assert_eq!(
        r.ask(RadioRequest::Search { query: Some("x".into()), country: None, tag: None }),
        [failed(radio::NO_DIRECTORY)]
    );
    assert!(r.mpv.running(), "the first station still plays");
    r.net.all_up();
    r.mpv.refuse();
    let said = r.play("bbbb-1");
    assert!(matches!(&said[..], [a, RadioReply::Failed { .. }] if *a == stopped()), "{said:?}");
}

#[test]
fn favourites_are_saved_marked_and_shown_without_the_list() {
    let mut r = Rig::new("favourites");
    r.ask(search());
    r.play("bbbb-1");
    let said = r.ask(RadioRequest::Favourite { station_uuid: "bbbb-1".into(), on: true });
    assert!(playing(&said).favourite);
    assert_eq!(Favourites::load(&r.paths).unwrap().favourites.len(), 1);
    r.net.down("radio-browser.info");
    let said = r.ask(search());
    assert!(
        matches!(&said[..], [RadioReply::Results { stations }, RadioReply::Failed { .. }]
            if stations.len() == 1 && stations[0].favourite),
        "{said:?}"
    );
    r.net.all_up();
    let said = r.ask(search());
    assert!(
        matches!(&said[..], [RadioReply::Results { stations }]
            if stations.len() == 2 && stations[0].name == "Only a playlist" && !stations[1].favourite),
        "favourites first: {said:?}"
    );
    let said = r.ask(RadioRequest::Favourite { station_uuid: "bbbb-1".into(), on: false });
    assert!(!playing(&said).favourite);
    assert!(Favourites::load(&r.paths).unwrap().favourites.is_empty());
    // A station only the directory knows.
    r.ask(RadioRequest::Stop);
    let mut r2 = Rig::new("favourites-lookup");
    assert_eq!(r2.ask(RadioRequest::Favourite { station_uuid: "aaaa-1".into(), on: true }), [stopped()]);
    assert_eq!(Favourites::load(&r2.paths).unwrap().favourites[0].name, "Jazz One");
    // A broken file is left as it is.
    std::fs::write(r2.paths.radio_file(), "{ broken").unwrap();
    let said = r2.ask(RadioRequest::Favourite { station_uuid: "aaaa-1".into(), on: true });
    assert!(matches!(&said[..], [RadioReply::Failed { .. }]), "{said:?}");
    assert_eq!(std::fs::read_to_string(r2.paths.radio_file()).unwrap(), "{ broken");
}

/// A favourite plays at once from its saved address; a moved station's new
/// address is saved for the next time. An address edited by hand into
/// something else never reaches mpv.
#[test]
fn a_saved_favourite_is_checked_before_mpv_and_kept_up_to_date() {
    let mut r = Rig::new("saved");
    let station = |uuid: &str, url: &str| Station {
        station_uuid: uuid.into(),
        name: "Saved".into(),
        url_resolved: url.into(),
        favicon: String::new(),
        country: String::new(),
        tags: String::new(),
        favourite: true,
    };
    let mut f = Favourites::default();
    f.add(station("aaaa-1", "http://old.example/live"));
    f.add(station("eeee-1", "--script=C:/evil.lua"));
    f.save(&r.paths).unwrap();
    assert_eq!(playing(&r.play("aaaa-1")).url_resolved, "http://old.example/live");
    assert_eq!(Favourites::load(&r.paths).unwrap().get("aaaa-1").unwrap().url_resolved, "https://one.example/live.mp3");
    assert_eq!(r.play("eeee-1"), [failed(radio::BAD_ADDRESS)]);
    assert_eq!(r.mpv.starts().len(), 1);
}

#[test]
fn a_new_screen_hears_the_station_and_the_daemons_end_ends_mpv() {
    let mut r = Rig::new("ready");
    r.ready();
    assert_eq!(r.said(), [], "nothing plays, nothing said");
    r.play("aaaa-1");
    r.ready();
    assert_eq!(playing(&r.said()).name, "Jazz One");
    let session = |title: &str| {
        Some(NowPlaying { source: Some(MPV.into()), title: Some(title.into()), playing: true, ..NowPlaying::default() })
    };
    let card = r.message(DaemonMessage::NowPlaying { session: session("live.mp3") });
    assert_eq!(card, [DaemonMessage::NowPlaying { session: session("Jazz One") }]);
    r.d.shutdown();
    assert!(!r.mpv.running());
}
