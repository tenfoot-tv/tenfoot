//! The music player: one hidden `mpv.exe` (no window, no configuration of
//! its own), started for a stream and ended with the daemon. Windows' media
//! controls see it by itself, so the now-playing card (`media.rs`) has its
//! pause and stop buttons without a second control channel.
//!
//! mpv is looked for at every start, so one installed while Tenfoot runs is
//! found at once.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use launcher_core::files::LocalMedia;

use crate::platform::{HiddenProcess, NoHiddenProcess};

/// mpv's program, and the name its media session has in Windows.
pub const MPV: &str = if cfg!(windows) { "mpv.exe" } else { "mpv" };
/// Names the mpv to use, for development.
pub const MPV_ENV: &str = "TV_LAUNCHER_MPV";
/// How to fix a missing mpv (the `MISSING:` line).
pub const MPV_HOW: &str = if cfg!(windows) {
    "add it in Settings, This computer, or put mpv.exe next to launcherd.exe"
} else {
    "install mpv with the system's own package program (for example: sudo apt install mpv)"
};

/// No window, no settings or scripts of the person's own mpv, no yt-dlp, and
/// an end when the stream ends; a station that stays silent for 15 s is given
/// up. A playlist from the internet may not name files on this PC.
const FLAGS: [&str; 10] = [
    "--no-config",
    "--no-video",
    "--force-window=no",
    "--idle=no",
    "--ytdl=no",
    "--no-terminal",
    "--load-scripts=no",
    "--load-unsafe-playlists=no",
    "--keep-open=no",
    "--network-timeout=15",
];

/// For a file on this PC: its own options, and files it names (chapters or
/// parts in other places) are not followed.
const FILE_FLAGS: [&str; 1] = ["--access-references=no"];

/// A video full screen, without the person's own settings, scripts or yt-dlp,
/// ending with the film. Direct3D 11 is the output that works on every PC
/// tried (`docs/handoff`); the decoder is the graphics chip's when it can.
const VIDEO_FLAGS: [&str; 15] = [
    "--no-config",
    "--fullscreen",
    "--force-window=immediate",
    "--idle=no",
    "--ytdl=no",
    "--no-terminal",
    "--load-scripts=no",
    "--load-unsafe-playlists=no",
    "--access-references=no",
    "--keep-open=no",
    "--no-resume-playback",
    "--vo=gpu",
    "--gpu-api=d3d11",
    "--hwdec=auto-safe",
    "--osd-bar=yes",
];
/// Lite mode: for weak graphics (recorded on the Wyse in the video trials).
const LITE_VIDEO_FLAGS: [&str; 2] = ["--profile=fast", "--framedrop=decoder+vo"];

/// What the remote does in a video: OK pauses, Left and Right go 10 seconds,
/// Up and Down a minute, Back ends it. Home is the daemon's, as in every app.
pub const VIDEO_KEYS: &str = "ENTER cycle pause
KP_ENTER cycle pause
SPACE cycle pause
LEFT seek -10
RIGHT seek 10
UP seek 60
DOWN seek -60
ESC quit
BS quit
GO_BACK quit
STOP quit
";

/// Tenfoot's controls over a video, drawn by mpv (`assets/video-controls.lua`).
/// The remote's keys are in it too; [`VIDEO_KEYS`] stays as the fallback.
pub const VIDEO_CONTROLS: &str = include_str!("../assets/video-controls.lua");

/// The folder a video plays from, for "Playing from". mpv reads `,` as the
/// end of an option, so it is left out.
fn folder_name(video: &LocalMedia) -> String {
    let folder = video.path().parent().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().into_owned());
    folder.unwrap_or_default().replace(',', " ")
}

/// Where mpv is looked for.
pub type FindMpv = Arc<dyn Fn() -> Option<PathBuf> + Send + Sync>;

#[derive(Clone)]
pub struct Player {
    process: Arc<dyn HiddenProcess>,
    find: FindMpv,
    /// Laptop test mode: it plays without a sound.
    silent: bool,
}

