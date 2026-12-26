//! Icons (launcher/ui/src/settings/icons/): feature A in settings, "Change
//! icon" for a tile and the tile's colour. Nothing here reads a disk or the
//! network: it asks the daemon (`icons {request}`) and shows its replies
//! (`icons {reply}`), CONTRIBUTING.md rule 1. In offline mode (`--sample`, tests,
//! screenshots) a mock answers like the daemon, as React's link.ts did.
//!
//! Views: "" (every app tile), "menu", "bundled", "browse", "crop", "colour",
//! "remove". The views after "" open on the first app tile (tests and
//! screenshots). "tile=<app id>/<row id>" opens one tile's menu straight
//! away: the Menu button on a home screen (Saturday items 5 and 7: rename the
//! tile or its row, remove it from home); Back then goes back home.
//!
//! Rows your way (Projectivy): the menu also moves the tile along its row or
//! to another row ("move", where "A new row" starts one with the tile), and
//! moves or removes the tile's row ("remove-row", asked once; its tiles are
//! kept). "add-row" (the home screen's Add a row tile) asks for a row's name
//! over all tiles. The daemon writes rows.json (`addRow`, `removeRow`,
//! `moveRow`, `moveApp`).

mod find;
mod mock;
mod picker;
mod rows;
#[cfg(test)]
mod shots;
mod tile_menu;

use std::rc::Rc;

use launcher_core::apps::{BrowserChoice, IconSource, RowOrder, TileBackground};
use launcher_core::icons::requests::{BrowseWant, IconPick};
use launcher_core::icons::{Crop, FitMode};
use launcher_core::protocol::{ConfigFile, DaemonMessage, IconsReply, IconsRequest, UiMessage};
use launcher_core::skin::HexColor;
use slint::{Color, ComponentHandle, Image, ModelRc, Rgba8Pixel, SharedPixelBuffer, VecModel};

use super::{Ctx, Screen, TextMode, TextRequest};
use crate::data::TileAction;
use crate::{IconsState, IconsTokens, PictureData, SwatchData, SwatchRow, TileData, TileRow, Tokens};
use find::{FOUND, LOGO, LOGO_SEARCH, ONLINE, ONLINE_NO, ONLINE_OK, ONLINE_SEARCH, OnlineState};

pub const VIEWS: &[&str] = &[
    "",
    "menu",
    "bundled",
    "browse",
    "crop",
    "colour",
    "remove",
    "move",
    "remove-row",
    "row",
    "browser",
    "close-app",
    "logos",
    "online-ask",
    "online",
];

/// `tile=<app id>/<row id>`: one tile's menu, from a home screen.
pub const TILE_VIEW: &str = "tile=";
/// `row=<row id>`: one row's menu, from a home screen.
pub const ROW_VIEW: &str = "row=";
const RENAME_TILE: &str = "icons-rename";
const RENAME_ROW: &str = "icons-rename-row";
/// The home screen's Add a row tile: a name for a new, empty row.
pub const ADD_ROW_VIEW: &str = "add-row";
const NEW_ROW: &str = "icons-to-new-row";
const MOVE: &str = "icons-move";
/// Settings > Tiles: the Recently used row's switch, a row of the list, Add a row.
const RECENT: &str = "icons-recent";
/// The menu of a tile whose app is kept open in the background.
const CLOSE: &str = "icons-close";
/// Its question's answers: close it, or keep it open (the safe one, focused).
const CLOSE_YES: &str = "icons-close-yes";
const CLOSE_NO: &str = "icons-close-no";
const ROWS_ITEM: &str = "icons-rows-";
const ADD_ROW: &str = "icons-add-row";

/// Back goes up one view while a view below the tiles is open.
const SUB_VIEW: &str = "icons";
/// What the file picker is asked for (`Ctx::pick`).
const PICK_PICTURE: &str = "picture";
const PICK_PROGRAM: &str = "program";
const ZOOM_STEP: f64 = 1.25;
const MAX_ZOOM: f64 = 4.0;
const MOVE_STEP: f64 = 0.1;
/// The smallest label contrast on a tile (CONTRIBUTING.md rule 8).
const LABEL_CONTRAST: f64 = 4.5;
/// Text on its background (CONTRIBUTING.md rule 8): "Easy to read" from here.
const TEXT_CONTRAST: f64 = 7.0;

/// The bundled set (resources/icons), built in so the picker needs no disk.
/// Names and labels mirror launcher_core::icons::bundled::ICONS.
const BUNDLED: &[(&str, &str, &str)] = &[
    ("tv", "TV", include_str!("../../../../../resources/icons/tv.svg")),
    ("film", "Films", include_str!("../../../../../resources/icons/film.svg")),
    ("music", "Music", include_str!("../../../../../resources/icons/music.svg")),
    ("radio", "Radio", include_str!("../../../../../resources/icons/radio.svg")),
    ("game", "Games", include_str!("../../../../../resources/icons/game.svg")),
    ("web", "Web", include_str!("../../../../../resources/icons/web.svg")),
    ("news", "News", include_str!("../../../../../resources/icons/news.svg")),
    ("photos", "Photos", include_str!("../../../../../resources/icons/photos.svg")),
    ("weather", "Weather", include_str!("../../../../../resources/icons/weather.svg")),
    ("book", "Reading", include_str!("../../../../../resources/icons/book.svg")),
    ("chat", "Calls", include_str!("../../../../../resources/icons/chat.svg")),
    ("sport", "Sport", include_str!("../../../../../resources/icons/sport.svg")),
    ("folder", "Files", include_str!("../../../../../resources/icons/folder.svg")),
    ("settings", "Settings", include_str!("../../../../../resources/icons/settings.svg")),
];

