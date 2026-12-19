//! Files: the person's folders, drives and USB sticks; a video plays full
//! screen, a song in the background, a picture on the whole screen. Nothing
//! here copies, moves, renames or deletes a file.
//!
//! One model for every look: the places (`group-place-<i>`) and the folder
//! one is in (`files-up`, `files-entry-<i>`). The glass look shows both, the
//! places in the left column; the others show the places first and the folder
//! on a page of its own. Back goes up one folder at a time, then to the place,
//! then out.
//!
//! Views: "" the places, and for the tests and pictures (offline) "folder" a
//! folder of the sample stick and "picture" a picture from it.

use launcher_core::files::{MediaKind, media_kind};
use launcher_core::icons::requests::{BrowseWant, EntryKind, FolderEntry, IconsReply};
use launcher_core::protocol::{Action, DaemonMessage, FilesReply, FilesRequest, IconsRequest, UiMessage};
use slint::{ComponentHandle, Model, ModelRc, VecModel};

use super::{Ctx, Screen};
use crate::core::browser::{Answer, Chosen, FileBrowser, First, folder_name, icon};
use crate::core::pictures;
use crate::{FilesState, Focus, GlassNav, SideItem, Tokens};

pub const VIEWS: &[&str] = &["", "folder", "picture"];
const BACK: &str = "files";
const PLACE: &str = "group-place-";
const ENTRY: &str = "files-entry-";
const UP: &str = "files-up";
const PICTURE: &str = "files-picture";

pub fn make() -> Box<dyn Screen> {
    Box::new(Files::default())
}

#[derive(Default)]
pub struct Files {
    open: bool,
    view: String,
    places: FileBrowser,
    folder: FileBrowser,
    /// The place the folder is in.
    place: Option<usize>,
    /// The folder that is asked for takes the focus when it comes.
    go_in: bool,
    focused: String,
    /// The song that plays (`files {kind: playing}`).
    song: Option<String>,
    said: Option<String>,
    /// The next folder is not the person's doing: what was said stays.
    keep_said: bool,
    film: Option<(String, usize, u64)>,
    viewer: Option<Viewer>,
}

/// The picture on the whole screen, and the page to come back to.
struct Viewer {
    /// Its row.
    entry: usize,
    group: (slint::SharedString, slint::SharedString),
    scroll: f32,
}

/// The same place in a newer list: the person's own folders by what they
/// are, the drives by their path.
fn same_place(a: &FolderEntry, b: &FolderEntry) -> bool {
    a.place == b.place && (a.place.is_some() || a.path == b.path)
}

fn glass(ctx: &Ctx) -> bool {
    ctx.ui.global::<Tokens>().get_glass()
}

impl Files {
    fn places_list(&self) -> &[FolderEntry] {
        self.places.folder().map_or(&[], |f| &f.entries)
    }

    /// The folder above the one shown, inside this place.
    fn above(&self) -> bool {
        self.folder.parent().is_some_and(|p| !p.is_empty())
    }

    fn ask(&mut self, ctx: &mut Ctx, request: IconsRequest, go_in: bool) {
        self.go_in = go_in;
        if !std::mem::take(&mut self.keep_said) {
            self.said = None;
        }
        ctx.send(UiMessage::Icons { request });
        self.show(ctx);
        // The rows are gone until the answer: the focus waits on their place.
        if go_in
            && glass(ctx)
            && let Some(i) = self.place
        {
            ctx.focus_item(&format!("{PLACE}{i}"));
        }
    }

    fn open_place(&mut self, ctx: &mut Ctx, index: usize, go_in: bool) {
        let Some(place) = self.places.entry_at(index).cloned() else { return };
        self.place = Some(index);
        let request = self.folder.open_place(BrowseWant::Media, &place);
        self.ask(ctx, request, go_in);
    }

    // ----- What is shown -----

