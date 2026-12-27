//! The file browser every screen shares (owner, 9 December 2026: "keep the
//! coding easy and flat"): the Files screen, and the picker (`core::picker`)
//! that asks for a program, a picture or a folder. Folder by folder with the
//! remote: the places first (Videos, Music, drives and USB sticks; the Start
//! menu for programs), Up one folder, and the entries. The daemon lists each
//! folder (`icons {request: browse}`, answered by `icons {reply: folder}`); in
//! offline mode [`sample_folder`] stands in, reading nothing.
//!
//! The look is one Slint component, `FileBrowser` in ui/core/browser.slint,
//! fed [`FileBrowser::data`].

use std::path::Path;
use std::rc::Rc;

use launcher_core::icons::requests::{BrowseWant, EntryKind, FolderEntry, MAX_ENTRIES, Place};
use launcher_core::protocol::{IconsReply, IconsRequest};
use slint::{Model, ModelRc, VecModel};

use crate::{BrowserData, BrowserEntry};

/// A folder the daemon listed; no `path`: the places.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Folder {
    pub path: Option<String>,
    /// Where Up goes: `Some("")` is the places; `None`: no Up (the places).
    pub parent: Option<String>,
    pub entries: Vec<FolderEntry>,
    /// More entries than the daemon lists.
    pub more: bool,
}

/// What OK on an entry means.
#[derive(Clone, Debug, PartialEq)]
pub enum Chosen {
    /// A folder, drive or USB stick: ask for it ([`FileBrowser::ask`]).
    Open(Option<String>),
    /// A file of the kind asked for: the screen uses it.
    File(FolderEntry),
}

/// The answer to a `browse` request, once applied.
#[derive(Clone, Debug, PartialEq)]
pub enum Answer {
    /// A folder is shown; the focus goes to [`FileBrowser::first_focus`].
    Shown,
    /// The daemon could not list it: say this.
    Failed(String),
}

/// Where the focus goes when a folder arrives.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum First {
    Up,
    /// An entry: the folder one came up from, else the first one.
    Entry(usize),
    /// Nothing to focus in the browser (an empty place): the screen decides.
    Nothing,
}

/// Rows drawn at first, and added as the focus nears their end: a folder of
/// hundreds of files does not build hundreds of rows at once.
const STEP: usize = 60;
const NEAR: usize = 12;

pub struct FileBrowser {
    want: BrowseWant,
    open: bool,
    /// `None` until the first answer ("Looking…"). The folder before stays
    /// on screen while the next one is looked for.
    folder: Option<Folder>,
    /// The folder asked for and not answered yet (`Some(None)`: the places).
    asked: Option<Option<String>>,
    /// The folder one came up from.
    came_from: Option<String>,
    /// The place that was opened: Up from it is the places again. The last
    /// folder used is no such place: the folders above it can be opened.
    root: Option<String>,
    /// The rows drawn so far.
    rows: Rc<VecModel<BrowserEntry>>,
    /// The song that plays (its row says so).
    playing: Option<String>,
}

impl Default for FileBrowser {
    fn default() -> FileBrowser {
        FileBrowser {
            want: BrowseWant::Picture,
            open: false,
            folder: None,
            asked: None,
            came_from: None,
            root: None,
            rows: Rc::default(),
            playing: None,
        }
    }
}

impl FileBrowser {
    pub fn is_open(&self) -> bool {
        self.open
    }

    pub fn want(&self) -> BrowseWant {
        self.want
    }

    pub fn folder(&self) -> Option<&Folder> {
        self.folder.as_ref()
    }

    pub fn entry_at(&self, index: usize) -> Option<&FolderEntry> {
        self.folder.as_ref()?.entries.get(index)
    }

    /// The daemon was asked and has not answered.
    pub fn waiting(&self) -> bool {
        self.asked.is_some()
    }

    /// Where the browser is, or is going (`None`: the places).
    pub fn here(&self) -> Option<&str> {
        match &self.asked {
            Some(path) => path.as_deref(),
            None => self.folder.as_ref()?.path.as_deref(),
        }
    }

    /// Opens the browser for this kind of file, at the places.
    pub fn start(&mut self, want: BrowseWant) -> IconsRequest {
        self.want = want;
        self.folder = None;
        self.came_from = None;
        self.ask(None)
    }