pub fn make() -> Box<dyn Screen> {
    Box::new(Icons::default())
}

#[derive(Clone, Debug, PartialEq)]
enum View {
    Tiles,
    Menu,
    Bundled,
    Crop(IconPick, BrowseWant),
    Colour,
    Remove,
    /// Move the tile to another row (or a new one).
    Move,
    /// Remove the tile's row: asked once.
    RemoveRow,
    /// Which browser a website tile opens in.
    Browser,
    /// Close the tile's app kept in the background: asked once (what was
    /// not saved in it is lost).
    CloseApp,
    /// One row chosen in Settings > Tiles' list of rows (also an empty one).
    Row,
    /// App logos: Simple Icons, searched as the person types.
    Logos,
    /// The question before the first online search.
    OnlineAsk,
    /// Find a picture online.
    Online,
}

impl View {
    fn name(&self) -> &'static str {
        match self {
            View::Tiles => "tiles",
            View::Menu => "menu",
            View::Bundled => "bundled",
            View::Crop(..) => "crop",
            View::Colour => "colour",
            View::Remove => "remove",
            View::Move => "move",
            View::RemoveRow => "remove-row",
            View::Row => "row",
            View::Browser => "browser",
            View::CloseApp => "close-app",
            View::Logos => "logos",
            View::OnlineAsk => "online-ask",
            View::Online => "online",
        }
    }

    /// Where Back and the view's own Back button go.
    fn parent(&self) -> Option<View> {
        match self {
            View::Tiles => None,
            View::Menu | View::Row => Some(View::Tiles),
            View::Remove => Some(View::Menu),
            _ => Some(View::Menu),
        }
    }
}

/// One colour choice and its contrast check.
#[derive(Clone, Debug)]
struct Swatch {
    token: String,
    /// The colour chosen (what is saved).
    background: HexColor,
    /// The face as the tile draws it (darker when no label reads on it).
    face: HexColor,
    foreground: HexColor,
    ratio: f64,
}

impl Swatch {
    fn readable(&self) -> bool {
        self.ratio >= LABEL_CONTRAST
    }

    /// In words: "Easy to read" only at the text floor (7:1), "Readable" at
    /// the label floor (4.5:1), otherwise "Hard to read" (CONTRIBUTING.md rule 8).
    fn verdict(&self) -> &'static str {
        verdict(self.ratio)
    }
}

fn verdict(ratio: f64) -> &'static str {
    if ratio >= TEXT_CONTRAST {
        "Easy to read"
    } else if ratio >= LABEL_CONTRAST {
        "Readable"
    } else {
        "Hard to read"
    }
}

/// A notice that is the daemon refusing a tile or row change: every such
/// sentence names what was not changed ("The tile was not moved: ...", "The
/// row was not added: ...", "The app was not removed: ...").
fn refuses_an_edit(message: &str) -> bool {
    ["The tile ", "The row", "The app was not", "The Recently used row"].iter().any(|p| message.starts_with(p))
}

struct Described {
    background: TileBackground,
    auto_background: HexColor,
}

struct Icons {
    view: View,
    tile_id: Option<String>,
    /// The row the tile was chosen in (Rename the row).
    row_id: Option<String>,
    /// Opened from a home screen's Menu button: Back from the menu goes home.
    from_home: bool,
    /// The rows listed in the Move view (every row but the tile's own).
    other_rows: Vec<String>,
    /// The Recently used row just switched (shown until the rows reload).
    chosen_recent: Option<bool>,
    /// Row and tile changes sent and not yet answered, oldest first: each
    /// is said when its `configChanged` arrives, or the daemon's refusal is
    /// shown (code-quality review #1: nothing is said before the answer).
    pending: std::collections::VecDeque<Pending>,
    described: Option<Described>,
    crop: Crop,
    /// The colour the focus is on (the check line describes it).
    looking: Option<String>,
    mock: mock::Mock,
    bundled_images: Vec<Image>,
    /// A website tile's browser choice (`None`: not a website) and what
    /// "Browser" offers (from the daemon's `Describe` answer).
    web_browser: Option<BrowserChoice>,
    web_browsers: Vec<BrowserChoice>,
    /// A website's "Block ads" (`None` for programs).
    web_ads: Option<bool>,
    /// "Keep it open after Home" (`None`: not known yet, or not an app).
    keep_open: Option<bool>,
    /// The app asked to close, until the daemon says it no longer runs.
    closing: Option<String>,
    /// The focus is on Close.
    on_close: bool,
    /// The app logos, read the first time they are needed.
    logos: Option<Rc<launcher_core::icons::logos::LogoPack>>,
    /// What was typed in App logos and in Find a picture online.
    logo_query: String,
    online_query: String,
    /// What the online search found for `online_query`, and where it stands.
    found: Vec<launcher_core::icons::iconify::FoundIcon>,
    online_state: OnlineState,
    /// Find a picture online is allowed (the daemon's `Describe` answer).
    online_ok: bool,
    /// "OK, search online" was sent: its answer moves no view.
    allowing: bool,
    /// Logos and found pictures drawn once, by name.
    drawn: std::collections::HashMap<String, Image>,
}