    fn show(&self, ctx: &Ctx) {
        let state = ctx.ui.global::<FilesState>();
        let side: Vec<SideItem> = self
            .places_list()
            .iter()
            .enumerate()
            .map(|(i, e)| SideItem {
                fid: format!("{PLACE}{i}").into(),
                text: e.name.as_str().into(),
                hint: format!("{}. OK goes into it.", e.path).into(),
                icon: icon(e).into(),
                ..SideItem::default()
            })
            .collect();
        state.set_side(ModelRc::new(VecModel::from(side)));
        state.set_inside(self.folder.is_open());
        let mut places = self.places.data();
        if places.loaded && places.entries.row_count() == 0 {
            places.empty = "No folders or drives were found.".into();
        }
        state.set_places(places);
        let mut data = self.folder.data();
        // The left column has the places: Up stops at the place's own folder.
        data.up = data.up && (self.above() || !glass(ctx));
        if self.said.is_some() {
            data.empty = "".into();
        }
        state.set_folder(data);
        let place = self.place.and_then(|i| self.places.entry_at(i));
        let name = place.map(|e| e.name.clone()).unwrap_or_default();
        let inside = self.folder.here().filter(|_| self.above()).map(folder_name);
        let heading = match (&inside, self.folder.folder()) {
            (Some(folder), _) => folder.clone(),
            (None, Some(f)) => match f.entries.len() {
                0 => "empty".into(),
                1 => "1 item".into(),
                n => format!("{n}{} items", if f.more { " and more" } else { "" }),
            },
            (None, None) => "looking…".into(),
        };
        state.set_heading(heading.into());
        state.set_title(inside.unwrap_or(name).into());
        state.set_said(self.said.as_deref().unwrap_or_default().into());
        state.set_song(self.song.as_deref().map(folder_name).unwrap_or_default().into());
    }

    fn say(&mut self, ctx: &Ctx, text: &str) {
        self.said = Some(text.to_owned());
        self.show(ctx);
    }

    /// The first thing to have the focus in the folder that came.
    fn first_item(&self, ctx: &Ctx) -> String {
        let place = || self.place.map(|i| format!("{PLACE}{i}")).unwrap_or_default();
        match self.folder.first_focus() {
            First::Entry(i) => format!("{ENTRY}{i}"),
            First::Up if self.above() || !glass(ctx) => UP.into(),
            First::Up if self.folder.entry_at(0).is_some() => format!("{ENTRY}0"),
            _ => place(),
        }
    }

    // ----- The answers -----

    fn places_came(&mut self, ctx: &mut Ctx, before: &[FolderEntry]) {
        let now = match self.place.and_then(|i| before.get(i)) {
            Some(was) => {
                let at = self.places_list().iter().position(|e| same_place(e, was));
                if at.is_none() && was.kind == EntryKind::Usb {
                    self.said = Some("The USB stick was taken out.".into());
                    // The glass look goes to the first place by itself.
                    self.keep_said = glass(ctx);
                }
                at
            }
            None => None,
        };
        let had_one = self.place.is_some();
        match now {
            // The same place, maybe further down the column now.
            Some(i) => {
                if self.place.replace(i) != Some(i) {
                    self.follow_group(ctx, i);
                }
                self.show(ctx);
            }
            None => {
                if had_one {
                    self.close_picture(ctx, false);
                }
                self.folder.close();
                self.place = None;
                self.show(ctx);
                self.start(ctx);
            }
        }
    }

    /// The chosen place has another number: the glass look's group goes with it.
    fn follow_group(&mut self, ctx: &mut Ctx, index: usize) {
        let id = format!("{PLACE}{index}");
        if glass(ctx) && self.viewer.is_none() {
            ctx.ui.global::<GlassNav>().set_group(id.as_str().into());
        }
        if self.focused.starts_with(PLACE) {
            ctx.focus_item(&id);
        }
    }

    /// Nothing is chosen yet: the first place (the last folder used).
    fn start(&mut self, ctx: &mut Ctx) {
        let sample = ctx.shared.offline && !self.view.is_empty();
        let usb = self.places_list().iter().position(|e| e.kind == EntryKind::Usb);
        if sample && let Some(usb) = usb {
            if glass(ctx) {
                ctx.focus_item(&format!("{PLACE}{usb}"));
            } else {
                self.open_place(ctx, usb, true);
            }
            return;
        }
        // In the glass look the focus on a place shows it (`focus_changed`).
        ctx.focus_item(if self.places_list().is_empty() { "files-back" } else { "group-place-0" });
    }

