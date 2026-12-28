//! What the PC plays (for the visualizer) and its microphones, through the
//! sound system's own small recorders: `parec` and `pactl` (PulseAudio's, which
//! PipeWire answers too), else `pw-record`. So Tenfoot needs no sound library,
//! and works the same on every system.
//!
//! Needs device test: no real sound has been heard yet.

use std::io::Read;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};

use launcher_core::protocol::MicrophoneInfo;

use crate::visualiser::PlayedSound;
use crate::voice::{Capture, Microphones, NO_MICROPHONE, Recording};

const RATE: u32 = 48_000;
/// About 20 ms of sound at a time.
const CHUNK_BYTES: usize = 1_920;
/// A capture nobody reads keeps the last ten seconds only.
const MOST_SAMPLES: usize = RATE as usize * 10;

fn recorder(names: &[&str]) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    let folders: Vec<PathBuf> = std::env::split_paths(&path).filter(|d| d.is_absolute()).collect();
    names.iter().find_map(|n| folders.iter().map(|d| d.join(n)).find(|p| p.is_file()))
}

/// A running recorder. Dropping it ends the recorder.
struct Recorder {
    child: Child,
    sound: Arc<Mutex<Recording>>,
}

impl Recorder {
    fn start(mut command: Command) -> Result<Box<dyn Capture>, String> {
        let command = command.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
        let mut child = command.spawn().map_err(|e| format!("the sound recorder did not start ({e})"))?;
        let mut out = child.stdout.take().ok_or("the sound recorder has no output")?;
        let sound = Arc::new(Mutex::new(Recording { rate: RATE, samples: Vec::new() }));
        let kept = sound.clone();
        let read = move || {
            let mut bytes = [0; CHUNK_BYTES];
            while out.read_exact(&mut bytes).is_ok() {
                let Ok(mut sound) = kept.lock() else { return };
                sound.samples.extend(samples(&bytes));
                let extra = sound.samples.len().saturating_sub(MOST_SAMPLES);
                sound.samples.drain(..extra);
            }
        };
        let recorder = Recorder { child, sound };
        std::thread::Builder::new().name("sound".into()).spawn(read).map_err(|e| format!("no sound thread ({e})"))?;
        Ok(Box::new(recorder))
    }
}

impl Capture for Recorder {
    fn take(&mut self) -> Recording {
        let Ok(mut sound) = self.sound.lock() else { return Recording::default() };
        Recording { rate: sound.rate, samples: std::mem::take(&mut sound.samples) }
    }
}

impl Drop for Recorder {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// 16-bit little-endian sound as numbers from -1 to 1.
fn samples(bytes: &[u8]) -> impl Iterator<Item = f32> + '_ {
    bytes.as_chunks::<2>().0.iter().map(|two| f32::from(i16::from_le_bytes(*two)) / 32_768.0)
}

fn parec(program: PathBuf, device: &str) -> Command {
    let mut command = Command::new(program);
    command.args(["--raw", "--format=s16le", "--channels=1", "--latency-msec=20"]);
    command.arg(format!("--rate={RATE}")).arg(format!("--device={device}"));
    command
}

/// What the PC plays now, whichever program plays it.
pub struct LinuxPlayedSound;

impl PlayedSound for LinuxPlayedSound {
    fn open(&self) -> Result<Box<dyn Capture>, String> {
        if let Some(program) = recorder(&["parec"]) {
            return Recorder::start(parec(program, "@DEFAULT_MONITOR@"));
        }
        let program = recorder(&["pw-record"]).ok_or("no sound recorder (install pulseaudio-utils)")?;
        let mut command = Command::new(program);
        command.args(["-P", "{ stream.capture.sink = true }", "--format=s16", "--channels=1", "--raw"]);
        command.arg(format!("--rate={RATE}")).arg("-");
        Recorder::start(command)
    }
}

/// The microphones PulseAudio or PipeWire knows.
pub struct LinuxMicrophones;