    /// Asks for a folder (`None`: the places).
    pub fn ask(&mut self, path: Option<String>) -> IconsRequest {
        if self.here().is_none() {
            let place = self.folder.as_ref().and_then(|f| f.entries.iter().find(|e| Some(&e.path) == path.as_ref()));
            self.root = place.filter(|e| e.place != Some(Place::Last)).map(|e| e.path.clone());
        }
        self.open = true;
        self.came_from = None;
        self.asked = Some(path.clone());
        IconsRequest::Browse { path, want: self.want }
    }

    /// Opens a place of another list of places (the Files screen's column).
    pub fn open_place(&mut self, want: BrowseWant, place: &FolderEntry) -> IconsRequest {
        self.want = want;
        self.folder = None;
        let request = self.ask(Some(place.path.clone()));
        self.root = (place.place != Some(Place::Last)).then(|| place.path.clone());
        request
    }

    /// Asks for the places again; the old ones stay until the answer.
    pub fn refresh(&mut self) -> IconsRequest {
        self.asked = Some(None);
        IconsRequest::Browse { path: None, want: self.want }
    }

    /// Where Up goes from here: `Some("")` is the places. Known while the
    /// folder is still looked for, so Back works then too.
    pub fn parent(&self) -> Option<String> {
        let here = self.here()?;
        if self.root.as_deref() == Some(here) {
            return Some(String::new());
        }
        match &self.folder {
            Some(f) if f.path.as_deref() == Some(here) && f.parent.is_some() => f.parent.clone(),
            _ => Some(above(here)),
        }
    }

    /// The request for the folder above, if there is one; the focus will be
    /// on the folder one came from.
    pub fn up(&mut self) -> Option<IconsRequest> {
        let parent = self.parent()?;
        let from = self.here().map(str::to_owned);
        let request = self.ask(Some(parent).filter(|p| !p.is_empty()));
        self.came_from = from;
        Some(request)
    }

    pub fn close(&mut self) {
        *self = FileBrowser { want: self.want, playing: self.playing.take(), ..FileBrowser::default() };
    }

    pub fn show(&mut self, folder: Folder) {
        self.open = true;
        self.asked = None;
        self.folder = Some(folder);
        self.rows = Rc::default();
        let first = match self.first_focus() {
            First::Entry(i) => i,
            _ => 0,
        };
        self.grow(first);
    }

    /// Draws more rows when entry `near` is close to the last one drawn.
    pub fn grow(&mut self, near: usize) -> bool {
        let Some(folder) = &self.folder else { return false };
        let (drawn, all) = (self.rows.row_count(), folder.entries.len());
        if drawn >= all || near + NEAR < drawn {
            return false;
        }
        let until = (near + STEP).min(all);
        self.rows.extend(folder.entries[drawn..until].iter().map(|e| self.entry(e)));
        true
    }

    /// The row of entry `index` (the picker draws its own window of them).
    pub fn row(&self, index: usize) -> Option<BrowserEntry> {
        self.entry_at(index).map(|e| self.entry(e))
    }

    /// The daemon's answer. `None`: not for the browser (closed, another
    /// folder than the one asked for, or another reply).
    pub fn reply(&mut self, reply: &IconsReply) -> Option<Answer> {
        if !self.open {
            return None;
        }
        match reply {
            IconsReply::Folder { path, parent, entries, more } if self.asked.as_ref() == Some(path) => {
                self.show(Folder { path: path.clone(), parent: parent.clone(), entries: entries.clone(), more: *more });
                Some(Answer::Shown)
            }
            IconsReply::Failed { message, .. } => {
                // Shown as an empty folder, so Up and Back still work.
                let path = self.asked.take()?;
                let parent = path.as_deref().map(above);
                self.show(Folder { path, parent, ..Folder::default() });
                Some(Answer::Failed(message.clone()))
            }
            _ => None,
        }
    }

    /// OK on entry `index`.
    pub fn choose(&self, index: usize) -> Option<Chosen> {
        let e = self.entry_at(index)?;
        let place = matches!(e.kind, EntryKind::Folder | EntryKind::Drive | EntryKind::Usb);
        Some(if place { Chosen::Open(Some(e.path.clone())) } else { Chosen::File(e.clone()) })
    }

    pub fn first_focus(&self) -> First {
        let Some(f) = &self.folder else { return First::Nothing };
        let from = self.came_from.as_ref().and_then(|from| f.entries.iter().position(|e| e.path == *from));
        match from {
            Some(i) => First::Entry(i),
            None if self.parent().is_some() => First::Up,
            None if !f.entries.is_empty() => First::Entry(0),
            None => First::Nothing,
        }
    }