    fn folder_came(&mut self, ctx: &mut Ctx, answer: Answer) {
        if let Answer::Failed(why) = answer {
            self.said = Some(why);
        }
        self.show(ctx);
        // The sample's views are in a folder of the stick.
        if ctx.shared.offline && !self.view.is_empty() && self.folder.here() == Some(r"E:\") {
            if self.view == "folder" {
                self.view.clear();
            }
            let holiday = self.folder.ask(Some(r"E:\Holiday".into()));
            return self.ask(ctx, holiday, true);
        }
        if std::mem::take(&mut self.go_in) {
            if glass(ctx)
                && let Some(i) = self.place
            {
                // The page of this place, whichever the focus came from.
                let nav = ctx.ui.global::<GlassNav>();
                nav.set_group(format!("{PLACE}{i}").into());
                nav.set_group_name(self.places.entry_at(i).map(|e| e.name.as_str()).unwrap_or_default().into());
            }
            ctx.focus_item(&self.first_item(ctx));
            if self.view == "picture"
                && let Some(first) = self.picture_from(0, 1)
            {
                self.view.clear();
                self.open_picture(ctx, first);
            }
        }
    }

    // ----- Opening -----

    fn choose(&mut self, ctx: &mut Ctx, index: usize) {
        match self.folder.choose(index) {
            Some(Chosen::Open(path)) => {
                let request = self.folder.ask(path);
                self.ask(ctx, request, true);
            }
            Some(Chosen::File(e)) => match media_kind(e.path.as_ref()) {
                Some(MediaKind::Picture) => self.open_picture(ctx, index),
                Some(MediaKind::Music) if self.song.as_ref() == Some(&e.path) => self.stop(ctx),
                // An app is starting: a second OK must not start another.
                Some(MediaKind::Video) if ctx.shared.launching.is_none() => {
                    self.film = Some((e.path.clone(), index, 0));
                    ctx.send(UiMessage::FilmPosition { path: e.path });
                }
                Some(_) if ctx.shared.launching.is_none() => {
                    self.said = None;
                    self.show(ctx);
                    ctx.send(UiMessage::Files(FilesRequest::Open { path: e.path }));
                }
                _ => {}
            },
            None => {}
        }
    }

    fn stop(&self, ctx: &mut Ctx) {
        ctx.send(UiMessage::Files(FilesRequest::Stop));
    }

    /// One step back: the folder above, the place, out.
    fn step_back(&mut self, ctx: &mut Ctx) {
        if self.viewer.is_some() {
            return self.close_picture(ctx, true);
        }
        let in_column = self.focused.starts_with(PLACE) || self.focused == "files-back";
        let in_column = in_column && !(self.go_in && self.folder.waiting());
        if self.folder.is_open() && !(glass(ctx) && in_column) {
            if self.above() {
                if let Some(request) = self.folder.up() {
                    self.ask(ctx, request, true);
                }
                return;
            }
            if let Some(i) = self.place {
                if !glass(ctx) {
                    self.folder.close();
                    self.place = None;
                    self.said = None;
                    self.show(ctx);
                }
                return ctx.focus_item(&format!("{PLACE}{i}"));
            }
        }
        ctx.close();
    }

    // ----- A picture on the whole screen -----

    /// The next picture from row `from` on, `step` forward or back.
    fn picture_from(&self, from: usize, step: isize) -> Option<usize> {
        let entries = &self.folder.folder()?.entries;
        let mut at = from;
        loop {
            if entries.get(at)?.kind == EntryKind::Picture {
                return Some(at);
            }
            at = at.checked_add_signed(step)?;
        }
    }

    fn open_picture(&mut self, ctx: &mut Ctx, entry: usize) {
        let (nav, focus) = (ctx.ui.global::<GlassNav>(), ctx.ui.global::<Focus>());
        let group = (nav.get_group(), nav.get_group_name());
        self.viewer = Some(Viewer { entry, group, scroll: focus.get_scroll_y() });
        ctx.ui.global::<FilesState>().set_has_picture(false);
        self.show_picture(ctx);
        ctx.focus_item(PICTURE);
    }