/// A row or tile change waiting for the daemon's answer.
struct Pending {
    /// What the status line says once it is done.
    said: String,
    /// The file whose `configChanged` says it is saved (`apps` for a tile's
    /// name, `rows` for everything else).
    answer: ConfigFile,
    /// Order by use: the row and the order chosen, shown once it is saved.
    order: Option<(String, bool)>,
    /// The Recently used switch as sent: put back if the daemon refuses.
    recent: Option<bool>,
    /// What the reloaded tiles must show before this change counts as done:
    /// other things change the app files too (a picture fetched for another
    /// tile, `launcherctl apps`), so their `configChanged` is not this answer
    /// (second review of 12 December, #5).
    until: Option<Until>,
}

/// The tiles as a tile change leaves them.
enum Until {
    /// The app has no tile any more (Remove).
    Gone(String),
    /// The app's tile carries this name (Rename).
    Named(String, String),
}

impl Pending {
    /// A change to rows.json, said once saved.
    fn rows(said: impl Into<String>) -> Pending {
        Pending { said: said.into(), answer: ConfigFile::Rows, order: None, recent: None, until: None }
    }

    /// A change to an app's file, said once the tiles show it.
    fn apps(said: impl Into<String>, until: Until) -> Pending {
        Pending { answer: ConfigFile::Apps, until: Some(until), ..Pending::rows(said) }
    }

    /// This change's answer has come: its file reloaded, and the tiles show it.
    /// Offline the sample tiles never change (there are no files), so there
    /// the file's `configChanged` alone answers.
    fn answered_by(&self, what: &ConfigFile, shared: &crate::screens::Shared) -> bool {
        if shared.offline {
            return self.answer == *what;
        }
        let mut tiles = shared.rows.iter().flat_map(|r| r.tiles.iter()).filter(|t| t.action == TileAction::App);
        self.answer == *what
            && match &self.until {
                None => true,
                Some(Until::Gone(id)) => !tiles.any(|t| t.id == *id),
                Some(Until::Named(id, name)) => tiles.any(|t| t.id == *id && t.name.trim() == name.trim()),
            }
    }
}

impl Default for Icons {
    fn default() -> Icons {
        Icons {
            view: View::Tiles,
            tile_id: None,
            row_id: None,
            from_home: false,
            other_rows: Vec::new(),
            pending: Default::default(),
            chosen_recent: None,
            described: None,
            crop: Crop::default(),
            looking: None,
            mock: mock::Mock::default(),
            bundled_images: Vec::new(),
            web_browser: None,
            web_browsers: Vec::new(),
            web_ads: None,
            keep_open: None,
            closing: None,
            on_close: false,
            logos: None,
            logo_query: String::new(),
            online_query: String::new(),
            found: Vec::new(),
            online_state: OnlineState::Idle,
            online_ok: false,
            allowing: false,
            drawn: Default::default(),
        }
    }
}

fn state<'a>(ctx: &'a Ctx) -> IconsState<'a> {
    ctx.ui.global::<IconsState>()
}

fn model<T: Clone + 'static>(items: Vec<T>) -> ModelRc<T> {
    ModelRc::from(Rc::new(VecModel::from(items)))
}

/// Items in rows of `per_row`, for the wrapping grids.
fn rows_of<T: Clone>(items: Vec<T>, per_row: usize) -> Vec<Vec<T>> {
    items.chunks(per_row.max(1)).map(<[T]>::to_vec).collect()
}

/// How many grid choices fit on a line at this text size.
fn per_row(text_scale: f32, normal: usize) -> usize {
    if text_scale >= 1.5 {
        normal.saturating_sub(2).max(2)
    } else if text_scale >= 1.25 {
        normal.saturating_sub(1).max(2)
    } else {
        normal
    }
}

fn hex(c: Color) -> HexColor {
    HexColor::parse(&format!("#{:02x}{:02x}{:02x}", c.red(), c.green(), c.blue()))
        .unwrap_or_else(|| HexColor::parse("#000000").expect("a color"))
}

fn color(h: &HexColor) -> Color {
    crate::skin::color(h)
}

/// "7.2 to 1", rounded down so a value never looks better than it is.
fn ratio_text(ratio: f64) -> String {
    format!("{:.1} to 1", (ratio * 10.0).floor() / 10.0)
}

/// Standard base64 (RFC 4648) to bytes; `None` on anything else.
fn base64_decode(text: &str) -> Option<Vec<u8>> {
    fn value(c: u8) -> Option<u32> {
        Some(match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        } as u32)
    }
    let bytes: Vec<u8> = text.bytes().filter(|b| !b.is_ascii_whitespace()).collect();
    let body = bytes.strip_suffix(b"==").or_else(|| bytes.strip_suffix(b"=")).unwrap_or(&bytes);
    let mut out = Vec::with_capacity(body.len() * 3 / 4);
    for chunk in body.chunks(4) {
        let mut n = 0u32;
        for (i, c) in chunk.iter().enumerate() {
            n |= value(*c)? << (18 - 6 * i);
        }
        let take = match chunk.len() {
            4 => 3,
            3 => 2,
            2 => 1,
            _ => return None,
        };
        out.extend_from_slice(&n.to_be_bytes()[1..1 + take]);
    }
    Some(out)
}

