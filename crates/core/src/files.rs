//! Files on this PC for the Files screen and the shared picker: which paths
//! are accepted, what a folder lists, the places it starts from, and a picture
//! made ready for the screen. Everything here only reads; nothing moves,
//! renames or deletes a file. (`docs/contracts.md`, "Files".)
//!
//! - [`LocalMedia`] is the only thing a player gets: a file that is there, of a
//!   type Tenfoot knows, on a drive of this PC.
//! - [`list`] and [`places`] may wait for a drive, so [`browse_within`] runs
//!   them on a thread of their own and stops waiting after [`Limits::list`].
//! - [`screen_picture`] decodes and shrinks a picture off the screen's thread.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::channel;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::config::{ConfigPaths, read_json, write_json};
use crate::icons::requests::{BrowseWant, EntryKind, FolderEntry, IconsReply, MAX_ENTRIES, Place, program_places};

// ----- which paths are accepted -------------------------------------------------

pub const NOT_HERE: &str = "That folder could not be opened. Is the USB stick still plugged in?";
pub const FILE_GONE: &str = "That file is not there any more. Is the USB stick still plugged in?";
pub const NOT_LOCAL: &str = "Tenfoot opens files on this PC and on USB sticks, not on the network or the internet.";
pub const NOT_MEDIA: &str = "Tenfoot can't open this kind of file. It plays videos and music, and shows pictures.";
pub const PLAYLIST: &str = "This file is a playlist, not a video or a song. Tenfoot plays single files.";
pub const TOO_SLOW: &str = "This drive is taking too long to answer. Wait a moment, then try again.";

const VIDEO_TYPES: [&str; 20] = [
    "mp4", "m4v", "mkv", "webm", "avi", "mov", "wmv", "mpg", "mpeg", "m2v", "ts", "m2ts", "mts", "vob", "flv", "3gp",
    "ogv", "divx", "asf", "f4v",
];
const MUSIC_TYPES: [&str; 15] =
    ["mp3", "flac", "m4a", "m4b", "aac", "ogg", "oga", "opus", "wav", "wma", "aif", "aiff", "ape", "wv", "mka"];
/// What [`screen_picture`] can decode.
const PICTURE_TYPES: [&str; 5] = ["jpg", "jpeg", "png", "webp", "bmp"];
/// The icon picker's pictures (`icons::picture` decodes them).
const ICON_PICTURE_TYPES: [&str; 6] = ["png", "jpg", "jpeg", "svg", "ico", "bmp"];
const PROGRAM_TYPES: [&str; 2] = ["exe", "lnk"];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MediaKind {
    Video,
    Music,
    Picture,
}

/// The kind of media a file's name says it is.
pub fn media_kind(name: &Path) -> Option<MediaKind> {
    let ext = extension(name);
    let is = |types: &[&str]| types.contains(&ext.as_str());
    if is(&VIDEO_TYPES) {
        Some(MediaKind::Video)
    } else if is(&MUSIC_TYPES) {
        Some(MediaKind::Music)
    } else if is(&PICTURE_TYPES) {
        Some(MediaKind::Picture)
    } else {
        None
    }
}

fn extension(name: &Path) -> String {
    name.extension().and_then(|e| e.to_str()).unwrap_or_default().to_ascii_lowercase()
}

/// Names Windows keeps for devices, with or without an extension.
fn is_device(part: &str) -> bool {
    let stem = part.split('.').next().unwrap_or_default().trim_end().to_ascii_uppercase();
    let numbered = |base: &str| {
        stem.strip_prefix(base)
            .is_some_and(|n| n.chars().count() == 1 && n.chars().all(|c| "0123456789¹²³".contains(c)))
    };
    matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$") || numbered("COM") || numbered("LPT")
}

/// A full path on a drive of this PC (`E:\Holiday\beach.mp4`), by its text
/// alone. Not: addresses, network paths (`\\server`), device paths and names,
/// other streams of a file (`a.mp4:x`), `..`, control characters.
pub fn local_path(text: &str) -> Option<PathBuf> {
    const LONGEST: usize = 4096;
    if text.is_empty() || text.len() > LONGEST || text.contains(|c: char| c.is_control()) {
        return None;
    }
    #[cfg(windows)]
    let mut parts = {
        let mut chars = text.chars();
        let ok = chars.next().is_some_and(|c| c.is_ascii_alphabetic()) && chars.next() == Some(':');
        let rest = text.get(2..).filter(|_| ok)?.strip_prefix('\\')?;
        if rest.starts_with('\\') || rest.contains(['/', ':', '*', '?', '"', '<', '>', '|']) {
            return None;
        }
        rest.split('\\')
    };
    #[cfg(not(windows))]
    let mut parts = text.strip_prefix('/').filter(|r| !r.starts_with('/'))?.split('/');
    let plain = parts.all(|part| part != "." && part != ".." && !is_device(part));
    plain.then(|| PathBuf::from(text))
}

/// Is the drive a path names one of this PC? (A letter may stand for a
/// network share.) Asks Windows only for the drive's type: it never waits.
fn on_this_pc(path: &Path) -> bool {
    #[cfg(windows)]
    {
        use crate::icons::windows::{DriveKind, drive_kind};
        path.ancestors().last().is_some_and(|root| drive_kind(root) != DriveKind::Other)
    }
    #[cfg(not(windows))]
    {
        let mounts = std::fs::read_to_string("/proc/self/mounts").unwrap_or_default();
        mount_of(path, &parse_mounts(&mounts)).is_none_or(|m| !m.network)
    }
}