    /// The song that plays; true when a row changes with it.
    pub fn set_playing(&mut self, path: Option<&str>) -> bool {
        if self.playing.as_deref() == path {
            return false;
        }
        self.playing = path.map(str::to_owned);
        for i in 0..self.rows.row_count() {
            if let (Some(new), Some(old)) = (self.row(i), self.rows.row_data(i))
                && new != old
            {
                self.rows.set_row_data(i, new);
            }
        }
        self.open
    }

    pub fn playing(&self) -> Option<&str> {
        self.playing.as_deref()
    }

    /// What the Slint `FileBrowser` shows.
    pub fn data(&self) -> BrowserData {
        let Some(folder) = &self.folder else { return BrowserData::default() };
        let place = match (&folder.path, self.want) {
            _ if self.waiting() => "Looking…".into(),
            (Some(p), _) => format!("Looking in: {p}"),
            (None, BrowseWant::Picture) => "Where is the picture?".into(),
            (None, BrowseWant::Program) => "Where is the program?".into(),
            (None, BrowseWant::Folder) => "Where is the folder?".into(),
            (None, BrowseWant::Media) => "Where do you want to look?".into(),
        };
        let note = match self.want {
            BrowseWant::Picture => "Only photos and pictures are shown. A folder opens when you press OK.",
            BrowseWant::Program => {
                "Only programs (.exe) and shortcuts (.lnk) are shown. A folder opens when you press OK."
            }
            BrowseWant::Folder => "Open a folder with OK, then press “Use this folder”.",
            BrowseWant::Media => "Videos, music and pictures are shown. A folder opens when you press OK.",
        };
        let empty = match self.want {
            _ if !folder.entries.is_empty() => "",
            BrowseWant::Picture => "No pictures in this folder.",
            BrowseWant::Program => "No programs in this folder.",
            BrowseWant::Folder => "No folders inside this one.",
            BrowseWant::Media => "No videos, music or pictures in this folder.",
        };
        let path = match &folder.path {
            Some(p) if !self.waiting() => p.as_str(),
            _ => "",
        };
        BrowserData {
            loaded: true,
            place: place.into(),
            path: path.into(),
            note: note.into(),
            up: self.parent().is_some(),
            entries: ModelRc::from(self.rows.clone()),
            empty: empty.into(),
            more: folder.more,
        }
    }

    fn entry(&self, e: &FolderEntry) -> BrowserEntry {
        let plays = self.playing.as_deref() == Some(e.path.as_str());
        let value = match e.items {
            _ if plays => "Playing".into(),
            Some(n) => items_text(n),
            None => e.size.map(size_text).unwrap_or_default(),
        };
        let action = match (self.want, e.kind) {
            (_, EntryKind::Folder | EntryKind::Drive | EntryKind::Usb) => "open",
            (BrowseWant::Media, EntryKind::Picture) => "show",
            (BrowseWant::Media, _) if plays => "stop",
            (BrowseWant::Media, _) => "play",
            (BrowseWant::Program, _) => "choose",
            _ => "use",
        };
        let what = if value.is_empty() { e.name.clone() } else { format!("{}, {value}", e.name) };
        BrowserEntry {
            icon: icon(e).into(),
            name: e.name.as_str().into(),
            value: value.into(),
            label: format!("{}, {}. Press OK to {action} it.", what, kind_name(e)).into(),
            detail: format!("{what}. OK {action}s it.").into(),
        }
    }
}

fn kind_name(e: &FolderEntry) -> &'static str {
    match e.kind {
        EntryKind::Program if e.name.to_ascii_lowercase().ends_with(".lnk") => "shortcut",
        EntryKind::Program => "program",
        EntryKind::Picture => "picture",
        EntryKind::Video => "video",
        EntryKind::Music => "music",
        EntryKind::Usb => "USB stick",
        EntryKind::Drive => "drive",
        EntryKind::Folder => "folder",
    }
}

/// The name of an entry's drawing (ui/core/files).
pub fn icon(e: &FolderEntry) -> &'static str {
    match (e.place, e.kind) {
        (Some(Place::Last), _) => "last",
        (Some(Place::Videos), _) | (_, EntryKind::Video) => "video",
        (Some(Place::Music), _) | (_, EntryKind::Music) => "music",
        (Some(Place::Pictures), _) | (_, EntryKind::Picture) => "picture",
        (Some(Place::Downloads), _) => "download",
        (_, EntryKind::Program) => "program",
        (_, EntryKind::Usb) => "usb",
        (_, EntryKind::Drive) => "drive",
        (_, EntryKind::Folder) => "folder",
    }
}