/// A `data:image/png;base64,...` preview as a picture.
fn data_image(address: &str) -> Option<Image> {
    let (_, data) = address.split_once(";base64,")?;
    let bytes = base64_decode(data)?;
    let picture = launcher_core::icons::picture::decode(&bytes).ok()?;
    let (w, h) = (picture.width(), picture.height());
    let buffer = SharedPixelBuffer::<Rgba8Pixel>::clone_from_slice(picture.as_raw(), w, h);
    Some(Image::from_rgba8(buffer))
}

impl Icons {
    /// The app tiles, once each (React: only `app` tiles, no duplicates).
    fn tiles(ctx: &Ctx) -> Vec<TileData> {
        let mut seen = std::collections::HashSet::new();
        let ids: Vec<&str> = ctx
            .shared
            .rows
            .iter()
            .flat_map(|r| r.tiles.iter())
            .filter(|t| t.action == TileAction::App && seen.insert(t.id.clone()))
            .map(|t| t.id.as_str())
            .collect();
        // The home data already holds every tile drawn (icons resolved).
        let home = ctx.ui.global::<crate::HomeData>().get_rows();
        let mut out = Vec::new();
        for id in ids {
            let found = slint::Model::iter(&home)
                .flat_map(|r| slint::Model::iter(&r.tiles).collect::<Vec<_>>())
                .find(|t| t.id == id);
            if let Some(t) = found {
                out.push(t);
            }
        }
        out
    }

    fn text_scale(ctx: &Ctx) -> f32 {
        ctx.ui.global::<Tokens>().get_text_scale()
    }

    fn ask(&mut self, ctx: &mut Ctx, request: IconsRequest) {
        ctx.send(UiMessage::Icons { request: request.clone() });
        if ctx.shared.offline {
            let tokens = ctx.ui.global::<Tokens>();
            let auto = mock::AutoColors {
                background: hex(tokens.get_sample_tile_2()),
                foreground: hex(tokens.get_color_text()),
            };
            let reply = self.mock.answer(&request, &auto);
            self.reply(ctx, reply);
        }
    }

    fn set_status(&self, ctx: &Ctx, text: &str, problem: bool) {
        let s = state(ctx);
        s.set_status(text.into());
        s.set_problem(problem);
    }

    fn show_tiles(&self, ctx: &Ctx) {
        let tiles = Self::tiles(ctx);
        let s = state(ctx);
        if let Some(t) = self.tile_id.as_ref().and_then(|id| tiles.iter().find(|t| t.id == id.as_str())) {
            s.set_tile(t.clone());
        }
        let rows = rows_of(tiles, per_row(Self::text_scale(ctx), 5));
        s.set_tiles(model(rows.into_iter().map(|items| TileRow { items: model(items) }).collect()));
        // Every row, an empty one too: choose it to rename, move or remove it.
        let labels: Vec<slint::SharedString> = ctx
            .shared
            .rows
            .iter()
            .map(|r| match r.tiles.iter().filter(|t| t.action == TileAction::App).count() {
                0 => format!("{}: no tiles yet", r.title).into(),
                1 => format!("{}: 1 tile", r.title).into(),
                n => format!("{}: {n} tiles", r.title).into(),
            })
            .collect();
        s.set_rows(model(labels));
        s.set_recent_on(self.chosen_recent.unwrap_or(ctx.shared.recent_on));
    }

    /// Where Back goes: removing a row asks from the view it was chosen in.
    fn parent_view(&self) -> Option<View> {
        match (&self.view, &self.tile_id) {
            (View::RemoveRow, None) => Some(View::Row),
            (view, _) => view.parent(),
        }
    }

    fn go(&mut self, ctx: &mut Ctx, next: View) {
        let was_tiles = self.view == View::Tiles;
        self.set_status(ctx, "", false);
        self.view = next.clone();
        state(ctx).set_view(next.name().into());
        match (&next, was_tiles) {
            (View::Tiles, false) => ctx.pop_back(SUB_VIEW),
            (View::Tiles, true) => {}
            (_, true) => ctx.push_back(SUB_VIEW),
            _ => {}
        }
        match next {
            View::Tiles => {
                if let Some(id) = &self.tile_id {
                    ctx.focus_item(&format!("icons-tile-{id}"));
                }
            }
            View::Menu => ctx.focus_item(RENAME_TILE),
            View::Remove => ctx.focus_item("icons-remove-no"),
            View::Move => {
                let first = if self.other_rows.is_empty() { NEW_ROW.to_string() } else { "icons-to-row-0".into() };
                ctx.focus_item(&first);
            }
            View::RemoveRow => ctx.focus_item("icons-remove-row-no"),
            View::CloseApp => ctx.focus_item(CLOSE_NO),
            View::Row => ctx.focus_item(RENAME_ROW),
            View::Browser => {
                let chosen = self.web_browser.and_then(|b| self.web_browsers.iter().position(|c| *c == b)).unwrap_or(0);
                ctx.focus_item(&format!("icons-browser-{chosen}"));
            }
            View::Bundled => {
                self.show_bundled(ctx);
                if let Some((name, ..)) = BUNDLED.first() {
                    ctx.focus_item(&format!("icons-bundled-{name}"));
                }
            }
            View::Crop(..) => ctx.focus_item("icons-use"),
            View::Logos => {
                self.show_logos(ctx);
                let first = slint::Model::row_data(&state(ctx).get_found(), 0).map(|p| format!("{LOGO}{}", p.name));
                ctx.focus_item(&first.unwrap_or_else(|| LOGO_SEARCH.into()));
            }
            View::OnlineAsk => ctx.focus_item(ONLINE_OK),
            View::Online => {
                self.show_online(ctx);
                ctx.focus_item(ONLINE_SEARCH);
            }
            View::Colour => {
                self.looking = Some("auto".into());
                self.show_colours(ctx);
                ctx.focus_item("icons-colour-auto");
            }
        }
    }