/// Where a link leads may be the network, even when its own path is not.
fn leads_to_the_network(path: &Path) -> bool {
    let Ok(real) = std::fs::canonicalize(path) else { return false };
    let real = real.to_string_lossy();
    match real.strip_prefix(r"\\?\") {
        Some(rest) => rest.to_ascii_uppercase().starts_with(r"UNC\"),
        None => real.starts_with(r"\\"),
    }
}

/// One video, song or picture on this PC. Nothing else reaches a player or
/// the picture viewer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LocalMedia {
    path: PathBuf,
    kind: MediaKind,
}

impl LocalMedia {
    /// Checks the text first (no disk), then that the file is there, is an
    /// ordinary file and is not a playlist under another name. Waits for the
    /// drive: not for the run loop.
    pub fn check(text: &str) -> Result<LocalMedia, String> {
        let (path, kind) = LocalMedia::by_name(text)?;
        if !std::fs::metadata(&path).map_err(|_| FILE_GONE)?.is_file() {
            return Err(NOT_MEDIA.into());
        }
        if leads_to_the_network(&path) {
            return Err(NOT_LOCAL.into());
        }
        if kind != MediaKind::Picture && starts_like_a_playlist(&path).map_err(|_| FILE_GONE)? {
            return Err(PLAYLIST.into());
        }
        Ok(LocalMedia { path, kind })
    }

