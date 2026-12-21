//! Files in the run loop (`docs/contracts.md`, "Files"): folders for the Files
//! screen and the pickers, a video as an ordinary app, a song in the hidden
//! player, a picture made ready for the screen.
//!
//! Everything that touches a drive runs as a job with a time limit and comes
//! back as a [`FilesEvent`]: a slow or pulled-out drive never holds the run
//! loop, and an answer to anything but the newest request is dropped.
//!
//! - A video is the app [`VIDEO_APP`]: Home closes it, the taskbar and the
//!   focus follow the same rules as for a tile, and the radio makes way.
//! - A song takes the radio's place in the one hidden player (`radio.rs`).
//! - Only a checked [`LocalMedia`] reaches mpv.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use launcher_core::apps::FullscreenMode;
use launcher_core::files::{self, FilesMemory, Limits, LocalMedia, MediaKind};
use launcher_core::icons::requests::{BrowseWant, IconsReply};
use launcher_core::protocol::{FilesReply, FilesRequest};

use super::*;
use crate::radio::{Heard, OtherSounds, Playing};

pub const NO_MPV: &str =
    "Videos and music need the mpv player, which is not on this PC. Add it in Settings, This computer.";
/// Checking one file (a sleeping drive takes a few seconds to wake up).
const CHECK: Duration = Duration::from_secs(8);
/// Pictures up to this high are previews, read after the focus rested.
const PREVIEW_HEIGHT: u32 = 700;
const REST: Duration = Duration::from_millis(150);
/// Reading, decoding and shrinking one picture.
const PICTURE: Duration = Duration::from_secs(20);

/// The run loop's Files state.
#[derive(Default)]
pub(super) struct FilesRun {
    /// When the event being handled came (a job's result starts the video).
    pub now: Millis,
    /// The video that is open or opening, as an app.
    pub video: Option<AppEntry>,
    /// The last folder asked for, and the last list of places: only their
    /// answers are sent (a screen may wait for one of each).
    browse: [u64; 2],
    /// The last file to open.
    open: u64,
    /// The last picture; a job reads it, so one that was overtaken (Right
    /// pressed again) does not decode.
    picture: Arc<AtomicU64>,
    /// The song last said to play.
    said: Option<PathBuf>,
}

/// A Files job's result, with its request's number.
#[derive(Debug)]
pub enum FilesEvent {
    Folder {
        places: bool,
        number: u64,
        reply: IconsReply,
    },
    /// The file was checked.
    Checked {
        number: u64,
        start: u64,
        path: String,
        result: Result<LocalMedia, String>,
    },
    /// The other players were asked to pause: the song may start.
    Song {
        play: u64,
        song: LocalMedia,
        others: OtherSounds,
        trouble: Option<String>,
    },
    Picture {
        number: u64,
        path: String,
        result: Result<PathBuf, String>,
    },
    MusicFolder {
        path: String,
        result: Result<PathBuf, String>,
    },
}

fn event(files: FilesEvent) -> JobDone {
    JobDone { files: Some(Box::new(files)), ..JobDone::default() }
}

impl<D: Desktop> Daemon<D> {
    /// Keep the position on the same numbered request as the file. A worker can
    /// finish immediately, or after a newer request has replaced this one.
    pub(super) fn check_media(&mut self, path: String, start: u64) {
        self.files.open += 1;
        let number = self.files.open;
        self.job("files-open", move |_| {
            let text = path.clone();
            let result =
                LocalMedia::by_name(&text).and_then(|_| files::within(CHECK, move || LocalMedia::check(&text)));
            event(FilesEvent::Checked { number, path, start, result })
        });
    }