    fn reply(&mut self, ctx: &mut Ctx, reply: IconsReply) {
        match reply {
            IconsReply::Tile {
                app_id,
                source,
                background,
                auto_colors,
                browser,
                browsers,
                block_ads,
                keep_open,
                online_pictures,
            } => {
                if self.tile_id.as_deref() != Some(app_id.as_str()) {
                    return;
                }
                self.web_browser = browser;
                self.web_browsers = browsers;
                self.web_ads = block_ads;
                self.show_browser(ctx);
                self.keep_open = keep_open;
                self.show_keep_open(ctx);
                self.online_ok = online_pictures;
                self.show_online_choice(ctx);
                state(ctx).set_custom(source == IconSource::Custom);
                let colour = if background == TileBackground::Auto { "Automatic" } else { "Your color" };
                state(ctx).set_tile_colour(colour.into());
                self.described = Some(Described { background, auto_background: auto_colors.background });
                if self.view == View::Colour {
                    self.show_colours(ctx);
                }
            }
            IconsReply::Folder { .. } => {}
            IconsReply::Preview { app_id, image, colors } => {
                if self.tile_id.as_deref() != Some(app_id.as_str()) || !matches!(self.view, View::Crop(..)) {
                    return;
                }
                let s = state(ctx);
                match data_image(&image) {
                    Some(picture) => {
                        s.set_preview(picture);
                        s.set_preview_face(color(&colors.background));
                        s.set_preview_fg(color(&colors.foreground));
                        s.set_has_preview(true);
                    }
                    None => self.set_status(ctx, "The picture could not be shown.", true),
                }
            }
            IconsReply::Found { query, icons, reachable } => self.found_reply(ctx, query, icons, reachable),
            // The OK for online pictures is saved: nothing moves.
            IconsReply::Done { app_id: None, .. } if self.allowing => self.allowing = false,
            IconsReply::Done { app_id, message } => {
                self.set_status(ctx, &message, false);
                if self.view != View::Tiles {
                    self.go(ctx, View::Menu);
                    self.set_status(ctx, &message, false);
                }
                if let Some(app_id) = app_id {
                    self.ask(ctx, IconsRequest::Describe { app_id });
                }
            }
            IconsReply::Failed { message, .. } => {
                self.set_status(ctx, &message, true);
                state(ctx).set_has_preview(false);
            }
        }
    }

    /// Opens a view straight away on the first app tile (tests, screenshots).
    fn enter_view(&mut self, ctx: &mut Ctx, view: &str) {
        let Some(first) = Self::tiles(ctx).first().map(|t| t.id.to_string()) else { return };
        self.open_tile(ctx, &first);
        match view {
            "bundled" => self.go(ctx, View::Bundled),
            "browse" => Self::pick(ctx, BrowseWant::Picture),
            "crop" => {
                let pick = IconPick::File { path: mock::SAMPLE_PICTURE.into() };
                self.preview(ctx, pick, BrowseWant::Picture, Crop::default(), true);
            }
            "colour" => self.go(ctx, View::Colour),
            "remove" => self.go(ctx, View::Remove),
            "move" => self.go(ctx, View::Move),
            "remove-row" => self.go(ctx, View::RemoveRow),
            "row" => self.open_row(ctx, 0),
            "browser" => self.go(ctx, View::Browser),
            "close-app" => self.go(ctx, View::CloseApp),
            "logos" => self.go(ctx, View::Logos),
            "online-ask" => self.go(ctx, View::OnlineAsk),
            "online" => {
                self.online_ok = true;
                self.go(ctx, View::Online);
            }
            _ => {}
        }
    }
}

impl Screen for Icons {
    fn enter(&mut self, ctx: &mut Ctx, view: &str) {
        // A change left unanswered (the daemon restarted) is not waited for
        // again: its answer would be taken for a later change's.
        self.pending.clear();
        self.view = View::Tiles;
        self.tile_id = None;
        self.row_id = None;
        self.from_home = false;
        self.other_rows.clear();
        self.chosen_recent = None;
        self.described = None;
        self.crop = Crop::default();
        let s = state(ctx);
        s.set_view("tiles".into());
        self.set_status(ctx, "", false);
        self.show_tiles(ctx);
        if let Some(rest) = view.strip_prefix(TILE_VIEW) {
            let (app, row) = rest.split_once('/').unwrap_or((rest, ""));
            self.from_home = true;
            self.row_id = Some(row.to_string()).filter(|r| !r.is_empty());
            self.open_tile(ctx, app);
        } else if let Some(row) = view.strip_prefix(ROW_VIEW) {
            if let Some(at) = ctx.shared.rows.iter().position(|r| r.id == row) {
                self.from_home = true;
                self.open_row(ctx, at);
            }
        } else if view == ADD_ROW_VIEW {
            self.from_home = true;
            self.new_row_name(ctx);
        } else if !view.is_empty() {
            self.enter_view(ctx, view);
        }
    }

