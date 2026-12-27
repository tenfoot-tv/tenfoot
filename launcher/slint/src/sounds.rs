//! Interface sounds (owner, 14 and 15 December 2026): a short sound when the
//! focus moves, for OK, for Back and with a notice. Off until someone turns
//! them on in Settings, General (config.json `uiSounds`). A home screen names
//! its pack; a screen without one is silent.

#[cfg(not(target_arch = "wasm32"))]
use std::sync::mpsc::{Sender, channel};

use launcher_core::protocol::Action;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sound {
    /// Up and Down.
    Move,
    /// Left and Right: the same sound in most packs.
    Side,
    Ok,
    Back,
    Notice,
}

impl Sound {
    /// The sound of a press, if it has one (Home has none).
    pub fn of(action: Action) -> Option<Self> {
        match action {
            Action::Up | Action::Down => Some(Self::Move),
            Action::Left | Action::Right => Some(Self::Side),
            Action::Ok => Some(Self::Ok),
            Action::Back => Some(Self::Back),
            _ => None,
        }
    }
}

/// The sounds of one pack, as whole WAV files.
#[derive(Debug)]
pub struct Pack {
    move_: &'static [u8],
    side: &'static [u8],
    ok: &'static [u8],
    back: &'static [u8],
    notice: &'static [u8],
}

impl Pack {
    pub fn wav(&self, sound: Sound) -> &'static [u8] {
        match sound {
            Sound::Move => self.move_,
            Sound::Side => self.side,
            Sound::Ok => self.ok,
            Sound::Back => self.back,
            Sound::Notice => self.notice,
        }
    }
}

/// One pack's four files, by its folder in `sounds/`.
macro_rules! pack {
    ($folder:literal) => {
        pack!($folder, "move")
    };
    ($folder:literal, $side:literal) => {
        Pack {
            move_: include_bytes!(concat!("../sounds/", $folder, "/move.wav")),
            side: include_bytes!(concat!("../sounds/", $folder, "/", $side, ".wav")),
            ok: include_bytes!(concat!("../sounds/", $folder, "/ok.wav")),
            back: include_bytes!(concat!("../sounds/", $folder, "/back.wav")),
            notice: include_bytes!(concat!("../sounds/", $folder, "/notice.wav")),
        }
    };
}

/// By Team Kodi, GPL-2.0-or-later (themes/default/LICENSES.md).
static CLASSIC: Pack = pack!("classic");
// From Kenney's "Interface Sounds", CC0 (sounds/README.md). Placeholders,
// until the owner has chosen.
static WARM: Pack = pack!("warm");
static SOFT: Pack = pack!("soft");
static REMOTE: Pack = pack!("remote");
static GLASS: Pack = pack!("glass");
static DROPS: Pack = pack!("drops");
static POP: Pack = pack!("pop");
/// The owner's: the short tones of their Crossbar design.
static TONES: Pack = pack!("crossbar", "side");

/// The pack of a home screen; the screens opened from it use it too. A shell
/// pack has none: it is silent.
pub fn pack_of(home: &str) -> Option<&'static Pack> {
    Some(match home {
        "blue-bar" | "estuary" => &CLASSIC,
        "living-room" | "one-row" => &WARM,
        "lavender" => &SOFT,
        "crossbar" => &TONES,
        "guide" => &REMOTE,
        "split" | "split-horizon" | "horizon-minimal" | "discover-rail" | "nebula" => &GLASS,
        "rainy-window" => &DROPS,
        "pop-sticker" => &POP,
        _ => return None,
    })
}

/// Plays on a thread of its own: opening the sound device can take a moment,
/// and a press must never wait for it. Silent until `open` (tests stay silent).
/// A browser starts a sound without waiting, so there is no thread there.
#[derive(Default)]
pub struct Player {
    #[cfg(not(target_arch = "wasm32"))]
    speaker: Option<Sender<&'static [u8]>>,
    #[cfg(target_arch = "wasm32")]
    speaker: bool,
    played: Vec<Sound>,
}

/// How many sounds `played` remembers.
const REMEMBERED: usize = 32;

impl Player {
    /// From now on sounds are heard.
    #[cfg(target_arch = "wasm32")]
    pub fn open(&mut self) {
        self.speaker = true;
    }

    /// From now on sounds are heard.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn open(&mut self) {
        let (send, sounds) = channel::<&'static [u8]>();
        let thread = std::thread::Builder::new().name("sounds".into()).spawn(move || {
            let mut told = false;
            while let Ok(mut wav) = sounds.recv() {
                // Behind (a slow device): only the newest press is heard.
                while let Ok(newer) = sounds.try_recv() {
                    wav = newer;
                }
                if !crate::platform::play_wav(wav) && !told {
                    told = true;
                    eprintln!(
                        "MISSING: a sound output for the interface sounds  How to fix: connect or turn on speakers, or turn off Sounds in Settings, General"
                    );
                }
            }
        });
        self.speaker = thread.is_ok().then_some(send);
    }

    pub fn play(&mut self, pack: &'static Pack, sound: Sound) {
        if self.played.len() == REMEMBERED {
            self.played.remove(0);
        }
        self.played.push(sound);
        #[cfg(target_arch = "wasm32")]
        if self.speaker {
            crate::platform::play_wav(pack.wav(sound));
        }
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(speaker) = &self.speaker {
            let _ = speaker.send(pack.wav(sound));
        }
    }

    /// The latest sounds, oldest first (for the tests).
    pub fn played(&self) -> &[Sound] {
        &self.played
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_home_screen_has_short_wavs() {
        for home in crate::screens::REGISTRY.iter().filter(|d| d.home && d.id != "pack") {
            let pack = pack_of(home.id).unwrap_or_else(|| panic!("{} has sounds", home.id));
            for sound in [Sound::Move, Sound::Side, Sound::Ok, Sound::Back, Sound::Notice] {
                let wav = pack.wav(sound);
                assert_eq!((&wav[..4], &wav[8..12]), (&b"RIFF"[..], &b"WAVE"[..]), "{} {sound:?}", home.id);
                assert!(wav.len() < 64 * 1024, "{} {sound:?} is small", home.id);
            }
        }
    }

    #[test]
    fn presses_with_a_sound() {
        assert_eq!(Sound::of(Action::Up), Some(Sound::Move));
        assert_eq!(Sound::of(Action::Left), Some(Sound::Side));
        assert_eq!(Sound::of(Action::Ok), Some(Sound::Ok));
        assert_eq!(Sound::of(Action::Back), Some(Sound::Back));
        assert_eq!(Sound::of(Action::Home), None);
    }
}