    fn show_picture(&self, ctx: &mut Ctx) {
        let (Some(v), Some(folder)) = (&self.viewer, self.folder.folder()) else { return };
        let Some(e) = folder.entries.get(v.entry) else { return };
        let of = |entries: &[FolderEntry]| entries.iter().filter(|e| e.kind == EntryKind::Picture).count();
        let state = ctx.ui.global::<FilesState>();
        state.set_picture_open(true);
        state.set_picture_name(e.name.as_str().into());
        state.set_picture_count(format!("{} of {}", of(&folder.entries[..=v.entry]), of(&folder.entries)).into());
        state.set_picture_said("".into());
        let size = ctx.ui.window().size();
        ctx.send(UiMessage::Files(FilesRequest::Picture {
            path: e.path.clone(),
            width: size.width,
            height: size.height,
        }));
    }

    /// Left and Right: the picture before or after this one, if there is one.
    fn turn(&mut self, ctx: &mut Ctx, step: isize) {
        let Some(at) = self.viewer.as_ref().and_then(|v| v.entry.checked_add_signed(step)) else { return };
        if let Some(next) = self.picture_from(at, step)
            && let Some(v) = &mut self.viewer
        {
            v.entry = next;
            self.folder.grow(next);
            self.show_picture(ctx);
        }
    }

    fn close_picture(&mut self, ctx: &mut Ctx, focus: bool) {
        let Some(v) = self.viewer.take() else { return };
        let state = ctx.ui.global::<FilesState>();
        state.set_picture_open(false);
        state.set_has_picture(false);
        // The decoded picture is large: not kept while it is not shown.
        state.set_picture(slint::Image::default());
        let nav = ctx.ui.global::<GlassNav>();
        nav.set_group(v.group.0);
        nav.set_group_name(v.group.1);
        ctx.ui.global::<Focus>().set_scroll_y(v.scroll);
        if focus {
            ctx.focus_item(&format!("{ENTRY}{}", v.entry));
        }
    }

    fn finish_choice(&mut self, ctx: &mut Ctx, choice: &str) {
        ctx.ui.global::<FilesState>().set_resume("".into());
        let Some((path, index, seconds)) = self.film.take() else { return };
        ctx.focus_item(&format!("{ENTRY}{index}"));
        match choice {
            "film-resume" => ctx.send(UiMessage::ResumeFilm { path, seconds }),
            "film-start" => ctx.send(UiMessage::Files(FilesRequest::Open { path })),
            _ => {}
        }
    }

    fn files_reply(&mut self, ctx: &mut Ctx, reply: &FilesReply) {
        let shown = self.viewer.as_ref().and_then(|v| self.folder.entry_at(v.entry)).map(|e| e.path.clone());
        match reply {
            FilesReply::Playing { path } => {
                self.song = path.clone();
                self.folder.set_playing(path.as_deref());
                if self.open {
                    self.show(ctx);
                }
            }
            FilesReply::Picture { path, file } if shown.as_ref() == Some(path) => {
                let state = ctx.ui.global::<FilesState>();
                match pictures::load(ctx.shared, path, file) {
                    Some(image) => {
                        state.set_picture(image);
                        state.set_has_picture(true);
                    }
                    None => state.set_picture_said(
                        "This picture could not be shown. It may be damaged. Left and Right show the others.".into(),
                    ),
                }
            }
            FilesReply::Failed { path, message } if shown.as_ref() == Some(path) => {
                let state = ctx.ui.global::<FilesState>();
                state.set_has_picture(false);
                state.set_picture_said(message.as_str().into());
            }
            FilesReply::Failed { message, .. } if self.open && self.viewer.is_none() => self.say(ctx, message),
            _ => {}
        }
    }
}

impl Screen for Files {
    fn enter(&mut self, ctx: &mut Ctx, view: &str) {
        let song = self.song.take();
        *self = Files { open: true, view: view.to_owned(), song, ..Files::default() };
        self.folder.set_playing(self.song.as_deref());
        ctx.ui.global::<FilesState>().set_resume("".into());
        ctx.ui.global::<FilesState>().set_picture_open(false);
        ctx.push_back(BACK);
        let request = self.places.start(BrowseWant::Media);
        self.ask(ctx, request, false);
    }

    fn leave(&mut self, ctx: &mut Ctx) {
        self.close_picture(ctx, false);
        self.open = false;
        self.places.close();
        self.folder.close();
    }