/// No mpv and nothing to start it with (tests, other platforms).
impl Default for Player {
    fn default() -> Player {
        Player::new(Arc::new(NoHiddenProcess), Arc::new(|| None), true)
    }
}

impl Player {
    pub fn new(process: Arc<dyn HiddenProcess>, find: FindMpv, silent: bool) -> Player {
        Player { process, find, silent }
    }

    /// The installed mpv.
    pub fn program(&self) -> Option<PathBuf> {
        (self.find)()
    }

    /// Plays one stream, ending the one before.
    pub fn play(&self, program: &Path, stream: &StreamUrl) -> Result<(), String> {
        self.process.start(program, &arguments(stream, self.silent))
    }

    /// Plays one song from this PC, ending the stream or song before.
    pub fn play_file(&self, program: &Path, song: &LocalMedia) -> Result<(), String> {
        self.process.start(program, &song_arguments(song, self.silent))
    }

    /// mpv's arguments for a video, which the daemon starts as an app.
    /// `keys`: a file with [`VIDEO_KEYS`]; `controls`: a file with
    /// [`VIDEO_CONTROLS`], which then draws Tenfoot's controls in place of mpv's.
    pub fn video_arguments(
        &self,
        video: &LocalMedia,
        keys: Option<&Path>,
        controls: Option<&Path>,
        lite: bool,
    ) -> Vec<String> {
        let mut args: Vec<String> = VIDEO_FLAGS.iter().map(|f| f.to_string()).collect();
        if lite {
            args.extend(LITE_VIDEO_FLAGS.iter().map(|f| f.to_string()));
        }
        args.extend(keys.map(|k| format!("--input-conf={}", k.display())));
        if let Some(script) = controls {
            args.push("--osc=no".into());
            args.push(format!("--script={}", script.display()));
            args.push(format!("--script-opts=tenfoot-folder={}", folder_name(video)));
        }
        finish(args, self.silent, video.path().to_string_lossy().into_owned())
    }

    pub fn stop(&self) {
        self.process.stop();
    }

    /// mpv's exit code, said once, when it ended by itself.
    pub fn ended(&self) -> Option<i32> {
        self.process.ended()
    }
}

/// A stream's address: http or https with a host, no spaces or control
/// characters. The only thing the player takes, so nothing else reaches mpv.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StreamUrl(String);

impl StreamUrl {
    const LONGEST: usize = 2048;