fn pactl(args: &[&str]) -> Option<String> {
    let mut command = Command::new(recorder(&["pactl"])?);
    let out = command.env("LC_ALL", "C").args(args).stdin(Stdio::null()).stderr(Stdio::null()).output().ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

/// Louder or quieter by so many percent, never past 100. False when the sound
/// system does not answer.
pub(super) fn volume_by(percent: i32) -> bool {
    let Some(now) = pactl(&["get-sink-volume", "@DEFAULT_SINK@"]).and_then(|text| loudest(&text)) else { return false };
    let new = format!("{}%", louder(now, percent));
    pactl(&["set-sink-volume", "@DEFAULT_SINK@", &new]).is_some()
}

pub(super) fn mute_or_not() -> bool {
    pactl(&["set-sink-mute", "@DEFAULT_SINK@", "toggle"]).is_some()
}

/// A volume someone set above 100 % stays until it is turned down.
fn louder(now: i32, by: i32) -> i32 {
    now.saturating_add(by).clamp(0, now.max(100))
}

/// The loudest channel in `pactl get-sink-volume`, in percent.
fn loudest(text: &str) -> Option<i32> {
    text.split_whitespace().filter_map(|word| word.strip_suffix('%')?.parse().ok()).max()
}

/// `pactl list sources`, without the "monitors" of what is played.
fn sources(text: &str) -> Vec<MicrophoneInfo> {
    let mut found = Vec::new();
    let mut id = None;
    for line in text.lines().map(str::trim) {
        if let Some(name) = line.strip_prefix("Name: ") {
            id = Some(name.to_string()).filter(|n| !n.ends_with(".monitor"));
        } else if let Some(name) = line.strip_prefix("Description: ")
            && let Some(id) = id.take()
        {
            let usb = id.contains(".usb-") || launcher_core::voice::sounds_usb(name);
            found.push(MicrophoneInfo { id, name: name.into(), usb });
        }
    }
    found
}

impl Microphones for LinuxMicrophones {
    fn list(&self) -> (Vec<MicrophoneInfo>, Option<String>) {
        let mics = pactl(&["list", "sources"]).map(|text| sources(&text)).unwrap_or_default();
        let default = pactl(&["get-default-source"]).map(|t| t.trim().to_string());
        let default = default.filter(|d| mics.iter().any(|m| m.id == *d));
        (mics, default)
    }

    fn open(&self, id: &str) -> Result<Box<dyn Capture>, String> {
        let program = recorder(&["parec"]).ok_or(NO_MICROPHONE)?;
        if !self.list().0.iter().any(|m| m.id == id) {
            return Err(NO_MICROPHONE.into());
        }
        Recorder::start(parec(program, id))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    #[test]
    fn the_volume_moves_within_its_range() {
        let text = "Volume: front-left: 45875 /  70% / -9.29 dB,   front-right: 42598 /  65% / -11.22 dB\n";
        assert_eq!(loudest(text), Some(70));
        assert_eq!(loudest("Failure: No such entity"), None);
        assert_eq!([louder(70, 5), louder(98, 5), louder(3, -5)], [75, 100, 0]);
        assert_eq!([louder(130, 5), louder(130, -5)], [130, 125], "set louder elsewhere");
    }

    #[test]
    fn microphones_are_listed_without_what_is_played() {
        let text = "Source #1\n\tState: IDLE\n\tName: alsa_output.pci.analog-stereo.monitor\n\
                    \tDescription: Monitor of Speakers\nSource #2\n\tName: alsa_input.usb-Blue_Yeti-00.mono\n\
                    \tDescription: Yeti Mono\nSource #3\n\tName: alsa_input.pci.analog-stereo\n\
                    \tDescription: Built-in Audio\n";
        let found: Vec<(String, bool)> = sources(text).into_iter().map(|m| (m.name, m.usb)).collect();
        assert_eq!(found, [("Yeti Mono".into(), true), ("Built-in Audio".into(), false)]);
        assert!(sources("").is_empty());
    }

    #[test]
    fn a_recorder_is_read_and_ended() {
        let mut command = Command::new("/bin/sh");
        // 0x4000 is a half; then it waits, as a recorder does in silence.
        command.args(["-c", r"i=0; while [ $i -lt 2000 ]; do printf '\000\100'; i=$((i+1)); done; exec sleep 60"]);
        let mut capture = Recorder::start(command).unwrap();
        let started = Instant::now();
        let mut heard = Vec::new();
        while heard.len() < CHUNK_BYTES / 2 {
            assert!(started.elapsed() < Duration::from_secs(5), "no sound");
            let part = capture.take();
            assert_eq!(part.rate, RATE);
            heard.extend(part.samples);
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(heard.iter().all(|s| (s - 0.5).abs() < 0.001));
        drop(capture);
        assert!(started.elapsed() < Duration::from_secs(10), "it was ended, not waited for");
    }
}
