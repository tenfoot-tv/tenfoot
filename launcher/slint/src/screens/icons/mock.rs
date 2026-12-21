//! Offline mode: answers `icons` requests like the daemon, from made-up
//! folders (launcher/ui/src/settings/icons/link.ts createMockIconsLink).
//! Previews are the bundled pictures, rendered and encoded as the daemon does.

use std::collections::{HashMap, HashSet};

use launcher_core::apps::{BrowserChoice, IconSource, TileBackground};
use launcher_core::icons::iconify::{self, FoundIcon};
use launcher_core::icons::picture;
use launcher_core::icons::requests::{Colors, IconPick, IconsReply, IconsRequest, PREVIEW_SIZE, base64};
use launcher_core::skin::HexColor;

use super::BUNDLED;

/// A picture in the made-up USB stick (the crop view's screenshot).
pub const SAMPLE_PICTURE: &str = "E:\\garden.jpg";

/// The colours a tile gets from its picture (the sample data's).
pub struct AutoColors {
    pub background: HexColor,
    pub foreground: HexColor,
}

#[derive(Default)]
pub struct Mock {
    backgrounds: HashMap<String, TileBackground>,
    custom: HashSet<String>,
    keep_open: HashSet<String>,
    /// "OK, search online" was chosen.
    online: bool,
}

