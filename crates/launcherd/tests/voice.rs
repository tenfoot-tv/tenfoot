//! Voice to text on the run loop (slint-rebuild, owner's request), with a fake
//! microphone and a fake recognizer: what is missing is said plainly; the
//! voice button opens the microphone only while someone talks; the recognizer
//! runs as a job and the words reach the UI; the model download reports.
//! Nothing on the test PC is opened and nothing is downloaded.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use launcher_core::apps::{AppEntry, FullscreenMode, Launch};
use launcher_core::config::ConfigPaths;
use launcher_core::protocol::{
    Action, CtlRequest, DaemonMessage, MicrophoneInfo, ModelState, PROTOCOL_VERSION, UiMessage, VoiceRequest,
    VoiceState,
};
use launcherd::ipc::Incoming;
use launcherd::platform::AppProcesses;
use launcherd::platform::fake::windows::FakeDesktop;
use launcherd::state::Millis;
use launcherd::supervisor::{Daemon, NoSession, Options, Services, UI_KEY, UiCommand};
use launcherd::voice::{self, FakeMicrophones, FakeRecognizer, VoiceEvent, test_recording};

struct Rig {
    d: Daemon<FakeDesktop>,
    out: Receiver<DaemonMessage>,
    now: Millis,
    root: PathBuf,
}