    fn select(&mut self, ctx: &mut Ctx, item: &str) {
        // The page's Back steps back one view, as the remote's Back does (no
        // second Back inside the lists); on the list of tiles it leaves.
        if item == "settings-back" {
            if self.view == View::Tiles {
                ctx.close();
            } else {
                self.back(ctx, SUB_VIEW);
            }
            return;
        }
        if let Some(id) = item.strip_prefix("icons-tile-") {
            let id = id.to_string();
            self.open_tile(ctx, &id);
            return;
        }
        if self.select_row_item(ctx, item) {
            return;
        }
        let Some(app_id) = self.tile_id.clone() else { return };
        let clamp = |v: f64| v.clamp(0.0, 1.0);
        let crop = self.crop;
        match item {
            // The crop view's "Choose a different one": the file picker, or
            // the pictures found online again.
            "icons-back" => match &self.view {
                View::Crop(pick, _) if pick.online() => self.go(ctx, View::Online),
                View::Crop(_, want) => Self::pick(ctx, *want),
                _ => {}
            },
            "icons-logos" => self.go(ctx, View::Logos),
            LOGO_SEARCH => self.type_search(ctx, LOGO_SEARCH),
            ONLINE_SEARCH => self.type_search(ctx, ONLINE_SEARCH),
            ONLINE => self.open_online(ctx),
            ONLINE_OK => self.allow_online(ctx),
            ONLINE_NO => {
                self.go(ctx, View::Menu);
                ctx.focus_item(ONLINE);
            }
            RENAME_TILE => ctx.request_text(TextRequest {
                key: RENAME_TILE.into(),
                mode: TextMode::Text,
                title: "Name of the tile".into(),
                initial: self.tile_name(ctx),
                max_len: None,
            }),
            "icons-move-left" => self.move_along(ctx, app_id, -1),
            "icons-move-right" => self.move_along(ctx, app_id, 1),
            MOVE => self.go(ctx, View::Move),
            "icons-browser" => self.go(ctx, View::Browser),
            "icons-ads" => self.toggle_ads(ctx),
            "icons-keep-open" => self.toggle_keep_open(ctx),
            CLOSE => self.go(ctx, View::CloseApp),
            CLOSE_NO => self.keep_app_open(ctx),
            CLOSE_YES => {
                self.keep_app_open(ctx);
                self.close_app(ctx, app_id);
            }
            NEW_ROW => self.new_row_name(ctx),
            "icons-remove" => self.go(ctx, View::Remove),
            "icons-remove-no" => self.go(ctx, View::Menu),
            "icons-remove-yes" => {
                let name = self.tile_name(ctx);
                self.tile_id = None;
                if self.from_home {
                    ctx.send(UiMessage::DeleteApp { app_id });
                    ctx.close();
                } else {
                    // Said once the daemon has removed it (it can refuse:
                    // review of 12 December, #4).
                    self.go(ctx, View::Tiles);
                    let said = format!("{name} is off the home screen.");
                    let pending = Pending::apps(said, Until::Gone(app_id.clone()));
                    self.send_pending(ctx, UiMessage::DeleteApp { app_id }, pending);
                }
            }
            "icons-bundled" => self.go(ctx, View::Bundled),
            "icons-file" => Self::pick(ctx, BrowseWant::Picture),
            "icons-program" => Self::pick(ctx, BrowseWant::Program),
            "icons-colour" => self.go(ctx, View::Colour),
            "icons-reset" => self.ask(ctx, IconsRequest::Reset { app_id }),
            "icons-fit" => self.change_crop(ctx, Crop { mode: FitMode::Fit, ..crop }),
            "icons-fill" => self.change_crop(ctx, Crop { mode: FitMode::Fill, ..crop }),
            "icons-bigger" => self.change_crop(ctx, Crop { zoom: (crop.zoom * ZOOM_STEP).min(MAX_ZOOM), ..crop }),
            "icons-smaller" => self.change_crop(ctx, Crop { zoom: (crop.zoom / ZOOM_STEP).max(1.0), ..crop }),
            "icons-left" => self.change_crop(ctx, Crop { center_x: clamp(crop.center_x - MOVE_STEP), ..crop }),
            "icons-right" => self.change_crop(ctx, Crop { center_x: clamp(crop.center_x + MOVE_STEP), ..crop }),
            "icons-up-part" => self.change_crop(ctx, Crop { center_y: clamp(crop.center_y - MOVE_STEP), ..crop }),
            "icons-down-part" => self.change_crop(ctx, Crop { center_y: clamp(crop.center_y + MOVE_STEP), ..crop }),
            "icons-use" => {
                if let View::Crop(pick, _) = &self.view {
                    let pick = pick.clone();
                    self.ask(ctx, IconsRequest::Set { app_id, pick, crop });
                }
            }
            "icons-colour-auto" => self.ask(ctx, IconsRequest::Background { app_id, background: TileBackground::Auto }),
            _ => {
                if let Some(slug) = item.strip_prefix(LOGO) {
                    self.choose_logo(ctx, app_id, slug);
                } else if let Some(i) = item.strip_prefix(FOUND).and_then(|i| i.parse::<usize>().ok()) {
                    self.choose_found(ctx, i);
                } else if let Some(name) = item.strip_prefix("icons-bundled-") {
                    let pick = IconPick::Bundled { name: name.into() };
                    self.ask(ctx, IconsRequest::Set { app_id, pick, crop: Crop::default() });
                } else if let Some(token) = item.strip_prefix("icons-colour-") {
                    if let Some(s) = Self::swatches(ctx).into_iter().find(|s| s.token == token) {
                        let background = TileBackground::Color { color: s.background };
                        self.ask(ctx, IconsRequest::Background { app_id, background });
                    }
                } else if let Some(i) = item.strip_prefix("icons-browser-").and_then(|i| i.parse::<usize>().ok()) {
                    let Some(browser) = self.web_browsers.get(i).copied() else { return };
                    let (name, chosen) = (self.tile_name(ctx), browser_name(browser));
                    self.web_browser = Some(browser);
                    self.show_browser(ctx);
                    self.go(ctx, View::Menu);
                    ctx.focus_item("icons-browser");
                    let said = match browser {
                        BrowserChoice::Auto => format!("Tenfoot chooses the browser for {name} again."),
                        _ => format!("{name} opens in {chosen} from now on."),
                    };
                    let pending = Pending { answer: ConfigFile::Apps, ..Pending::rows(said) };
                    self.send_pending(ctx, UiMessage::SetAppBrowser { app_id, browser }, pending);
                } else if let Some(i) = item.strip_prefix("icons-to-row-").and_then(|i| i.parse::<usize>().ok()) {
                    let Some(row_id) = self.other_rows.get(i).cloned() else { return };
                    let title = ctx.shared.rows.iter().find(|r| r.id == row_id).map(|r| r.title.clone());
                    let name = self.tile_name(ctx);
                    let message = UiMessage::MoveApp { app_id, row_id: row_id.clone(), index: None, by: None };
                    self.row_id = Some(row_id);
                    self.show_row(ctx);
                    self.go(ctx, View::Menu);
                    ctx.focus_item(MOVE);
                    let said = format!("{name} is at the end of “{}” now.", title.unwrap_or_default());
                    self.send_pending(ctx, message, Pending::rows(said));
                }
            }
        }
    }

