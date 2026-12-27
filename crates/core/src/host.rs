//! The files the interface reads. On a PC these are plain `std::fs` calls. A
//! browser has no file system: the page holds the config folder ([`CONFIG_DIR`])
//! and the bundled files ([`ASSETS_DIR`]) and hands them over by path.

use std::io;
use std::path::Path;
#[cfg(not(target_arch = "wasm32"))]
use std::path::PathBuf;

/// The virtual config folder in a browser.
pub const CONFIG_DIR: &str = "/config";
/// The bundled files in a browser.
pub const ASSETS_DIR: &str = "/assets";

#[cfg(not(target_arch = "wasm32"))]
pub fn read(path: &Path) -> io::Result<Vec<u8>> {
    std::fs::read(path)
}

#[cfg(not(target_arch = "wasm32"))]
pub fn is_file(path: &Path) -> bool {
    path.is_file()
}

/// Every entry of a folder, in no order.
#[cfg(not(target_arch = "wasm32"))]
pub fn list(dir: &Path) -> io::Result<Vec<PathBuf>> {
    std::fs::read_dir(dir)?.map(|entry| entry.map(|e| e.path())).collect()
}

pub fn read_to_string(path: &Path) -> io::Result<String> {
    String::from_utf8(read(path)?).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
}

#[cfg(target_arch = "wasm32")]
pub use page::{Copied, Page, Pasted, at_home, copy_text, is_file, list, paste_text, play_wav, read, set_page};

#[cfg(target_arch = "wasm32")]
mod page {
    use std::io;
    use std::path::{Path, PathBuf};
    use std::sync::OnceLock;

    use base64::Engine;
    use base64::engine::general_purpose::STANDARD;

    /// Hears whether the browser copied the text.
    pub type Copied = Box<dyn FnOnce(bool)>;
    /// Hears the text on the clipboard; None when the browser refused.
    pub type Pasted = Box<dyn FnOnce(Option<String>)>;

    /// What the page does for the interface (launcher/web/src/lib.rs).
    #[derive(Clone, Copy)]
    pub struct Page {
        /// A file's content. A path that ends in `/` answers with the names in
        /// that folder as a JSON list.
        pub read_file: fn(&str) -> Option<Vec<u8>>,
        /// Starts a sound held in memory; false when it could not start.
        pub play_wav: fn(&'static [u8]) -> bool,
        /// The home screen is in front with nothing open on it, or no longer.
        pub at_home: fn(bool),
        /// The clipboard. A browser allows it only when it is asked inside the
        /// person's key press or click, and answers later.
        pub copy_text: fn(&str, Copied),
        pub paste_text: fn(Pasted),
    }

    static PAGE: OnceLock<Page> = OnceLock::new();

    /// Called once, before the window is made. A second call changes nothing.
    pub fn set_page(page: Page) {
        let _ = PAGE.set(page);
    }

    pub fn play_wav(wav: &'static [u8]) -> bool {
        PAGE.get().is_some_and(|page| (page.play_wav)(wav))
    }

    pub fn at_home(home: bool) {
        if let Some(page) = PAGE.get() {
            (page.at_home)(home);
        }
    }

    pub fn copy_text(text: &str, copied: Copied) {
        match PAGE.get() {
            Some(page) => (page.copy_text)(text, copied),
            None => copied(false),
        }
    }

    pub fn paste_text(pasted: Pasted) {
        match PAGE.get() {
            Some(page) => (page.paste_text)(pasted),
            None => pasted(None),
        }
    }

    fn ask(path: &str) -> io::Result<Vec<u8>> {
        PAGE.get()
            .and_then(|page| (page.read_file)(path))
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, format!("{path} is not there")))
    }

    pub fn read(path: &Path) -> io::Result<Vec<u8>> {
        Ok(unpacked(ask(&path.to_string_lossy())?))
    }

    pub fn is_file(path: &Path) -> bool {
        ask(&path.to_string_lossy()).is_ok()
    }

    pub fn list(dir: &Path) -> io::Result<Vec<PathBuf>> {
        let names = ask(&format!("{}/", dir.to_string_lossy()))?;
        let names: Vec<String> =
            serde_json::from_slice(&names).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
        // A name may come with the folders before it (`apps/news.json`).
        Ok(names.iter().filter_map(|name| Path::new(name).file_name()).map(|name| dir.join(name)).collect())
    }

    /// The page's config folder holds text only: a picture is kept there as a
    /// `data:` address.
    fn unpacked(bytes: Vec<u8>) -> Vec<u8> {
        let Some(rest) = bytes.strip_prefix(b"data:") else { return bytes };
        let Some(comma) = rest.iter().position(|&b| b == b',') else { return bytes };
        let (kind, body) = (&rest[..comma], &rest[comma + 1..]);
        if !kind.ends_with(b";base64") {
            return bytes;
        }
        STANDARD.decode(body).unwrap_or(bytes)
    }
}