/// What the made-up Iconify finds for any word: drawings in `currentColor`
/// on 24 x 24, as Iconify sends them (`iconify::FoundIcon`).
fn sample_found(query: &str) -> Vec<FoundIcon> {
    const DRAWINGS: &[(&str, &str)] = &[
        (
            "mdi:film",
            r#"<path fill="currentColor" d="M2 4h20v16H2zm2 2v2h2V6zm14 0v2h2V6zM4 10v4h2v-4zm14 0v4h2v-4zM4 16v2h2v-2zm14 0v2h2v-2zM8 6v12h8V6z"/>"#,
        ),
        (
            "mdi:film-reel",
            r#"<path fill="currentColor" d="M12 2a10 10 0 1 0 0 20a10 10 0 0 0 0-20m0 3a2 2 0 1 1 0 4a2 2 0 0 1 0-4M6 10a2 2 0 1 1 0 4a2 2 0 0 1 0-4m12 0a2 2 0 1 1 0 4a2 2 0 0 1 0-4m-6 5a2 2 0 1 1 0 4a2 2 0 0 1 0-4"/>"#,
        ),
        (
            "lucide:clapperboard",
            r#"<path fill="none" stroke="currentColor" stroke-width="2" d="M3 10h18v10H3zM3 10l2-6l16 0l-2 6M8 4l-2 6M14 4l-2 6"/>"#,
        ),
        (
            "ph:popcorn",
            r#"<path fill="currentColor" d="M6 9h12l-2 13H8zM8 3a3 3 0 0 1 4 1a3 3 0 0 1 5 2a3 3 0 0 1 2 3H5a3 3 0 0 1 3-6"/>"#,
        ),
        ("mdi:movie-open-play", r#"<path fill="currentColor" d="M3 7h18v13H3zm7 3v7l6-3.5zM3 3l18 0l-1 3H4z"/>"#),
        (
            "tabler:ticket",
            r#"<path fill="none" stroke="currentColor" stroke-width="2" d="M3 7h18v3a2 2 0 0 0 0 4v3H3v-3a2 2 0 0 0 0-4zM15 7v10"/>"#,
        ),
        (
            "mingcute:tv-2-line",
            r#"<path fill="none" stroke="currentColor" stroke-width="2" d="M3 6h18v12H3zM8 21h8M12 18v3"/>"#,
        ),
        ("mdi:star", r#"<path fill="currentColor" d="M12 2l3 7h7l-5.5 4.5L18.5 21L12 16.5L5.5 21l2-7.5L2 9h7z"/>"#),
    ];
    if query.trim().is_empty() {
        return Vec::new();
    }
    DRAWINGS
        .iter()
        .map(|(id, body)| FoundIcon {
            id: (*id).into(),
            name: iconify::readable(id.split_once(':').map_or("", |(_, n)| n)),
            svg: format!(r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24">{body}</svg>"#),
        })
        .collect()
}

/// A bundled picture as a `data:image/png;base64,...` address, as the daemon sends.
fn preview_address(name: &str) -> String {
    let svg = BUNDLED.iter().find(|(n, ..)| *n == name).map(|(_, _, svg)| *svg).unwrap_or_default();
    match picture::render_svg(svg.as_bytes(), PREVIEW_SIZE) {
        Ok(img) => format!("data:image/png;base64,{}", base64(&picture::encode_png(&img))),
        Err(_) => String::new(),
    }
}

impl Mock {
    /// "Keep it open after Home" was switched.
    pub fn keep_open(&mut self, app_id: &str, on: bool) {
        if on {
            self.keep_open.insert(app_id.into());
        } else {
            self.keep_open.remove(app_id);
        }
    }

    pub fn answer(&mut self, request: &IconsRequest, auto: &AutoColors) -> IconsReply {
        let colors = || Colors { background: auto.background.clone(), foreground: auto.foreground.clone() };
        let done =
            |app_id: &str, message: &str| IconsReply::Done { app_id: Some(app_id.into()), message: message.into() };
        match request {
            IconsRequest::Describe { app_id } => IconsReply::Tile {
                app_id: app_id.clone(),
                source: if self.custom.contains(app_id) { IconSource::Custom } else { IconSource::Monogram },
                background: self.backgrounds.get(app_id).cloned().unwrap_or_default(),
                auto_colors: colors(),
                // The sample's websites, on a PC with Helium, Brave and Edge.
                browser: ["stremio", "roku", "youtube"].contains(&app_id.as_str()).then_some(BrowserChoice::Auto),
                browsers: vec![BrowserChoice::Auto, BrowserChoice::Helium, BrowserChoice::Brave, BrowserChoice::Edge],
                // The Roku Channel refuses ad blockers (Tenfoot's list).
                block_ads: ["stremio", "roku", "youtube"].contains(&app_id.as_str()).then_some(app_id != "roku"),
                keep_open: Some(self.keep_open.contains(app_id)),
                online_pictures: self.online,
            },
            // The file picker asks the offline link (`core::browser::sample_folder`).
            IconsRequest::Browse { path, .. } => {
                IconsReply::Folder { path: path.clone(), parent: None, entries: Vec::new(), more: false }
            }
            IconsRequest::Preview { app_id, pick, .. } => {
                let name = match pick {
                    IconPick::Bundled { name } => name.as_str(),
                    IconPick::File { .. } => "photos",
                    IconPick::Program { .. } => "game",
                    IconPick::Logo { .. } => "tv",
                    IconPick::Online { .. } => "film",
                };
                IconsReply::Preview { app_id: app_id.clone(), image: preview_address(name), colors: colors() }
            }
            IconsRequest::Set { app_id, .. } => {
                self.custom.insert(app_id.clone());
                done(app_id, "The new picture is saved.")
            }
            IconsRequest::Reset { app_id } => {
                self.custom.remove(app_id);
                done(app_id, "The tile uses its automatic picture again.")
            }
            IconsRequest::Refresh { app_id } => {
                IconsReply::Done { app_id: app_id.clone(), message: "The automatic pictures are up to date.".into() }
            }
            IconsRequest::Background { app_id, background } => {
                self.backgrounds.insert(app_id.clone(), background.clone());
                done(app_id, "The tile color is saved.")
            }
            IconsRequest::Search { query } => IconsReply::Found {
                query: iconify::clean_query(query),
                icons: if self.online { sample_found(query) } else { Vec::new() },
                reachable: self.online,
            },
            IconsRequest::AllowOnline => {
                self.online = true;
                IconsReply::Done { app_id: None, message: "Tenfoot can search for pictures online now.".into() }
            }
        }
    }
}