    /// What its text alone says: refused at once, however slow a drive is.
    pub fn by_name(text: &str) -> Result<(PathBuf, MediaKind), String> {
        let path = local_path(text).filter(|p| on_this_pc(p)).ok_or(NOT_LOCAL)?;
        let kind = media_kind(&path).ok_or(NOT_MEDIA)?;
        Ok((path, kind))
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn kind(&self) -> MediaKind {
        self.kind
    }

    /// The file's name, for the screen.
    pub fn name(&self) -> String {
        self.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
    }
}

/// Players look at what is in a file, not at its name: a list of addresses
/// called `film.mp4` would still be followed.
fn starts_like_a_playlist(path: &Path) -> std::io::Result<bool> {
    use std::io::Read;
    const LISTS: [&str; 8] =
        ["#extm3u", "[playlist]", "[reference]", "mpv edl", "# mpv edl", "ffconcat", "<asx", "<?xml"];
    let mut head = Vec::new();
    std::fs::File::open(path)?.take(512).read_to_end(&mut head)?;
    let text = String::from_utf8_lossy(&head).to_ascii_lowercase();
    let text = text.trim_start_matches(|c: char| c.is_whitespace() || c == '\u{feff}');
    let first = text.lines().next().unwrap_or_default();
    Ok(LISTS.iter().any(|l| text.starts_with(l)) || first.starts_with("http://") || first.starts_with("https://"))
}

// ----- listing -------------------------------------------------------------------

/// What a file is in a list for `want`; `None` leaves it out.
fn kind_for(want: BrowseWant, name: &Path) -> Option<EntryKind> {
    let ext = extension(name);
    match want {
        BrowseWant::Picture => ICON_PICTURE_TYPES.contains(&ext.as_str()).then_some(EntryKind::Picture),
        BrowseWant::Program => PROGRAM_TYPES.contains(&ext.as_str()).then_some(EntryKind::Program),
        BrowseWant::Folder => None,
        BrowseWant::Media => media_kind(name).map(|k| match k {
            MediaKind::Video => EntryKind::Video,
            MediaKind::Music => EntryKind::Music,
            MediaKind::Picture => EntryKind::Picture,
        }),
    }
}

/// Hidden and system entries are not shown, and neither are links (Windows'
/// own "My Music" links lead to folders nobody may open).
fn is_shown(entry: &std::fs::DirEntry, name: &str) -> bool {
    if name.starts_with('.') || name.starts_with('$') {
        return false;
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const HIDDEN_OR_SYSTEM: u32 = 0x2 | 0x4;
        // The attributes come with the directory entry: no extra disk access.
        if entry.metadata().is_ok_and(|m| m.file_attributes() & HIDDEN_OR_SYSTEM != 0) {
            return false;
        }
    }
    entry.file_type().is_ok_and(|t| !t.is_symlink())
}

/// A folder's folders, then its files of the wanted kind, by name (numbers by
/// value: "Part 2" before "Part 10"), at most [`MAX_ENTRIES`] of them.
pub fn list(dir: &Path, want: BrowseWant) -> Result<IconsReply, String> {
    let read = std::fs::read_dir(dir).map_err(|_| NOT_HERE)?;
    let (mut folders, mut files) = (Vec::new(), Vec::new());
    for entry in read {
        // A stick pulled out while it is read: say so, not half a list.
        let entry = entry.map_err(|_| NOT_HERE)?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if !is_shown(&entry, &name) {
            continue;
        }
        let path = entry.path().to_string_lossy().into_owned();
        if entry.file_type().is_ok_and(|t| t.is_dir()) {
            folders.push(FolderEntry::new(name, path, EntryKind::Folder));
        } else if let Some(kind) = kind_for(want, Path::new(&name)) {
            let size = entry.metadata().ok().map(|m| m.len());
            files.push(FolderEntry { size, ..FolderEntry::new(name, path, kind) });
        }
    }
    folders.sort_by_cached_key(|e| sort_key(&e.name));
    files.sort_by_cached_key(|e| sort_key(&e.name));
    let mut entries = folders;
    entries.extend(files);
    let more = entries.len() > MAX_ENTRIES;
    entries.truncate(MAX_ENTRIES);
    let parent = Some(dir.parent().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default());
    Ok(IconsReply::Folder { path: Some(dir.to_string_lossy().into_owned()), parent, entries, more })
}

/// Small letters, with every number padded so it sorts by its value.
fn sort_key(name: &str) -> String {
    fn flush(digits: &mut String, out: &mut String) {
        if !digits.is_empty() {
            let value = digits.trim_start_matches('0');
            out.extend(std::iter::repeat_n('0', 20_usize.saturating_sub(value.len())));
            out.push_str(value);
            digits.clear();
        }
    }
    let (mut out, mut digits) = (String::with_capacity(name.len() + 20), String::new());
    for c in name.chars() {
        if c.is_ascii_digit() {
            digits.push(c);
        } else {
            flush(&mut digits, &mut out);
            out.extend(c.to_lowercase());
        }
    }
    flush(&mut digits, &mut out);
    out
}

/// How many entries of a folder would be shown, up to [`MAX_ENTRIES`];
/// `None` when it cannot be read or is not counted by `until`.
fn count(dir: &Path, want: BrowseWant, until: Instant) -> Option<u32> {
    // The folder picker counts what the folder holds, not only its folders.
    let want = if want == BrowseWant::Folder { BrowseWant::Media } else { want };
    let mut n = 0;
    for entry in std::fs::read_dir(dir).ok()? {
        if Instant::now() >= until {
            return None;
        }
        let entry = entry.ok()?;
        let name = entry.file_name().to_string_lossy().into_owned();
        let counts = entry.file_type().is_ok_and(|t| t.is_dir()) || kind_for(want, Path::new(&name)).is_some();
        n += u32::from(counts && is_shown(&entry, &name));
        if n as usize >= MAX_ENTRIES {
            break;
        }
    }
    Some(n)
}

// ----- places --------------------------------------------------------------------

/// Where a browse starts: the last folder used, the person's own folders,
/// then the drives and USB sticks. `wait`: how long a drive may take to say
/// whether something is in it.
pub fn places(want: BrowseWant, last: Option<&Path>, wait: Duration) -> Vec<FolderEntry> {
    let folder = |name: &str, path: &Path, place: Place| FolderEntry {
        place: Some(place),
        ..FolderEntry::new(name, path.to_string_lossy(), EntryKind::Folder)
    };
    let drives = drives(wait);
    let mut out = Vec::new();
    match want {
        BrowseWant::Program => {
            out.extend(program_places(|name| std::env::var_os(name)));
            out.extend(drives);
        }
        BrowseWant::Picture => {
            out.extend(drives);
            out.extend(known_folder(Place::Pictures).map(|p| folder("Pictures", &p, Place::Pictures)));
        }
        BrowseWant::Media | BrowseWant::Folder => {
            // Only when its drive is here: a stick pulled out is not a place.
            let here = |p: &&Path| {
                let root = p.ancestors().last().map(|r| r.to_string_lossy().into_owned());
                drives.iter().any(|d| Some(&d.path) == root.as_ref()) && p.is_dir()
            };
            out.extend(last.filter(here).map(|p| folder("Last folder", p, Place::Last)));
            let own = [
                ("Videos", Place::Videos),
                ("Music", Place::Music),
                ("Pictures", Place::Pictures),
                ("Downloads", Place::Downloads),
            ];
            out.extend(own.into_iter().filter_map(|(name, place)| Some(folder(name, &known_folder(place)?, place))));
            out.extend(drives);
        }
    }
    out
}

/// One of the person's own folders, when it is on this PC and there.
fn known_folder(place: Place) -> Option<PathBuf> {
    #[cfg(windows)]
    let path = crate::icons::windows::known_folder(place)?;
    #[cfg(not(windows))]
    let path = {
        let (key, name) = match place {
            Place::Last => return None,
            Place::Videos => ("VIDEOS", "Videos"),
            Place::Music => ("MUSIC", "Music"),
            Place::Pictures => ("PICTURES", "Pictures"),
            Place::Downloads => ("DOWNLOAD", "Downloads"),
        };
        let home = PathBuf::from(std::env::var_os("HOME")?);
        let config = std::env::var_os("XDG_CONFIG_HOME").filter(|v| !v.is_empty()).map(PathBuf::from);
        let list = config.unwrap_or_else(|| home.join(".config")).join("user-dirs.dirs");
        let list = std::fs::read_to_string(list).unwrap_or_default();
        user_folder(&list, key, &home).unwrap_or_else(|| home.join(name))
    };
    local_path(&path.to_string_lossy()).filter(|p| on_this_pc(p) && p.is_dir())
}

/// A folder as the desktop calls it (`XDG_VIDEOS_DIR="$HOME/Filme"`): the
/// names follow the person's language.
#[cfg(not(windows))]
fn user_folder(list: &str, key: &str, home: &Path) -> Option<PathBuf> {
    let start = format!("XDG_{key}_DIR=\"");
    let value = list.lines().find_map(|l| l.trim().strip_prefix(&start)?.strip_suffix('"'))?;
    match value.strip_prefix("$HOME") {
        // The home folder itself stands for "there is none".
        Some(rest) => Some(rest.trim_matches('/')).filter(|r| !r.is_empty()).map(|r| home.join(r)),
        None => Some(PathBuf::from(value)).filter(|p| p.is_absolute()),
    }
}

/// One line of `/proc/self/mounts`.
#[cfg(not(windows))]
#[derive(Debug, PartialEq, Eq)]
struct Mount {
    at: PathBuf,
    network: bool,
}

#[cfg(not(windows))]
fn parse_mounts(text: &str) -> Vec<Mount> {
    // Spaces and a few others are written as `\040`.
    let plain = |s: &str| {
        [("\\040", " "), ("\\011", "\t"), ("\\012", "\n"), ("\\134", "\\")]
            .iter()
            .fold(s.to_string(), |s, (code, c)| s.replace(code, c))
    };
    text.lines()
        .filter_map(|line| {
            let mut words = line.split(' ').skip(1);
            let (at, kind) = (words.next()?, words.next()?);
            let network = ["nfs", "nfs4", "cifs", "smb3", "fuse.sshfs", "fuse.rclone", "davfs", "9p"].contains(&kind);
            Some(Mount { at: PathBuf::from(plain(at)), network })
        })
        .collect()
}

/// The mount a path is on: the deepest one above it (the last, when one
/// covers another).
#[cfg(not(windows))]
fn mount_of<'a>(path: &Path, mounts: &'a [Mount]) -> Option<&'a Mount> {
    mounts.iter().filter(|m| path.starts_with(&m.at)).max_by_key(|m| m.at.components().count())
}

