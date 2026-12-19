//! Offline mode: answers `icons` requests like the daemon, from made-up
//! folders (launcher/ui/src/settings/icons/link.ts createMockIconsLink).
//! Previews are the bundled pictures, rendered and encoded as the daemon does.

use std::collections::{HashMap, HashSet};

use launcher_core::apps::{BrowserChoice, IconSource, TileBackground};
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
        }
    }
}