impl Drop for Rig {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

impl Rig {
    fn new(name: &str) -> Rig {
        let root = std::env::temp_dir().join(format!("tvl-voice-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let paths = ConfigPaths::new(&root);
        paths
            .save_app(&AppEntry {
                schema: 1,
                id: "kodi".into(),
                name: "Kodi".into(),
                launch: Launch::Program { command: "kodi.exe".into(), args: vec![], working_dir: None },
                icon: Default::default(),
                tile: Default::default(),
                fullscreen: FullscreenMode::Off,
                keep_open: false,
                start_hidden: false,
            })
            .unwrap();
        let opts = Options {
            paths,
            profiles_root: root.join("profiles"),
            ui: UiCommand { program: "tenfoot.exe".into(), args: vec![] },
            browsers: HashMap::new(),
            too_old: Vec::new(),
            echo_log: false,
        };
        let (tx, out) = channel();
        let d = Daemon::new(FakeDesktop::new(), opts, tx, Box::new(NoSession), 0);
        let mut rig = Rig { d, out, now: 0, root };
        let pid = *rig.d.desktop().pids(UI_KEY).iter().next().expect("UI running");
        let monitor = rig.d.desktop().monitor;
        rig.d.desktop_mut().open(1, pid, "tenfoot.exe").rect = monitor;
        rig.d.tick(0);
        rig.ui(UiMessage::Ready { protocol: PROTOCOL_VERSION, shell: "living-room".into() });
        for _ in 0..8 {
            rig.now += 500;
            rig.d.tick(rig.now);
        }
        rig.drain();
        rig
    }

    fn ui(&mut self, m: UiMessage) {
        self.d.handle(Incoming::Ui(m), self.now);
    }

    fn drain(&mut self) -> Vec<DaemonMessage> {
        self.out.try_iter().collect()
    }

    fn paths(&self) -> ConfigPaths {
        ConfigPaths::new(&self.root)
    }
}

fn voice_states(m: &[DaemonMessage]) -> Vec<VoiceState> {
    m.iter()
        .filter_map(|x| match x {
            DaemonMessage::Voice { state } => Some(state.clone()),
            _ => None,
        })
        .collect()
}

fn models(m: &[DaemonMessage]) -> Vec<ModelState> {
    m.iter()
        .filter_map(|x| match x {
            DaemonMessage::VoiceStatus { status } => Some(status.model.clone()),
            _ => None,
        })
        .collect()
}

/// Runs the background events until the UI hears what `until` wants (or 10 s pass).
fn pump(r: &mut Rig, done: &Receiver<Incoming>, until: fn(&VoiceState) -> bool) -> Vec<VoiceState> {
    let mut seen = Vec::new();
    while let Ok(event) = done.recv_timeout(Duration::from_secs(10)) {
        r.d.handle(event, r.now);
        seen.extend(voice_states(&r.drain()));
        if seen.last().is_some_and(until) {
            break;
        }
    }
    seen
}

fn ended(s: &VoiceState) -> bool {
    matches!(s, VoiceState::Heard { .. } | VoiceState::Failed { .. })
}

fn put_fake_model(paths: &ConfigPaths) {
    let model = launcher_core::voice::model_path(paths, &launcher_core::voice::MODEL);
    std::fs::create_dir_all(model.parent().unwrap()).unwrap();
    std::fs::File::create(&model).unwrap().set_len(launcher_core::voice::MODEL.bytes).unwrap();
}

#[test]
fn voice_listens_only_while_someone_talks() {
    let mut r = Rig::new("listen");
    let (jobs, done) = channel();
    let mic = |id: &str, usb| MicrophoneInfo { id: id.into(), name: id.into(), usb };
    let mics = Arc::new(FakeMicrophones {
        mics: vec![mic("Laptop", false), mic("USB receiver", true)],
        default: Some("Laptop".into()),
        recordings: Mutex::new(vec![
            test_recording(48_000, 0.3, 0.8, 1.5),
            test_recording(48_000, 0.2, 0.6, 0.5),
            test_recording(16_000, 7.0, 0.0, 0.0),
        ]),
        ..FakeMicrophones::default()
    });
    let recognizer = Arc::new(FakeRecognizer {
        answers: Mutex::new(vec![Ok("Open Kodi.".into()), Ok(" . ".into())]),
        ..FakeRecognizer::default()
    });

    // No recognizer in this build: said plainly; the microphone stays shut.
    r.d.set_services(Services { microphones: mics.clone(), jobs: Some(jobs.clone()), ..Services::default() });
    r.d.input(Action::Voice, r.now);
    assert_eq!(voice_states(&r.drain()), vec![VoiceState::Failed { message: voice::NO_ENGINE.into() }]);

    // No model yet.
    r.d.set_services(Services {
        microphones: mics.clone(),
        recognizer: recognizer.clone(),
        jobs: Some(jobs.clone()),
        ..Services::default()
    });
    r.ui(UiMessage::Voice(VoiceRequest::Status));
    let m = r.drain();
    let Some(DaemonMessage::VoiceStatus { status }) = m.iter().find(|x| matches!(x, DaemonMessage::VoiceStatus { .. }))
    else {
        panic!("no status: {m:?}");
    };
    assert_eq!(status.model, ModelState::Missing);
    assert!(status.engine && status.enabled);
    assert_eq!(status.listening_with.as_deref(), Some("USB receiver"), "a USB microphone before the default");
    r.d.input(Action::Voice, r.now);
    assert_eq!(voice_states(&r.drain()), vec![VoiceState::Failed { message: voice::NO_MODEL.into() }]);
    assert!(mics.opened.lock().unwrap().is_empty());

    // With the model: tap mode listens until a pause, then recognizes.
    put_fake_model(&r.paths());
    r.d.input(Action::Voice, r.now);
    assert_eq!(voice_states(&r.drain()), vec![VoiceState::Listening { hold: false }]);
    assert_eq!(*mics.open_now.lock().unwrap(), 1, "listening shows, and the microphone is open");
    let seen = pump(&mut r, &done, ended);
    assert_eq!(seen, vec![VoiceState::Recognizing, VoiceState::Heard { text: "Open Kodi.".into() }]);
    assert_eq!(*mics.open_now.lock().unwrap(), 0, "the microphone is closed");
    assert_eq!(mics.opened.lock().unwrap()[0], "USB receiver");
    let calls = recognizer.calls.lock().unwrap().clone();
    assert!(calls[0].0.contains("Kodi"), "the tiles are the hint: {calls:?}");
    // Up to the pause (1.1 s of sound and 1 s of quiet) at 48 kHz, given at 16 kHz.
    assert!((33_000..=37_000).contains(&calls[0].1), "{calls:?}");

    // A second press stops at once: too short for speech, so nothing is recognized.
    r.d.input(Action::Voice, r.now);
    r.d.input(Action::Voice, r.now);
    let seen = pump(&mut r, &done, ended);
    assert_eq!(seen.last(), Some(&VoiceState::Failed { message: voice::NOTHING_HEARD.into() }), "{seen:?}");

    // No speech at all: the microphone closes by itself; nothing is recognized.
    r.ui(UiMessage::Voice(VoiceRequest::Start));
    let seen = pump(&mut r, &done, ended);
    assert_eq!(seen.last(), Some(&VoiceState::Failed { message: voice::NOTHING_HEARD.into() }));
    assert_eq!(recognizer.calls.lock().unwrap().len(), 1);

    // Cancel throws the sound away; an app coming to the front cancels too.
    r.ui(UiMessage::Voice(VoiceRequest::Start));
    r.ui(UiMessage::Voice(VoiceRequest::Cancel));
    assert_eq!(pump(&mut r, &done, |s| *s == VoiceState::Idle).last(), Some(&VoiceState::Idle));
    r.ui(UiMessage::Voice(VoiceRequest::Start));
    let (reply, rx) = channel();
    r.d.handle(Incoming::ctl(CtlRequest::Launch { app_id: "kodi".into() }, reply), r.now);
    assert!(rx.recv().unwrap().ok);
    r.now += 500;
    r.d.tick(r.now);
    assert_eq!(pump(&mut r, &done, |s| *s == VoiceState::Idle).last(), Some(&VoiceState::Idle));
    assert_eq!(*mics.open_now.lock().unwrap(), 0);
    assert_eq!(recognizer.calls.lock().unwrap().len(), 1, "cancelled sound is never recognized");
    // In an app the voice button is the app's.
    r.d.input(Action::Voice, r.now);
    assert!(voice_states(&r.drain()).is_empty());
    assert!(done.try_recv().is_err(), "nothing listens");
}

#[test]
fn voice_settings_are_stored() {
    let mut r = Rig::new("settings");
    let recognizer = Arc::new(FakeRecognizer::default());
    r.d.set_services(Services { recognizer, ..Services::default() });
    put_fake_model(&r.paths());
    r.ui(UiMessage::Voice(VoiceRequest::Settings { enabled: Some(false), microphone: Some("Laptop".into()) }));
    let config = r.paths().load_config().unwrap();
    assert!(!config.voice.enabled);
    assert_eq!(config.voice.microphone.as_deref(), Some("Laptop"));
    let m = r.drain();
    assert_eq!(models(&m), vec![ModelState::Ready]);
    // Off: said plainly when the button is pressed.
    r.d.input(Action::Voice, r.now);
    assert_eq!(voice_states(&r.drain()), vec![VoiceState::Failed { message: voice::VOICE_OFF.into() }]);
    // On, automatic microphone; with none at all, that is said.
    r.ui(UiMessage::Voice(VoiceRequest::Settings { enabled: Some(true), microphone: Some(String::new()) }));
    assert_eq!(r.paths().load_config().unwrap().voice.microphone, None);
    r.drain();
    r.d.input(Action::Voice, r.now);
    assert_eq!(voice_states(&r.drain()), vec![VoiceState::Failed { message: voice::NO_MICROPHONE.into() }]);
}

#[test]
fn voice_model_download_reports_progress() {
    let mut r = Rig::new("download");
    let (jobs, done) = channel();
    let fails = Arc::new(std::sync::atomic::AtomicBool::new(true));
    let fail = fails.clone();
    let download = Arc::new(move |paths: &ConfigPaths, progress: &mut dyn FnMut(u8)| -> Result<(), String> {
        for p in [10, 11, 50, 100] {
            progress(p);
        }
        if fail.load(std::sync::atomic::Ordering::SeqCst) {
            return Err("The download broke off.".into());
        }
        put_fake_model(paths);
        Ok(())
    });
    r.d.set_services(Services { jobs: Some(jobs), download, ..Services::default() });
    let run = |r: &mut Rig| -> Vec<ModelState> {
        r.ui(UiMessage::Voice(VoiceRequest::Download));
        r.ui(UiMessage::Voice(VoiceRequest::Download));
        let mut seen = models(&r.drain());
        while let Ok(event) = done.recv_timeout(Duration::from_secs(10)) {
            let last = matches!(&event, Incoming::Voice(VoiceEvent::DownloadDone(_)));
            r.d.handle(event, r.now);
            seen.extend(models(&r.drain()));
            if last {
                break;
            }
        }
        seen
    };
    let seen = run(&mut r);
    assert_eq!(seen[0], ModelState::Downloading { percent: 0 });
    assert!(seen.contains(&ModelState::Downloading { percent: 50 }), "{seen:?}");
    assert!(!seen.contains(&ModelState::Downloading { percent: 11 }), "every 2 %: {seen:?}");
    assert_eq!(seen.last(), Some(&ModelState::Failed { message: "The download broke off.".into() }));
    assert!(done.try_recv().is_err(), "the second request started nothing");
    fails.store(false, std::sync::atomic::Ordering::SeqCst);
    assert_eq!(run(&mut r).last(), Some(&ModelState::Ready));
}