/// This computer, then every USB stick and other disk, where desktops put them.
#[cfg(not(windows))]
fn drives(_wait: Duration) -> Vec<FolderEntry> {
    let mounts = std::fs::read_to_string("/proc/self/mounts").unwrap_or_default();
    let mut out = vec![FolderEntry::new("This computer", "/", EntryKind::Drive)];
    out.extend(sticks(&parse_mounts(&mounts)));
    out
}

#[cfg(not(windows))]
fn sticks(mounts: &[Mount]) -> Vec<FolderEntry> {
    let places = ["/media", "/run/media", "/mnt"].map(Path::new);
    let own = |m: &&Mount| !m.network && places.iter().any(|p| m.at.starts_with(p) && m.at != *p);
    let entry = |m: &Mount| Some(FolderEntry::new(m.at.file_name()?.to_str()?, m.at.to_str()?, EntryKind::Drive));
    mounts.iter().filter(own).filter_map(entry).collect()
}

/// The drives with something in them. Every drive is asked at the same time,
/// so one slow drive does not hold up the others; a fixed drive that does not
/// answer in time is listed all the same (it may be waking up).
#[cfg(windows)]
fn drives(wait: Duration) -> Vec<FolderEntry> {
    use crate::icons::windows::{DriveKind, drive_kind, volume_label};
    let system = std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into()).to_ascii_uppercase();
    // A: and B: are skipped: probing an empty floppy drive is slow.
    let found: Vec<(char, DriveKind)> = ('C'..='Z')
        .map(|letter| (letter, drive_kind(Path::new(&format!("{letter}:\\")))))
        .filter(|(_, kind)| *kind != DriveKind::Other)
        .collect();
    let (tx, rx) = channel();
    for &(letter, _) in &found {
        let tx = tx.clone();
        // A drive whose thread does not start counts as one that does not answer.
        let _ = std::thread::Builder::new().name("drive".into()).spawn(move || {
            let root = PathBuf::from(format!("{letter}:\\"));
            let here = root.exists();
            let label = if here { volume_label(&root) } else { None };
            let _ = tx.send((letter, (here, label)));
        });
    }
    drop(tx);
    let until = Instant::now() + wait;
    let mut answers = std::collections::BTreeMap::new();
    while let Ok((letter, answer)) = rx.recv_timeout(until.saturating_duration_since(Instant::now())) {
        answers.insert(letter, answer);
    }
    let named = found.into_iter().filter_map(|(letter, kind)| {
        let (here, label) = answers.remove(&letter).unwrap_or((kind == DriveKind::Fixed, None));
        let (name, kind) = match kind {
            DriveKind::Removable => ("USB stick".to_string(), EntryKind::Usb),
            DriveKind::Disc => ("Disc".to_string(), EntryKind::Drive),
            _ if system.starts_with(letter) => ("This computer".to_string(), EntryKind::Drive),
            _ => (label.unwrap_or_else(|| "Drive".into()), EntryKind::Drive),
        };
        here.then(|| FolderEntry::new(format!("{name} ({letter}:)"), format!("{letter}:\\"), kind))
    });
    named.collect()
}

// ----- with a time limit -----------------------------------------------------------

/// How long the screen waits for a drive.
#[derive(Clone, Copy, Debug)]
pub struct Limits {
    /// The list itself; then [`TOO_SLOW`].
    pub list: Duration,
    /// Counting what is in the folders, on top; no counts when it is not enough.
    pub counts: Duration,
    /// A drive saying whether something is in it.
    pub drive: Duration,
}

impl Default for Limits {
    fn default() -> Limits {
        Limits { list: Duration::from_secs(8), counts: Duration::from_millis(200), drive: Duration::from_millis(1_500) }
    }
}