    pub fn parse(text: &str) -> Option<StreamUrl> {
        let text = text.trim();
        let (scheme, rest) = text.split_once("://")?;
        let scheme = scheme.to_ascii_lowercase();
        let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
        let ok = matches!(scheme.as_str(), "http" | "https")
            && !host.is_empty()
            && text.len() <= StreamUrl::LONGEST
            && !text.contains(|c: char| c.is_whitespace() || c.is_control());
        ok.then(|| StreamUrl(format!("{scheme}://{rest}")))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// mpv's arguments for a stream.
fn arguments(stream: &StreamUrl, silent: bool) -> Vec<String> {
    finish(FLAGS.iter().map(|f| f.to_string()).collect(), silent, stream.0.clone())
}

fn song_arguments(song: &LocalMedia, silent: bool) -> Vec<String> {
    let args = FLAGS.iter().chain(&FILE_FLAGS).map(|f| f.to_string()).collect();
    finish(args, silent, song.path().to_string_lossy().into_owned())
}

/// Everything after `--` is a file to mpv, never an option.
fn finish(mut args: Vec<String>, silent: bool, what: String) -> Vec<String> {
    if silent {
        args.push("--ao=null".into());
    }
    args.push("--".into());
    args.push(what);
    args
}

/// The installed mpv: beside the daemon, named by [`MPV_ENV`], where
/// `Install-Mpv.ps1` puts it, then in PATH.
pub fn find_mpv() -> Option<PathBuf> {
    let beside = std::env::current_exe().ok().and_then(|e| e.parent().map(Path::to_path_buf));
    let var = |name: &str| std::env::var_os(name).map(PathBuf::from);
    let installed =
        [var("LOCALAPPDATA").map(|d| d.join("Programs").join("mpv")), var("ProgramFiles").map(|d| d.join("mpv"))];
    let path = std::env::var_os("PATH").map(|p| std::env::split_paths(&p).collect::<Vec<_>>()).unwrap_or_default();
    let folders: Vec<PathBuf> = installed.into_iter().flatten().chain(path).collect();
    candidates(beside.as_deref(), var(MPV_ENV), &folders).into_iter().find(|p| p.is_file())
}

/// Where mpv may be, best first. A folder that is not a full path (an empty
/// or relative PATH entry) is skipped: it would mean the current folder.
fn candidates(beside: Option<&Path>, named: Option<PathBuf>, folders: &[PathBuf]) -> Vec<PathBuf> {
    let near = beside.into_iter().flat_map(|d| [d.join(MPV), d.join("mpv").join(MPV)]);
    let rest = folders.iter().filter(|d| d.is_absolute()).map(|d| d.join(MPV));
    near.chain(named).chain(rest).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_web_addresses_are_streams() {
        for good in ["http://a.example/x.mp3", "https://a.example:8443/classic?b=1#c", "http://1.2.3.4:80"] {
            assert_eq!(StreamUrl::parse(good).map(|u| u.0).as_deref(), Some(good));
        }
        assert_eq!(StreamUrl::parse(" HTTPS://A.example/X ").unwrap().as_str(), "https://A.example/X");
        let long = format!("http://a.example/{}", "x".repeat(StreamUrl::LONGEST));
        for bad in [
            "",
            "--script=evil.lua",
            "--http://a.example/",
            "-http://a.example/",
            r"C:\Windows\win.ini",
            r"\\server\share\x.mp3",
            "file:///C:/x.mp3",
            "ftp://a.example/x",
            "edl://http://a.example/x",
            "av://lavfi:sine",
            "memory://http://x",
            "http://",
            "http:///x",
            "http:a.example",
            "http://a.example/a b",
            "http://a.example/a\n--script=x",
            "http://a.example/\0",
            &long,
        ] {
            assert_eq!(StreamUrl::parse(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn the_address_comes_last_after_the_end_of_the_options() {
        let args = arguments(&StreamUrl::parse("http://a.example/--script=x").unwrap(), false);
        let end = args.iter().position(|a| a == "--").unwrap();
        assert_eq!(args[end + 1..], ["http://a.example/--script=x"]);
        for flag in ["--no-config", "--no-video", "--force-window=no", "--idle=no", "--ytdl=no"] {
            assert!(args[..end].iter().any(|a| a == flag), "{flag}");
        }
        assert!(!args.contains(&"--ao=null".to_string()));
        let silent = arguments(&StreamUrl::parse("http://a.example/").unwrap(), true);
        assert!(silent.iter().position(|a| a == "--ao=null").unwrap() < silent.len() - 2);
    }

    #[test]
    fn a_file_comes_last_too_and_mpv_reads_nothing_of_the_persons_own() {
        let root = std::env::temp_dir().join(format!("tenfoot-player-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let film = root.join("--script=x.mkv");
        std::fs::write(&film, b"film").unwrap();
        let media = LocalMedia::check(&film.to_string_lossy()).unwrap();
        let player = Player::new(Arc::new(NoHiddenProcess), Arc::new(|| None), true);
        let keys = root.join("keys.conf");
        for args in [player.video_arguments(&media, Some(&keys), None, false), song_arguments(&media, true)] {
            let end = args.iter().position(|a| a == "--").unwrap();
            assert_eq!(args[end + 1..], [film.to_string_lossy()]);
            for flag in ["--no-config", "--ytdl=no", "--load-scripts=no", "--access-references=no", "--ao=null"] {
                assert!(args[..end].iter().any(|a| a == flag), "{flag}");
            }
        }
        let plain = player.video_arguments(&media, None, None, false);
        assert!(plain.contains(&"--fullscreen".to_string()) && !plain.contains(&"--profile=fast".to_string()));
        assert!(player.video_arguments(&media, None, None, true).contains(&"--profile=fast".to_string()));
        // Tenfoot's controls: mpv's own bar is off, the folder is named.
        let script = root.join("controls.lua");
        let with = player.video_arguments(&media, Some(&keys), Some(&script), false);
        let end = with.iter().position(|a| a == "--").unwrap();
        assert!(with[..end].contains(&"--osc=no".to_string()));
        assert!(with[..end].contains(&format!("--script={}", script.display())));
        let folder = root.file_name().unwrap().to_string_lossy();
        assert!(with[..end].contains(&format!("--script-opts=tenfoot-folder={folder}")));
        assert!(!plain.contains(&"--osc=no".to_string()), "no script, mpv's own bar stays");
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn mpv_beside_the_daemon_wins_and_relative_folders_are_skipped() {
        let root = std::env::temp_dir();
        let (beside, named, path) = (root.join("tenfoot"), root.join("dev").join(MPV), root.join("bin"));
        let found = candidates(Some(&beside), Some(named.clone()), &["".into(), "bin".into(), path.clone()]);
        assert_eq!(found, [beside.join(MPV), beside.join("mpv").join(MPV), named, path.join(MPV)]);
        assert!(candidates(None, None, &[]).is_empty());
    }

    /// What the controls may call: mpv's documented Lua functions. A name mpv
    /// doesn't have stops the whole script as it loads, so nothing would show.
    #[test]
    fn the_controls_call_only_functions_mpv_has() {
        const KNOWN: &[&str] = &[
            "add_forced_key_binding",
            "add_periodic_timer",
            "add_timeout",
            "command",
            "create_osd_overlay",
            "get_property",
            "get_property_bool",
            "get_property_native",
            "get_property_number",
            "observe_property",
            "osd_message",
            "register_event",
            "register_script_message",
        ];
        // The code only: a comment may name anything, and a module is not a function.
        for line in VIDEO_CONTROLS.lines().map(|l| l.split("--").next().unwrap_or_default()) {
            for (at, _) in line.match_indices("mp.") {
                let before = line[..at].chars().next_back();
                if before.is_some_and(|c| c.is_alphanumeric() || matches!(c, '_' | '.' | '"')) {
                    continue;
                }
                let name: String =
                    line[at + 3..].chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '_').collect();
                assert!(KNOWN.contains(&name.as_str()), "mpv has no mp.{name} (or add it to the list): {line}");
            }
        }
    }

    /// The controls in a real mpv, with no window and no sound: they load
    /// without an error and keep where the film stopped beside themselves.
    /// Without mpv on this PC (or named by [`MPV_ENV`]) there is nothing to run.
    #[test]
    fn the_controls_run_in_a_real_mpv() {
        let Some(mpv) = find_mpv() else {
            println!("skipped: no mpv on this PC ({MPV_ENV} names one)");
            return;
        };
        let root = std::env::temp_dir().join(format!("tenfoot controls {}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let script = root.join("video-controls.lua");
        std::fs::write(&script, VIDEO_CONTROLS).unwrap();
        let out = std::process::Command::new(mpv)
            .args(["--no-config", "--load-scripts=no", "--osc=no", "--vo=null", "--ao=null", "--idle=no"])
            .arg(format!("--script={}", script.display()))
            .arg("av://lavfi:testsrc=duration=2:rate=10")
            .output()
            .unwrap();
        let said = String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr);
        let kept = std::fs::read_to_string(root.join("film-stop.json"));
        std::fs::remove_dir_all(&root).ok();
        assert!(!said.contains("Lua error"), "{said}");
        assert!(kept.expect("where the film stopped").contains("\"seconds\""));
    }
}