fn items_text(n: u32) -> String {
    match n {
        0 => "Empty".into(),
        1 => "1 item".into(),
        n if n as usize >= MAX_ENTRIES => format!("{MAX_ENTRIES} or more"),
        n => format!("{n} items"),
    }
}

/// "2.3 GB": three figures at most, as Windows counts (1024).
pub fn size_text(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["bytes", "KB", "MB", "GB", "TB"];
    let (mut size, mut unit) = (bytes as f64, 0);
    while size >= 999.5 && unit + 1 < UNITS.len() {
        size /= 1024.0;
        unit += 1;
    }
    let digits = usize::from(unit > 0 && size < 9.95);
    format!("{size:.digits$} {}", UNITS[unit])
}

/// The last part of a path, for a heading ("Holiday", or "E:\" itself).
pub fn folder_name(path: &str) -> String {
    if let Some((_, name)) = sample_split(path) {
        return if name.is_empty() { path.to_owned() } else { name.to_owned() };
    }
    Path::new(path).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| path.to_owned())
}

/// The folder above, "" for a drive or the top folder.
fn above(path: &str) -> String {
    match sample_split(path) {
        Some((_, "")) => String::new(),
        Some((folder, _)) => folder.to_owned(),
        None => Path::new(path).parent().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default(),
    }
}

/// The made-up folders are a Windows PC's on every system, but only Windows'
/// own `Path` can take `E:\Holiday` apart: the folder (`E:\`) and the name.
/// `None` for this system's own paths.
fn sample_split(path: &str) -> Option<(&str, &str)> {
    if cfg!(windows) || path.as_bytes().get(1..3) != Some(br":\") {
        return None;
    }
    let at = path.rfind('\\')?;
    Some((&path[..if at == 2 { 3 } else { at }], &path[at + 1..]))
}