/// Threads that may wait for a drive at once; past this many the next request
/// is refused instead of adding one that may never end.
const MAX_WAITING: usize = 16;
static WAITING: AtomicUsize = AtomicUsize::new(0);

struct Waiting;

impl Waiting {
    fn start() -> Option<Waiting> {
        let before = WAITING.fetch_add(1, Ordering::SeqCst);
        // Dropping it takes the number back.
        let waiting = Waiting;
        (before < MAX_WAITING).then_some(waiting)
    }
}

impl Drop for Waiting {
    fn drop(&mut self) {
        WAITING.fetch_sub(1, Ordering::SeqCst);
    }
}

/// Runs `work` on a thread of its own and waits at most `limit` for it.
pub fn within<T: Send + 'static>(
    limit: Duration,
    work: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    let waiting = Waiting::start().ok_or(TOO_SLOW)?;
    let (tx, rx) = channel();
    let spawned = std::thread::Builder::new().name("files".into()).spawn(move || {
        let _waiting = waiting;
        let _ = tx.send(work());
    });
    spawned.map_err(|e| format!("Tenfoot could not look there ({e})."))?;
    rx.recv_timeout(limit).unwrap_or_else(|_| Err(TOO_SLOW.into()))
}

/// Lists `path` (`None`: the places) within `limits`, with the number of
/// entries in each folder when that is quick to find out.
pub fn browse_within(
    path: Option<&str>,
    want: BrowseWant,
    last: Option<PathBuf>,
    limits: Limits,
) -> Result<IconsReply, String> {
    let Some(path) = path.filter(|p| !p.is_empty()) else {
        let entries = within(limits.list, move || Ok(places(want, last.as_deref(), limits.drive)))?;
        return Ok(IconsReply::Folder { path: None, parent: None, entries, more: false });
    };
    let dir = local_path(path).filter(|p| on_this_pc(p)).ok_or(NOT_LOCAL)?;
    let mut reply = within(limits.list, move || match leads_to_the_network(&dir) {
        true => Err(NOT_LOCAL.into()),
        false => list(&dir, want),
    })?;
    if let IconsReply::Folder { entries, .. } = &mut reply
        && matches!(want, BrowseWant::Media | BrowseWant::Folder)
    {
        add_counts(entries, want, limits.counts);
    }
    Ok(reply)
}

fn add_counts(entries: &mut [FolderEntry], want: BrowseWant, limit: Duration) {
    let numbered = entries.iter().enumerate();
    let folders: Vec<(usize, PathBuf)> =
        numbered.filter(|(_, e)| e.kind == EntryKind::Folder).map(|(i, e)| (i, PathBuf::from(&e.path))).collect();
    let Some(waiting) = Waiting::start().filter(|_| !folders.is_empty()) else { return };
    let until = Instant::now() + limit;
    let (tx, rx) = channel();
    // No thread: no counts, which is allowed.
    let _ = std::thread::Builder::new().name("files-count".into()).spawn(move || {
        let _waiting = waiting;
        for (i, dir) in folders {
            if Instant::now() >= until || tx.send((i, count(&dir, want, until))).is_err() {
                return;
            }
        }
    });
    while let Ok((i, n)) = rx.recv_timeout(until.saturating_duration_since(Instant::now())) {
        entries[i].items = n;
    }
}

// ----- the last folder ---------------------------------------------------------------

/// `<config>/files.json`: the folder a file was last opened from.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct FilesMemory {
    pub schema: u32,
    pub last_folder: Option<PathBuf>,
}

impl FilesMemory {
    /// A missing or unreadable file is no last folder: it is only a shortcut.
    pub fn load(paths: &ConfigPaths) -> FilesMemory {
        read_json(&paths.files_file()).ok().flatten().unwrap_or_default()
    }

    /// Keeps `folder` when it is a new one.
    pub fn remember(paths: &ConfigPaths, folder: &Path) -> std::io::Result<()> {
        let last = Some(folder.to_path_buf());
        if FilesMemory::load(paths).last_folder == last {
            return Ok(());
        }
        write_json(&paths.files_file(), &FilesMemory { schema: 1, last_folder: last })
    }
}

// ----- pictures for the screen ---------------------------------------------------------

pub const BAD_PICTURE: &str = "This picture could not be shown. The file may be damaged.";
const MAX_PICTURE_BYTES: u64 = 80 << 20;
const MAX_PICTURE_SIDE: u32 = 16_384;
/// Pictures kept in `cache/pictures`: the one shown, its neighbours, a preview.
const KEPT_PICTURES: usize = 8;

/// A picture turned the right way up and no larger than `size`, as a file in
/// `cache/pictures` (the only folder the screen reads a person's pictures from).
pub fn screen_picture(paths: &ConfigPaths, media: &LocalMedia, size: (u32, u32)) -> Result<PathBuf, String> {
    if media.kind != MediaKind::Picture {
        return Err(NOT_MEDIA.into());
    }
    let size = (size.0.clamp(64, 3_840), size.1.clamp(64, 2_160));
    let dir = paths.pictures_cache_dir();
    let out = small_copy(&dir, &media.path, size)?;
    trim_cache(&dir);
    Ok(out)
}

/// Width and height in pixels.
pub(crate) type JpegSize = (u32, u32);

