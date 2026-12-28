//! The pictures the Windows app shows for the catalog's websites, for the browser version: a page may not read
//! another site's icon, so they are found while building, in Tenfoot's own icon order (`resolve_auto`).
//!
//!   cargo run -p launcher-core --example site_icons -- <folder>
//!
//! Writes one small PNG per website and `index.json`: ID to `{ host, source, file, dominantColor }`. A site that does not answer,
//! or has no icon of its own, is named and left out.

use std::collections::BTreeMap;
use std::path::PathBuf;

use launcher_core::apps::IconSource;
use launcher_core::catalog::{Catalog, Found, entry_app, host_of};
use launcher_core::config::ConfigPaths;
use launcher_core::icons::resolve::{IconSources, NoExeIcons, resolve_auto};
use launcher_core::icons::{HttpFetcher, IconStore};
use launcher_core::protocol::CatalogKind;

/// Wide enough for a tile on a 4K screen, small enough to load forty of them.
const SIDE: u32 = 160;

fn main() -> Result<(), String> {
    let out = PathBuf::from(std::env::args().nth(1).ok_or("which folder?")?);
    let work = out.join("work");
    std::fs::create_dir_all(&work).map_err(|e| e.to_string())?;
    let store = IconStore::new(&ConfigPaths::new(&work));
    let fetcher = HttpFetcher::new()?;
    let sources = IconSources { fetcher: &fetcher, exe: &NoExeIcons, bundled: None, pack_dir: None };
    let mut index = BTreeMap::new();
    let catalog = Catalog::builtin();
    for entry in catalog.entries.iter().filter(|e| e.kind == CatalogKind::Website) {
        let Some(app) = entry_app(entry, &Found::Website) else { continue };
        let icon = resolve_auto(&app, &sources, &store).icon;
        if icon.source == IconSource::Monogram || icon.file.is_empty() {
            println!("{}: no icon of its own", entry.id);
            continue;
        }
        let picture = image::open(work.join("icons").join(&icon.file)).map_err(|e| e.to_string())?;
        let file = format!("{}.png", entry.id);
        picture
            .resize(SIDE, SIDE, image::imageops::FilterType::Lanczos3)
            .save(out.join(&file))
            .map_err(|e| e.to_string())?;
        println!("{}: {:?}", entry.id, icon.source);
        index.insert(
            entry.id.clone(),
            serde_json::json!({
                "host": entry.url.as_deref().and_then(host_of),
                "source": icon.source,
                "file": file,
                "dominantColor": icon.dominant_color,
            }),
        );
    }
    let text = serde_json::to_string(&index).map_err(|e| e.to_string())?;
    std::fs::write(out.join("index.json"), text).map_err(|e| e.to_string())?;
    std::fs::remove_dir_all(&work).map_err(|e| e.to_string())
}