    pub(super) fn files_request(&mut self, request: FilesRequest) {
        match request {
            FilesRequest::Open { path } => self.check_media(path, 0),
            FilesRequest::Stop => {
                self.files.open += 1;
                if self.radio.playing.as_ref().is_some_and(|p| p.song().is_some()) {
                    self.radio_end();
                    self.sound_state();
                } else {
                    self.song_state();
                }
            }
            FilesRequest::Picture { path, width, height } => {
                let number = self.files.picture.fetch_add(1, Ordering::SeqCst) + 1;
                let (newest, paths) = (self.files.picture.clone(), self.opts.paths.clone());
                self.job("files-picture", move |_| {
                    let text = path.clone();
                    let result = files::within(PICTURE, move || {
                        let media = LocalMedia::check(&text)?;
                        // A small one is a preview beside a list: someone
                        // holding Down passes many, and only the last one
                        // they rest on is decoded.
                        if height <= PREVIEW_HEIGHT {
                            std::thread::sleep(REST);
                        }
                        // Overtaken: the answer is dropped anyway.
                        if newest.load(Ordering::SeqCst) != number {
                            return Err(String::new());
                        }
                        files::screen_picture(&paths, &media, (width, height))
                    });
                    event(FilesEvent::Picture { number, path, result })
                });
            }
            FilesRequest::MusicFolder { path: None } => self.files_settings(),
            FilesRequest::MusicFolder { path: Some(path) } => {
                self.job("files-folder", move |_| {
                    let text = path.clone();
                    let result = files::within(CHECK, move || {
                        let folder = files::local_path(&text).ok_or(files::NOT_LOCAL)?;
                        files::list(&folder, BrowseWant::Folder).map(|_| folder)
                    });
                    event(FilesEvent::MusicFolder { path, result })
                });
            }
        }
    }

    /// `icons {action: browse}`: a folder or the places, for every picker.
    pub(super) fn browse(&mut self, path: Option<String>, want: BrowseWant) {
        let places = path.as_deref().is_none_or(str::is_empty);
        self.files.browse[usize::from(places)] += 1;
        let (number, paths) = (self.files.browse[usize::from(places)], self.opts.paths.clone());
        self.job("files-browse", move |_| {
            let last = places.then(|| FilesMemory::load(&paths).last_folder).flatten();
            let reply = files::browse_within(path.as_deref(), want, last, Limits::default())
                .unwrap_or_else(|message| IconsReply::Failed { app_id: None, message });
            event(FilesEvent::Folder { places, number, reply })
        });
    }

    pub(super) fn files_event(&mut self, event: FilesEvent) {
        match event {
            FilesEvent::Folder { places, number, reply } => {
                if number == self.files.browse[usize::from(places)] {
                    self.send(DaemonMessage::Icons { reply });
                }
            }
            FilesEvent::Checked { number, .. } if number != self.files.open => {}
            FilesEvent::Checked { path, result: Err(message), .. } => self.files_failed(path, message),
            FilesEvent::Checked { path, start, result: Ok(media), .. } => self.open_media(path, media, start),
            FilesEvent::Song { play, .. } if play != self.radio.play.load(Ordering::SeqCst) => {}
            FilesEvent::Song { play, song, others, trouble } => {
                if let Some(why) = trouble {
                    self.log(format!("files: the other players: {why}"));
                }
                self.song_start(play, song, others);
            }
            FilesEvent::Picture { number, .. } if number != self.files.picture.load(Ordering::SeqCst) => {}
            FilesEvent::Picture { path, result, .. } => match result {
                Ok(file) => {
                    let file = file.to_string_lossy().into_owned();
                    self.files_say(FilesReply::Picture { path, file });
                }
                Err(message) => self.files_failed(path, message),
            },
            FilesEvent::MusicFolder { path, result } => match result {
                Ok(folder) => {
                    let before = self.config.music_folder.replace(folder);
                    if !self.save_config_and_tell() {
                        self.config.music_folder = before;
                    }
                    self.files_settings();
                }
                Err(message) => self.files_failed(path, message),
            },
        }
    }

    /// A checked file: remembered as the last folder used, then opened.
    fn open_media(&mut self, path: String, media: LocalMedia, start: u64) {
        if media.kind() == MediaKind::Picture {
            return self.files_failed(path, "Pictures open inside Tenfoot.".into());
        }
        let Some(mpv) = self.services.player.program() else {
            self.log(missing_line("mpv, which plays videos and music", crate::player::MPV_HOW));
            return self.files_failed(path, NO_MPV.into());
        };
        if let Some(folder) = media.path().parent()
            && let Err(e) = FilesMemory::remember(&self.opts.paths, folder)
        {
            self.log(format!("files: the last folder was not saved: {e}"));
        }
        match media.kind() {
            MediaKind::Video => self.video_open(path, &mpv, &media, start),
            _ => self.song_ask(media),
        }
    }

    // ----- a video: an app -----------------------------------------------------------