/// Where [`small_copy`] keeps its copy of `picture`; a changed picture gets
/// another name.
pub(crate) fn small_copy_path(dir: &Path, picture: &Path, size: JpegSize) -> Option<PathBuf> {
    Some(dir.join(cache_name(picture, &std::fs::metadata(picture).ok()?, size)))
}

/// A JPEG of `picture` in `dir`, turned the right way up and no larger than
/// `size`; the one that is there already when the picture has not changed.
pub(crate) fn small_copy(dir: &Path, picture: &Path, size: JpegSize) -> Result<PathBuf, String> {
    use std::io::Read;
    let file = std::fs::File::open(picture).map_err(|_| FILE_GONE)?;
    let meta = file.metadata().map_err(|_| FILE_GONE)?;
    if meta.len() > MAX_PICTURE_BYTES {
        return Err("This picture is too large to show (more than 80 MB).".into());
    }
    let out = dir.join(cache_name(picture, &meta, size));
    if out.is_file() {
        return Ok(out);
    }
    let mut bytes = Vec::new();
    file.take(MAX_PICTURE_BYTES).read_to_end(&mut bytes).map_err(|_| FILE_GONE)?;
    let picture = decode(&bytes).ok_or(BAD_PICTURE)?;
    drop(bytes);
    let picture = if picture.width() > size.0 || picture.height() > size.1 {
        picture.resize(size.0, size.1, image::imageops::FilterType::Triangle)
    } else {
        picture
    };
    let mut jpeg = std::io::Cursor::new(Vec::new());
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, 90)
        .encode_image(&on_black(&picture))
        .map_err(|_| BAD_PICTURE)?;
    let not_kept = |e: std::io::Error| format!("The picture could not be made ready ({e}).");
    std::fs::create_dir_all(dir).map_err(not_kept)?;
    let temp = out.with_extension("tmp");
    std::fs::write(&temp, jpeg.into_inner()).and_then(|()| std::fs::rename(&temp, &out)).map_err(|e| {
        let _ = std::fs::remove_file(&temp);
        not_kept(e)
    })?;
    Ok(out)
}

fn decode(bytes: &[u8]) -> Option<image::DynamicImage> {
    use image::ImageDecoder;
    let mut reader = image::ImageReader::new(std::io::Cursor::new(bytes)).with_guessed_format().ok()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(MAX_PICTURE_SIDE);
    limits.max_image_height = Some(MAX_PICTURE_SIDE);
    limits.max_alloc = Some(400 << 20);
    reader.limits(limits);
    let mut decoder = reader.into_decoder().ok()?;
    let turned = decoder.orientation().ok();
    let mut picture = image::DynamicImage::from_decoder(decoder).ok()?;
    if let Some(turned) = turned {
        picture.apply_orientation(turned);
    }
    Some(picture)
}

/// The viewer's background is black: see-through parts show it.
fn on_black(picture: &image::DynamicImage) -> image::RgbImage {
    if !picture.color().has_alpha() {
        return picture.to_rgb8();
    }
    let rgba = picture.to_rgba8();
    image::RgbImage::from_fn(rgba.width(), rgba.height(), |x, y| {
        let [r, g, b, a] = rgba.get_pixel(x, y).0;
        image::Rgb([r, g, b].map(|c| (u16::from(c) * u16::from(a) / 255) as u8))
    })
}

fn cache_name(path: &Path, meta: &std::fs::Metadata, size: (u32, u32)) -> String {
    use sha2::{Digest, Sha256};
    let changed = meta.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok());
    let key = format!("{}|{}|{changed:?}|{size:?}", path.to_string_lossy(), meta.len());
    let hash: String = Sha256::digest(key.as_bytes()).iter().take(8).map(|b| format!("{b:02x}")).collect();
    format!("file-{hash}.jpg")
}