    fn focus_changed(&mut self, ctx: &mut Ctx, item: &str) {
        self.on_close = item == CLOSE;
        if self.view == View::Colour
            && let Some(token) = item.strip_prefix("icons-colour-")
        {
            self.looking = Some(token.to_string());
            self.show_colours(ctx);
        }
    }

    fn back(&mut self, ctx: &mut Ctx, key: &str) {
        if key != SUB_VIEW {
            return;
        }
        if self.view == View::Menu {
            self.leave_menu(ctx);
        } else if self.view == View::CloseApp {
            self.keep_app_open(ctx);
        } else if self.view == View::Row && self.from_home {
            ctx.close();
        } else if self.view == View::Row {
            self.back_to_rows(ctx);
        } else if let Some(parent) = self.parent_view() {
            self.go(ctx, parent);
        }
    }

    fn picked(&mut self, ctx: &mut Ctx, key: &str, path: &str) {
        let path = path.to_owned();
        match key {
            PICK_PICTURE => {
                self.preview(ctx, IconPick::File { path }, BrowseWant::Picture, Crop::default(), true);
            }
            PICK_PROGRAM => {
                self.preview(ctx, IconPick::Program { path }, BrowseWant::Program, Crop::default(), true);
            }
            _ => {}
        }
    }

    fn text_entered(&mut self, ctx: &mut Ctx, key: &str, text: &str, done: bool) {
        if self.searched(ctx, key, text, done) {
            return;
        }
        if !done {
            return;
        }
        let Some(name) = self.checked_name(ctx, text) else { return };
        match key {
            RENAME_TILE => {
                let Some(app_id) = self.tile_id.clone() else { return };
                let said = format!("The tile is called {name} now.");
                let pending = Pending::apps(said, Until::Named(app_id.clone(), name.clone()));
                self.send_pending(ctx, UiMessage::RenameApp { app_id, name }, pending);
            }
            RENAME_ROW => {
                let Some(row_id) = self.row_id.clone() else { return };
                let said = Pending::rows(format!("The row is called {name} now."));
                self.send_pending(ctx, UiMessage::RenameRow { row_id, title: name }, said);
            }
            // "A new row" in the Move view: the tile starts it.
            NEW_ROW if self.view == View::Move => {
                let Some(app_id) = self.tile_id.clone() else { return };
                let tile = self.tile_name(ctx);
                let said = Pending::rows(format!("{tile} is in the new row “{name}” now."));
                self.go(ctx, View::Menu);
                ctx.focus_item(MOVE);
                self.send_pending(ctx, UiMessage::AddRow { title: name, app_id: Some(app_id) }, said);
            }
            // The home screen's Add a row: an empty row at the bottom.
            NEW_ROW => {
                let words = format!(
                    "The row “{name}” is added at the bottom. To fill it, choose a tile, then Move to another row."
                );
                self.send_pending(ctx, UiMessage::AddRow { title: name, app_id: None }, Pending::rows(words));
            }
            _ => {}
        }
    }

    fn message(&mut self, ctx: &mut Ctx, message: &DaemonMessage) {
        match message {
            DaemonMessage::Icons { reply } => self.reply(ctx, reply.clone()),
            DaemonMessage::Running { app_ids, .. } => self.running_changed(ctx, app_ids),
            // Find a picture online shows only while the internet answers.
            DaemonMessage::Network { .. } => self.show_online_choice(ctx),
            // A change is said once it is saved (its file has reloaded).
            DaemonMessage::ConfigChanged { what }
                if self.pending.front().is_some_and(|p| p.answered_by(what, ctx.shared)) =>
            {
                let Some(done) = self.pending.pop_front() else { return };
                if let Some((row, used)) = done.order
                    && Some(&row) == self.row_id.as_ref()
                {
                    state(ctx).set_row_most_used(used);
                }
                self.set_status(ctx, &done.said, false);
            }
            // The daemon refused it: nothing changed, and the menu says why.
            // Other notices (a keyboard that did not open, a theme note) are
            // not this change's answer (review of 12 December, #1).
            DaemonMessage::Notice { message } if refuses_an_edit(message) => {
                let Some(refused) = self.pending.pop_front() else { return };
                if refused.recent.is_some() {
                    self.chosen_recent = None;
                    state(ctx).set_recent_on(ctx.shared.recent_on);
                }
                self.set_status(ctx, message, true);
            }
            _ => {}
        }
    }