    fn video_open(&mut self, path: String, mpv: &Path, media: &LocalMedia, start: u64) {
        if *self.session.state() != State::Home {
            return self.files_failed(path, "Another app is still open or starting.".into());
        }
        let keys = self.video_file("video-keys.conf", crate::player::VIDEO_KEYS);
        let controls = self.video_file("video-controls.lua", crate::player::VIDEO_CONTROLS);
        let mut args =
            self.services.player.video_arguments(media, keys.as_deref(), controls.as_deref(), self.config.lite);
        if start > 0 {
            args.insert(0, format!("--start={start}"));
        }
        self.files.video = Some(AppEntry {
            schema: 1,
            id: VIDEO_APP.into(),
            name: media.name(),
            launch: Launch::Program { command: mpv.to_string_lossy().into_owned(), args, working_dir: None },
            icon: Default::default(),
            tile: Default::default(),
            fullscreen: FullscreenMode::Auto,
            keep_open: false,
            start_hidden: false,
        });
        let now = self.files.now;
        if let Err(message) = self.launch(VIDEO_APP, now) {
            self.files_failed(path, message);
        }
    }

    /// A file mpv reads for a video (the remote's keys, Tenfoot's controls),
    /// written beside the caches.
    fn video_file(&mut self, name: &str, text: &str) -> Option<PathBuf> {
        let file = self.opts.paths.pictures_cache_dir().with_file_name(name);
        let written = file.parent().map_or(Ok(()), std::fs::create_dir_all);
        match written.and_then(|()| std::fs::write(&file, text)) {
            Ok(()) => Some(file),
            Err(e) => {
                self.log(format!("files: {name} was not written ({e}); mpv's own is used"));
                None
            }
        }
    }

    // ----- a song: the hidden player ---------------------------------------------------

    fn song_ask(&mut self, song: LocalMedia) {
        let play = self.radio.play.fetch_add(1, Ordering::SeqCst) + 1;
        self.radio.asked = true;
        let own_runs = self.radio.playing.is_some();
        let (last, sounds) = (self.radio.play.clone(), self.services.sounds.clone());
        self.job("files-song", move |_| {
            // Overtaken by a stop, an app or a station: pause nothing.
            if last.load(Ordering::SeqCst) != play {
                return JobDone::default();
            }
            let trouble = sounds.pause_all().err();
            let others = OtherSounds::new(&sounds.playing().unwrap_or_default(), own_runs);
            event(FilesEvent::Song { play, song, others, trouble })
        });
    }

    fn song_start(&mut self, play: u64, song: LocalMedia, others: OtherSounds) {
        self.radio.asked = false;
        self.radio.playing = None;
        let started = match self.services.player.program() {
            Some(program) => self.services.player.play_file(&program, &song),
            None => Err("mpv is gone".into()),
        };
        if let Err(why) = started {
            self.log(format!("files: mpv could not start: {why}"));
            self.services.player.stop();
            self.sound_state();
            return self
                .files_failed(song.path().to_string_lossy().into(), "The music could not start. Try again.".into());
        }
        self.log("files: a song plays");
        let watch = self.radio_watch(play, others);
        self.radio.playing = Some(Playing { play, what: Heard::Song(song), watch });
        self.sound_state();
    }

    /// The song ended by itself with a fault.
    pub(super) fn song_failed(&mut self, song: &LocalMedia) {
        let message = format!("{} could not be played. The file may be damaged, or the drive is gone.", song.name());
        self.files_failed(song.path().to_string_lossy().into(), message);
    }

    fn song(&self) -> Option<PathBuf> {
        self.radio.playing.as_ref().and_then(Playing::song).map(|s| s.path().to_path_buf())
    }

    pub(super) fn song_state_if_changed(&mut self) {
        if self.song() != self.files.said {
            self.song_state();
        }
    }

    fn song_state(&mut self) {
        self.files.said = self.song();
        let path = self.files.said.as_ref().map(|p| p.to_string_lossy().into_owned());
        self.files_say(FilesReply::Playing { path });
    }

    // ----- what the screen hears ---------------------------------------------------------

    /// A new screen hears the setting, and the song that plays.
    pub(super) fn files_ui_ready(&mut self) {
        self.files_settings();
        if self.song().is_some() {
            self.song_state();
        }
    }

    fn files_settings(&mut self) {
        let music_folder = self.config.music_folder.as_ref().map(|p| p.to_string_lossy().into_owned());
        self.files_say(FilesReply::Settings { music_folder });
    }

    fn files_failed(&mut self, path: String, message: String) {
        self.files_say(FilesReply::Failed { path, message });
    }

    fn files_say(&mut self, reply: FilesReply) {
        self.send(DaemonMessage::Files { reply });
    }
}