/// The offline link's folders (tests, screenshots): nothing on disk is read,
/// every name is made up.
pub fn sample_folder(want: BrowseWant, path: Option<&str>) -> Folder {
    let entry = |name: &str, path: &str, kind| FolderEntry::new(name, path, kind);
    let usb = || entry("USB stick (E:)", r"E:\", EntryKind::Usb);
    match (want, path) {
        (BrowseWant::Program, path) => {
            let start = r"C:\Sample\Start Menu";
            match path {
                None => Folder {
                    entries: vec![
                        entry("Start menu", start, EntryKind::Folder),
                        entry("This PC (C:)", r"C:\", EntryKind::Drive),
                    ],
                    ..Folder::default()
                },
                Some(p) if p == start => Folder {
                    path: Some(start.into()),
                    parent: Some(String::new()),
                    entries: vec![
                        entry("Games", r"C:\Sample\Start Menu\Games", EntryKind::Folder),
                        entry("Notepad.lnk", r"C:\Sample\Start Menu\Notepad.lnk", EntryKind::Program),
                    ],
                    more: false,
                },
                Some(p) => Folder {
                    path: Some(p.into()),
                    parent: Some(start.into()),
                    entries: vec![entry("Solitaire.lnk", &format!(r"{p}\Solitaire.lnk"), EntryKind::Program)],
                    more: false,
                },
            }
        }
        (BrowseWant::Picture, None) => Folder {
            entries: vec![
                FolderEntry {
                    place: Some(Place::Pictures),
                    ..entry("Pictures", r"C:\Sample\Pictures", EntryKind::Folder)
                },
                usb(),
            ],
            ..Folder::default()
        },
        (BrowseWant::Picture, Some(p)) => Folder {
            path: Some(p.into()),
            parent: Some(String::new()),
            entries: vec![
                entry("Holiday", &under(p, "Holiday"), EntryKind::Folder),
                FolderEntry { size: Some(2_516_582), ..entry("beach.jpg", &under(p, "beach.jpg"), EntryKind::Picture) },
            ],
            more: false,
        },
        (BrowseWant::Media | BrowseWant::Folder, None) => {
            let own = |name: &str, place| FolderEntry {
                place: Some(place),
                ..entry(name, &format!(r"C:\Sample\{name}"), EntryKind::Folder)
            };
            Folder {
                entries: vec![
                    FolderEntry { path: r"E:\Holiday".into(), ..own("Last folder", Place::Last) },
                    own("Videos", Place::Videos),
                    own("Music", Place::Music),
                    own("Pictures", Place::Pictures),
                    own("Downloads", Place::Downloads),
                    entry("This PC (C:)", r"C:\", EntryKind::Drive),
                    entry("Media (D:)", r"D:\", EntryKind::Drive),
                    usb(),
                ],
                ..Folder::default()
            }
        }
        (want, Some(p)) => Folder {
            path: Some(p.into()),
            parent: Some(above(p)),
            entries: sample_media(p).into_iter().filter(|e| want == BrowseWant::Media || is_folder(e)).collect(),
            more: false,
        },
    }
}

fn is_folder(e: &FolderEntry) -> bool {
    e.kind == EntryKind::Folder
}

/// Not `Path::join`: the made-up folders are a Windows PC's on every system.
fn under(folder: &str, name: &str) -> String {
    format!(r"{}\{name}", folder.trim_end_matches('\\'))
}

fn sample_media(p: &str) -> Vec<FolderEntry> {
    let folder =
        |name: &str, n| FolderEntry { items: Some(n), ..FolderEntry::new(name, under(p, name), EntryKind::Folder) };
    let file = |name: &str, kind, mb: f64| FolderEntry {
        size: Some((mb * 1_048_576.0) as u64),
        ..FolderEntry::new(name, under(p, name), kind)
    };
    if p.ends_with("Empty folder") {
        return Vec::new();
    }
    if p.ends_with("Holiday") {
        return vec![
            folder("Day 1 - The coast", 24),
            folder("Day 2 - The mountains", 31),
            folder("Empty folder", 0),
            file("Balcony.jpg", EntryKind::Picture, 3.1),
            file("Beach at sunset.jpg", EntryKind::Picture, 4.2),
            file("Boat trip.mp4", EntryKind::Video, 840.0),
            file("Evening song.mp3", EntryKind::Music, 6.4),
            file("Harbour.jpg", EntryKind::Picture, 2.8),
            file("Road trip.mkv", EntryKind::Video, 2355.0),
        ];
    }
    if p.ends_with("Music") {
        return vec![
            folder("Evening", 12),
            folder("Road songs", 18),
            file("First light.flac", EntryKind::Music, 28.0),
            file("Slow river.mp3", EntryKind::Music, 7.9),
        ];
    }
    vec![
        folder("Family", 46),
        folder("Films", 18),
        folder("Holiday", 9),
        folder("Music", 4),
        file("Garden.jpg", EntryKind::Picture, 2.2),
        file("Garden tour.mp4", EntryKind::Video, 312.0),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn answered(b: &mut FileBrowser, folder: Folder) -> Option<Answer> {
        b.reply(&IconsReply::Folder { path: folder.path, parent: folder.parent, entries: folder.entries, more: false })
    }

    #[test]
    fn a_folder_opens_and_up_goes_back_to_the_folder_one_came_from() {
        let mut b = FileBrowser::default();
        assert_eq!(b.start(BrowseWant::Picture), IconsRequest::Browse { path: None, want: BrowseWant::Picture });
        assert!(!b.data().loaded, "Looking… until the daemon answers");
        assert_eq!(answered(&mut b, sample_folder(BrowseWant::Picture, None)), Some(Answer::Shown));
        assert_eq!(b.first_focus(), First::Entry(0), "the places have no Up");
        assert!(b.up().is_none());
        let usb = Some(r"E:\".to_string());
        assert_eq!(b.choose(1), Some(Chosen::Open(usb.clone())));
        b.ask(usb.clone());
        assert!(b.data().loaded && b.waiting(), "the folder before stays while the next is looked for");
        answered(&mut b, sample_folder(BrowseWant::Picture, usb.as_deref()));
        assert_eq!(b.first_focus(), First::Up);
        assert_eq!(b.up(), Some(IconsRequest::Browse { path: None, want: BrowseWant::Picture }), "\"\" is the places");
        answered(&mut b, sample_folder(BrowseWant::Picture, None));
        assert_eq!(b.first_focus(), First::Entry(1), "on the stick again");
    }

    #[test]
    fn up_from_a_place_is_the_places_but_the_last_folder_goes_on_up() {
        let mut b = FileBrowser::default();
        b.start(BrowseWant::Media);
        answered(&mut b, sample_folder(BrowseWant::Media, None));
        b.ask(Some(r"C:\Sample\Videos".into()));
        answered(&mut b, sample_folder(BrowseWant::Media, Some(r"C:\Sample\Videos")));
        assert_eq!(b.parent().as_deref(), Some(""));
        b.up();
        answered(&mut b, sample_folder(BrowseWant::Media, None));
        assert_eq!(b.first_focus(), First::Entry(1));
        b.ask(Some(r"E:\Holiday".into()));
        assert_eq!(b.parent().as_deref(), Some(r"E:\"), "the last folder");
    }

    #[test]
    fn a_large_folder_draws_its_rows_as_the_focus_comes_near() {
        let mut b = FileBrowser::default();
        b.start(BrowseWant::Media);
        let file = |i| FolderEntry::new(format!("{i}.mp4"), format!(r"D:\{i}.mp4"), EntryKind::Video);
        b.show(Folder { path: Some(r"D:\".into()), parent: None, entries: (0..400).map(file).collect(), more: true });
        assert_eq!(b.data().entries.row_count(), STEP);
        assert!(!b.grow(10));
        assert!(b.grow(STEP - NEAR));
        assert_eq!(b.data().entries.row_count(), 2 * STEP - NEAR);
        (0..40).for_each(|i| _ = b.grow(i * 10));
        assert_eq!(b.data().entries.row_count(), 400);
    }

    #[test]
    fn an_answer_for_another_folder_is_not_shown() {
        let mut b = FileBrowser::default();
        b.start(BrowseWant::Media);
        answered(&mut b, sample_folder(BrowseWant::Media, None));
        b.ask(Some(r"E:\Holiday".into()));
        assert_eq!(b.parent().as_deref(), Some(r"E:\"), "Back works while it is looked for");
        assert_eq!(answered(&mut b, sample_folder(BrowseWant::Media, Some(r"D:\"))), None);
        assert_eq!(answered(&mut b, sample_folder(BrowseWant::Media, Some(r"E:\Holiday"))), Some(Answer::Shown));
    }

    #[test]
    fn the_wanted_kind_is_chosen_and_the_rest_open() {
        let mut b = FileBrowser::default();
        b.start(BrowseWant::Program);
        b.show(sample_folder(BrowseWant::Program, Some(r"C:\Sample\Start Menu")));
        assert!(matches!(b.choose(0), Some(Chosen::Open(Some(p))) if p.ends_with("Games")));
        assert!(matches!(b.choose(1), Some(Chosen::File(e)) if e.name == "Notepad.lnk"));
        assert_eq!(b.choose(9), None);
        let rows = b.data().entries;
        assert_eq!(rows.row_data(1).unwrap().label, "Notepad.lnk, shortcut. Press OK to choose it.");
        assert_eq!(rows.row_data(0).unwrap().icon, "folder");
    }

    #[test]
    fn rows_say_how_big_how_many_and_what_plays() {
        let mut b = FileBrowser::default();
        b.start(BrowseWant::Media);
        b.show(sample_folder(BrowseWant::Media, Some(r"E:\Holiday")));
        let at = |b: &FileBrowser, i: usize| b.data().entries.row_data(i).unwrap();
        assert_eq!(at(&b, 0).value, "24 items");
        assert_eq!(at(&b, 8).detail, "Road trip.mkv, 2.3 GB. OK plays it.");
        assert_eq!(at(&b, 4).detail, "Beach at sunset.jpg, 4.2 MB. OK shows it.");
        assert!(b.set_playing(Some(r"E:\Holiday\Evening song.mp3")));
        assert_eq!((at(&b, 6).value.as_str(), at(&b, 7).value.as_str()), ("Playing", "2.8 MB"));
        assert_eq!(
            [0, 999, 1024, 10_240, 1_048_576].map(size_text),
            ["0 bytes", "999 bytes", "1.0 KB", "10 KB", "1.0 MB"]
        );
    }

    #[test]
    fn a_failed_listing_is_said_and_leaves_an_empty_folder() {
        let mut b = FileBrowser::default();
        let failed = IconsReply::Failed { message: "The USB stick was taken out.".into(), app_id: None };
        assert_eq!(b.reply(&failed), None, "closed: not ours");
        b.start(BrowseWant::Picture);
        b.ask(Some(r"E:\Holiday".into()));
        assert_eq!(b.reply(&failed), Some(Answer::Failed("The USB stick was taken out.".into())));
        assert_eq!(b.data().empty, "No pictures in this folder.");
        assert_eq!(b.first_focus(), First::Up, "Up and Back still work");
        assert_eq!(b.reply(&failed), None, "another request's failure");
        b.close();
        assert!(!b.is_open());
    }
}