/// Keeps the newest [`KEPT_PICTURES`] of Tenfoot's own copies.
fn trim_cache(dir: &Path) {
    let Ok(read) = std::fs::read_dir(dir) else { return };
    let mut ours: Vec<_> = read
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().starts_with("file-"))
        .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path())))
        .collect();
    ours.sort();
    let extra = ours.len().saturating_sub(KEPT_PICTURES);
    for (_, path) in &ours[..extra] {
        let _ = std::fs::remove_file(path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Folder {
            let dir = std::env::temp_dir().join(format!("tenfoot-files-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            Folder(dir)
        }
        fn file(&self, name: &str, bytes: &[u8]) -> String {
            let path = self.0.join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, bytes).unwrap();
            path.to_string_lossy().into_owned()
        }
        fn text(&self) -> String {
            self.0.to_string_lossy().into_owned()
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[cfg(not(windows))]
    #[test]
    fn sticks_are_listed_and_the_network_is_not_this_pc() {
        let mounts = parse_mounts(
            "/dev/sda1 / ext4 rw 0 0\n/dev/sdb1 /media/tv/MY\\040STICK vfat rw 0 0\n\
             //nas/films /mnt/nas cifs rw 0 0\ntmpfs /run tmpfs rw 0 0\n",
        );
        let found = sticks(&mounts);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].name, "MY STICK");
        let network = |p: &str| mount_of(Path::new(p), &mounts).unwrap().network;
        assert!(network("/mnt/nas/a.mp4"));
        assert!(!network("/mnt/other") && !network("/media/tv/MY STICK/a.mp4"));
    }

    #[cfg(not(windows))]
    #[test]
    fn folders_have_the_desktops_names() {
        let list =
            "# a comment\nXDG_VIDEOS_DIR=\"$HOME/Filme\"\nXDG_MUSIC_DIR=\"/data/music\"\nXDG_PICTURES_DIR=\"$HOME/\"\n";
        let folder = |key| user_folder(list, key, Path::new("/home/tv"));
        assert_eq!(folder("VIDEOS"), Some("/home/tv/Filme".into()));
        assert_eq!(folder("MUSIC"), Some("/data/music".into()));
        assert_eq!(folder("PICTURES"), None);
        assert_eq!(folder("DOWNLOAD"), None);
    }

    #[cfg(windows)]
    #[test]
    fn only_full_paths_on_a_drive_are_local() {
        for good in [
            r"C:\a.mp4",
            r"e:\Holiday 2026\100% fun; [x] & y.mkv",
            r"E:\",
            r"D:\--script=x.mp4",
            r"D:\ä\日本.mp3",
            r"C:\Console\common.mp4",
        ] {
            assert_eq!(local_path(good), Some(PathBuf::from(good)), "{good}");
        }
        for bad in [
            "",
            "a.mp4",
            r"folder\a.mp4",
            r"\a.mp4",
            "C:a.mp4",
            "C:",
            "C:/a.mp4",
            r"C:\\a.mp4",
            r"\\server\share\a.mp4",
            "//server/share/a.mp4",
            r"\\?\C:\a.mp4",
            r"\\?\UNC\server\share\a.mp4",
            r"\\.\C:\a.mp4",
            r"\\.\PhysicalDrive0",
            "https://a.example/a.mp4",
            "file:///C:/a.mp4",
            r"edl://C:\a.mp4",
            "av://lavfi:sine",
            "--script=evil.lua",
            r"C:\a.mp4:hidden",
            r"C:\a\..\b.mp4",
            r"C:\.\b.mp4",
            r"C:\NUL",
            r"C:\con.mp4",
            r"C:\x\COM1.mp4",
            r"C:\x\lpt9",
            r"C:\aux .mp4",
            r"C:\COM¹.mp4",
            "C:\\a\n.mp4",
            "C:\\a\0.mp4",
            r"C:\a*.mp4",
            r#"C:\a".mp4"#,
        ] {
            assert_eq!(local_path(bad), None, "{bad:?}");
        }
        assert_eq!(local_path(&format!(r"C:\{}", "x".repeat(5_000))), None);
    }

    #[test]
    fn only_files_that_are_there_and_of_a_known_kind_are_media() {
        let d = Folder::new("media");
        let media = LocalMedia::check(&d.file("--fs film.mkv", b"\x1a\x45\xdf\xa3data")).unwrap();
        assert_eq!((media.kind(), media.name().as_str()), (MediaKind::Video, "--fs film.mkv"));
        assert_eq!(LocalMedia::check(&d.file("Song.MP3", b"ID3")).unwrap().kind(), MediaKind::Music);
        assert_eq!(LocalMedia::check(&d.file("a.jpg", b"x")).unwrap().kind(), MediaKind::Picture);
        for name in
            ["list.m3u", "list.m3u8", "list.pls", "a.cue", "a.edl", "run.exe", "a.lnk", "a.url", "notes", "a.iso"]
        {
            assert_eq!(LocalMedia::check(&d.file(name, b"x")), Err(NOT_MEDIA.into()), "{name}");
        }
        assert_eq!(LocalMedia::check(&d.0.join("gone.mp4").to_string_lossy()), Err(FILE_GONE.into()));
        std::fs::create_dir(d.0.join("folder.mp4")).unwrap();
        assert_eq!(LocalMedia::check(&d.0.join("folder.mp4").to_string_lossy()), Err(NOT_MEDIA.into()));
        for bad in [r"\\server\share\a.mp4", "https://a.example/a.mp4", "a.mp4"] {
            assert_eq!(LocalMedia::check(bad), Err(NOT_LOCAL.into()), "{bad}");
        }
    }

    #[test]
    fn a_playlist_under_another_name_is_refused() {
        let d = Folder::new("playlists");
        for (i, text) in [
            "#EXTM3U\nhttp://a.example/x",
            "\u{feff}#EXTM3U\n",
            "\r\n [playlist]\nFile1=x",
            "[Reference]\nRef1=x",
            "# mpv EDL v0\nx",
            "ffconcat version 1.0\n",
            "<ASX version=\"3\">",
            "http://a.example/live",
        ]
        .into_iter()
        .enumerate()
        {
            let path = d.file(&format!("{i}.mp4"), text.as_bytes());
            assert_eq!(LocalMedia::check(&path), Err(PLAYLIST.into()), "{text:?}");
        }
        assert!(LocalMedia::check(&d.file("empty.mp3", b"")).is_ok(), "the player says what is wrong with it");
    }

    fn entries(reply: &IconsReply) -> &[FolderEntry] {
        let IconsReply::Folder { entries, .. } = reply else { panic!("{reply:?}") };
        entries
    }

    fn names(reply: &IconsReply) -> Vec<&str> {
        entries(reply).iter().map(|e| e.name.as_str()).collect()
    }

    /// A slow test PC still counts.
    fn patient() -> Limits {
        Limits { counts: Duration::from_secs(10), ..Limits::default() }
    }

    #[test]
    fn a_folder_lists_folders_then_media_with_sizes_and_counts() {
        let d = Folder::new("list");
        for f in ["Part 10.mkv", "part 2.mp4", "song.flac", "beach.jpg", "notes.txt", ".hidden.mp4", "desktop.ini"] {
            d.file(f, b"12345");
        }
        for f in ["Trips/a.mp4", "Trips/b.txt", "Trips/More/c.mp3"] {
            d.file(f, b"x");
        }
        let reply = browse_within(Some(&d.text()), BrowseWant::Media, None, patient()).unwrap();
        assert_eq!(names(&reply), ["Trips", "beach.jpg", "part 2.mp4", "Part 10.mkv", "song.flac"]);
        let list = entries(&reply);
        assert_eq!(list[0].items, Some(2), "a folder and a video");
        assert_eq!((list[1].kind, list[1].size), (EntryKind::Picture, Some(5)));
        assert_eq!((list[2].kind, list[4].kind), (EntryKind::Video, EntryKind::Music));
        let reply = browse_within(Some(&d.text()), BrowseWant::Folder, None, patient()).unwrap();
        assert_eq!(names(&reply), ["Trips"]);
        assert_eq!(entries(&reply)[0].items, Some(2));
    }

    #[cfg(windows)]
    #[test]
    fn hidden_and_system_entries_are_left_out() {
        let d = Folder::new("hidden");
        for (name, flag) in [("hidden.mp4", "+h"), ("system.mp4", "+s"), ("plain.mp4", "-h")] {
            let path = d.file(name, b"x");
            assert!(std::process::Command::new("attrib").args([flag, &path]).status().unwrap().success());
        }
        assert_eq!(names(&list(&d.0, BrowseWant::Media).unwrap()), ["plain.mp4"]);
    }

    #[test]
    fn a_large_folder_is_cut_short_and_says_so() {
        let d = Folder::new("large");
        for i in 0..MAX_ENTRIES + 5 {
            d.file(&format!("{i}.mp3"), b"");
        }
        let IconsReply::Folder { entries, more, .. } = list(&d.0, BrowseWant::Media).unwrap() else { panic!() };
        assert!(more);
        assert_eq!((entries.len(), entries[399].name.as_str()), (MAX_ENTRIES, "399.mp3"));
    }

    #[test]
    fn a_drive_pulled_out_and_a_slow_one_give_a_plain_message() {
        let d = Folder::new("gone");
        let gone = d.0.join("stick").to_string_lossy().into_owned();
        assert_eq!(browse_within(Some(&gone), BrowseWant::Media, None, Limits::default()), Err(NOT_HERE.into()));
        let slow = within(Duration::from_millis(20), || {
            std::thread::sleep(Duration::from_millis(300));
            Ok(())
        });
        assert_eq!(slow, Err(TOO_SLOW.into()));
        for network in [r"\\server\share", "https://a.example/", "relative"] {
            let reply = browse_within(Some(network), BrowseWant::Media, None, Limits::default());
            assert_eq!(reply, Err(NOT_LOCAL.into()), "{network}");
        }
    }

    #[test]
    fn places_have_the_drives_and_the_last_folder_while_it_is_there() {
        let d = Folder::new("places");
        let found = |last: &Path| places(BrowseWant::Media, Some(last), Duration::from_secs(2));
        let with = found(&d.0);
        assert_eq!((with[0].name.as_str(), with[0].place), ("Last folder", Some(Place::Last)));
        assert!(with.iter().any(|e| e.kind == EntryKind::Drive));
        assert!(found(&d.0.join("gone")).iter().all(|e| e.place != Some(Place::Last)));
        let paths = ConfigPaths::new(&d.0);
        assert_eq!(FilesMemory::load(&paths).last_folder, None);
        FilesMemory::remember(&paths, &d.0).unwrap();
        assert_eq!(FilesMemory::load(&paths).last_folder, Some(d.0.clone()));
    }

    #[test]
    fn a_picture_is_shrunk_into_the_cache_and_the_cache_stays_small() {
        let d = Folder::new("pictures");
        let paths = ConfigPaths::new(d.0.join("config"));
        for i in 0..KEPT_PICTURES + 3 {
            let path = d.0.join(format!("{i}.png"));
            image::RgbaImage::from_pixel(400, 100 + i as u32, image::Rgba([200, 10, 10, 128])).save(&path).unwrap();
            let before = std::fs::read(&path).unwrap();
            let media = LocalMedia::check(&path.to_string_lossy()).unwrap();
            let out = screen_picture(&paths, &media, (200, 200)).unwrap();
            let shown = image::open(&out).unwrap().to_rgb8();
            assert_eq!(shown.width(), 200);
            assert!((90..112).contains(&shown.get_pixel(50, 20).0[0]), "see-through over black");
            assert_eq!(screen_picture(&paths, &media, (200, 200)), Ok(out), "made once");
            assert_eq!(std::fs::read(&path).unwrap(), before, "the file itself is left alone");
        }
        assert_eq!(std::fs::read_dir(paths.pictures_cache_dir()).unwrap().count(), KEPT_PICTURES);
        let broken = LocalMedia::check(&d.file("broken.jpg", b"not a picture")).unwrap();
        assert_eq!(screen_picture(&paths, &broken, (200, 200)), Err(BAD_PICTURE.into()));
    }
}