    fn link_lost(&mut self, ctx: &mut Ctx) {
        self.pending.clear();
        self.closing = None;
        self.show_still_open(ctx);
    }

    fn data_changed(&mut self, ctx: &mut Ctx) {
        self.show_tiles(ctx);
        self.show_row(ctx);
        self.show_online_choice(ctx);
        match self.view {
            View::Bundled => self.show_bundled(ctx),
            View::Colour => self.show_colours(ctx),
            View::Logos => self.show_logos(ctx),
            View::Online => self.show_online(ctx),
            _ => {}
        }
    }
}

impl Icons {
    /// The menu's "Browser" item and the choices (empty for programs).
    fn show_browser(&self, ctx: &Ctx) {
        let s = state(ctx);
        s.set_web_browser(self.web_browser.map(browser_name).unwrap_or_default().into());
        s.set_web_browser_choices(model(self.web_browsers.iter().map(|b| browser_name(*b).into()).collect()));
        let chosen = self.web_browser.and_then(|b| self.web_browsers.iter().position(|c| *c == b));
        s.set_web_browser_chosen(chosen.map_or(-1, |i| i as i32));
        let ads = match self.web_ads {
            None => "",
            Some(true) => "On",
            Some(false) if self.opens_in_helium() => "Off, but Helium blocks them anyway",
            Some(false) => "Off",
        };
        s.set_web_ads(ads.into());
    }

    /// Whether the tile opens in Helium, whose blocker cannot be turned off:
    /// chosen, or Automatic with no other browser on this PC.
    fn opens_in_helium(&self) -> bool {
        match self.web_browser {
            Some(BrowserChoice::Helium) => true,
            Some(BrowserChoice::Auto) => {
                self.web_browsers.iter().all(|b| matches!(b, BrowserChoice::Auto | BrowserChoice::Helium))
                    && self.web_browsers.contains(&BrowserChoice::Helium)
            }
            _ => false,
        }
    }

    /// "Block ads", one press: on to off and back, saved by the daemon.
    fn toggle_ads(&mut self, ctx: &mut Ctx) {
        let (Some(on), Some(app_id)) = (self.web_ads, self.tile_id.clone()) else { return };
        let block = !on;
        self.web_ads = Some(block);
        self.show_browser(ctx);
        let name = self.tile_name(ctx);
        let said = if block {
            format!("{name} blocks ads again.")
        } else {
            format!("{name} opens without blocking ads from now on.")
        };
        let pending = Pending { answer: ConfigFile::Apps, ..Pending::rows(said) };
        self.send_pending(ctx, UiMessage::SetAppBlockAds { app_id, block }, pending);
    }
}

/// A browser choice as the menu says it.
fn browser_name(choice: BrowserChoice) -> &'static str {
    match choice {
        BrowserChoice::Auto => "Automatic (recommended)",
        BrowserChoice::Helium => "Helium",
        BrowserChoice::Brave => "Brave",
        BrowserChoice::Edge => "Microsoft Edge",
        BrowserChoice::Chrome => "Google Chrome",
        BrowserChoice::Firefox => "Firefox",
        BrowserChoice::LibreWolf => "LibreWolf",
        BrowserChoice::Waterfox => "Waterfox",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_round_trips() {
        for text in ["", "f", "fo", "foo", "foob", "fooba", "foobar"] {
            let encoded = launcher_core::icons::requests::base64(text.as_bytes());
            assert_eq!(base64_decode(&encoded).as_deref(), Some(text.as_bytes()), "{encoded}");
        }
        assert_eq!(base64_decode("a$=="), None);
    }

    #[test]
    fn easy_to_read_means_the_text_floor() {
        assert_eq!(verdict(7.0), "Easy to read");
        assert_eq!(verdict(6.99), "Readable");
        assert_eq!(verdict(4.5), "Readable");
        assert_eq!(verdict(4.49), "Hard to read");
    }

    #[test]
    fn ratios_round_down() {
        assert_eq!(ratio_text(7.29), "7.2 to 1");
        assert_eq!(ratio_text(21.0), "21.0 to 1");
    }

    #[test]
    fn grids_wrap() {
        assert_eq!(rows_of(vec![1, 2, 3, 4, 5], 2), vec![vec![1, 2], vec![3, 4], vec![5]]);
        assert_eq!(per_row(1.0, 6), 6);
        assert_eq!(per_row(1.5, 6), 4);
    }

    #[test]
    fn views_have_a_way_back() {
        let crop = View::Crop(IconPick::Bundled { name: "tv".into() }, BrowseWant::Picture);
        assert_eq!(crop.parent(), Some(View::Menu));
        assert_eq!(View::Menu.parent(), Some(View::Tiles));
        assert_eq!(View::Tiles.parent(), None);
    }
}