    fn select(&mut self, ctx: &mut Ctx, item: &str) {
        if !item.starts_with("film-") {
            self.film = None;
        }
        let index = |prefix: &str| item.strip_prefix(prefix).and_then(|i| i.parse::<usize>().ok());
        match item {
            "film-resume" | "film-start" | "film-cancel" => self.finish_choice(ctx, item),
            "files-back" => self.step_back(ctx),
            "files-stop" => self.stop(ctx),
            UP if self.above() => {
                if let Some(request) = self.folder.up() {
                    self.ask(ctx, request, true);
                }
            }
            UP => self.step_back(ctx),
            // A click or tap on the picture: the next one.
            PICTURE => self.turn(ctx, 1),
            _ => {
                if let Some(i) = index(PLACE) {
                    // Already on its way: it takes the focus when it comes.
                    if self.place == Some(i) && self.folder.waiting() {
                        self.go_in = true;
                    } else {
                        self.open_place(ctx, i, true);
                    }
                } else if let Some(i) = index(ENTRY) {
                    self.choose(ctx, i);
                }
            }
        }
    }

    fn focus_changed(&mut self, ctx: &mut Ctx, item: &str) {
        self.focused = item.to_owned();
        if let Some(i) = item.strip_prefix(PLACE).and_then(|i| i.parse().ok()) {
            if glass(ctx) && self.place != Some(i) {
                self.open_place(ctx, i, false);
            }
        } else if let Some(i) = item.strip_prefix(ENTRY).and_then(|i| i.parse().ok()) {
            self.folder.grow(i);
        }
    }

    fn arrow(&mut self, ctx: &mut Ctx, from: &str, action: Action) -> Option<String> {
        self.viewer.as_ref()?;
        match action {
            Action::Left | Action::Up => self.turn(ctx, -1),
            _ => self.turn(ctx, 1),
        }
        Some(from.to_owned())
    }

    fn back(&mut self, ctx: &mut Ctx, _key: &str) {
        if self.film.is_some() {
            return self.finish_choice(ctx, "film-cancel");
        }
        self.step_back(ctx);
    }

    fn message(&mut self, ctx: &mut Ctx, message: &DaemonMessage) {
        match message {
            DaemonMessage::FilmPosition { path, seconds } if self.open => {
                let Some((waiting, index, at)) = &mut self.film else { return };
                if waiting.as_str() != path.as_str()
                    || *at != 0
                    || self.folder.entry_at(*index).is_none_or(|e| e.path != *path)
                {
                    return;
                }
                if *seconds == 0 {
                    return self.finish_choice(ctx, "film-start");
                }
                ctx.ui.global::<Focus>().set_scroll_y(0.0);
                *at = *seconds;
                let label = format!("Resume from {}:{:02}", seconds / 60, seconds % 60);
                ctx.ui.global::<FilesState>().set_resume(label.into());
                ctx.focus_item("film-resume");
            }
            DaemonMessage::Files { reply } => self.files_reply(ctx, reply),
            DaemonMessage::Icons { reply: reply @ (IconsReply::Folder { .. } | IconsReply::Failed { .. }) }
                if self.open =>
            {
                if let Some(answer) = self.folder.reply(reply) {
                    return self.folder_came(ctx, answer);
                }
                let before = self.places_list().to_vec();
                match self.places.reply(reply) {
                    Some(Answer::Shown) => self.places_came(ctx, &before),
                    Some(Answer::Failed(why)) => self.say(ctx, &why),
                    None => {}
                }
            }
            // A stick put in or taken out.
            DaemonMessage::Usb { .. } if self.open => {
                let request = self.places.refresh();
                ctx.send(UiMessage::Icons { request });
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use launcher_core::icons::requests::Place;

    use super::*;

    #[test]
    fn a_place_is_the_same_by_what_it_is_or_where_it_is() {
        let at = |place, path: &str| FolderEntry { place, ..FolderEntry::new("x", path, EntryKind::Folder) };
        let last = Some(Place::Last);
        assert!(same_place(&at(last, r"E:\A"), &at(last, r"D:\B")), "another last folder");
        assert!(same_place(&at(None, r"E:\"), &at(None, r"E:\")));
        assert!(!same_place(&at(None, r"E:\"), &at(None, r"F:\")));
        assert!(!same_place(&at(last, r"E:\"), &at(None, r"E:\")));
    }
}
