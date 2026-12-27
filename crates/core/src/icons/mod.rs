//! Feature A: custom tile icons (owner's handoff §2 A, plan §4.2).
//!
//! The order a tile's icon comes from is `apps::icon_source_order` (frozen
//! contract, `docs/contracts.md` §1). This module does the work behind it:
//!
//! - `discover`: reads a page for `<link rel=manifest>`, `apple-touch-icon` and
//!   favicons, and a manifest for its icons, and ranks them (pure).
//! - `fetch`: downloads with a size cap and a 15-second timeout, https first.
//! - `picture`: decodes PNG, JPG, ICO and SVG and crops and fits to a square of at most 512 x 512.
//! - `color`: the dominant colour, the contrast-checked tile colours and the
//!   monogram fallback.
//! - `bundled`: the bundled icon set in `resources/icons`.
//! - `logos`: App logos, Simple Icons packed in `resources/logos` (offline).
//! - `iconify`: Find a picture online, Iconify's free search (only sets that
//!   need no credit line; the daemon downloads, after the person said OK).
//! - `store`: the icon cache, `icons/auto/` and `icons/custom/`.
//! - `resolve`: runs the order for one tile and the owner's "Change icon" choices.
//! - `requests`: the settings screen's `icons` messages and their answers.
//! - `windows`: the icon inside a program's .exe or a shortcut's target.
//!
//! Everything that touches the network or the disk goes through a small trait
//! (`Fetcher`, `ExeIcons`), so the tests run on fixtures without a network.

pub mod bundled;
pub mod color;
pub mod discover;
pub mod fetch;
pub mod iconify;
#[cfg(target_os = "linux")]
pub mod linux;
pub mod logos;
pub mod picture;
pub mod requests;
pub mod resolve;
pub mod store;
pub mod tint;
#[cfg(windows)]
pub mod windows;

pub use bundled::BundledSet;
pub use color::{TileColors, dominant_color, monogram_color, monogram_letters, tile_colors};
#[cfg(not(target_arch = "wasm32"))]
pub use fetch::HttpFetcher;
pub use fetch::{Fetched, Fetcher};
pub use image::RgbaImage;
pub use picture::{Crop, FitMode};
pub use resolve::{ExeIcons, IconSources, Resolution, TileLook, TileLookIcon};
pub use store::IconStore;

/// Every icon in the cache is a square PNG of at most this many pixels (plan
/// §4.2); a smaller picture keeps its own size, so it is never blown up.
pub const ICON_SIZE: u32 = 512;

/// The extractor for this platform: the .exe reader on Windows, a menu entry's icon on Linux, the app's on Android.
pub fn platform_exe_icons() -> &'static dyn ExeIcons {
    #[cfg(windows)]
    {
        &windows::WindowsExeIcons
    }
    #[cfg(target_os = "linux")]
    {
        &linux::LinuxIcons
    }
    #[cfg(target_os = "android")]
    {
        &crate::android::AndroidIcons
    }
    #[cfg(not(any(windows, target_os = "linux", target_os = "android")))]
    {
        &resolve::NoExeIcons
    }
}
