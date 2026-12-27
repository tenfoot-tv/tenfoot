//! The bundled icon set: original SVGs in `resources/icons/<name>.svg`
//! (generic categories, no brand logos). Each is a full square with its own
//! colour, so the dominant colour gives the tile a matching background.

use std::path::{Path, PathBuf};

use image::RgbaImage;

use super::{ICON_SIZE, picture};
use crate::apps::{AppEntry, Launch};

/// One icon of the set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BundledIcon {
    pub name: &'static str,
    /// What the settings screen shows under the picture.
    pub label: &'static str,
    /// Words in an app's name or address that pick this icon automatically.
    keywords: &'static [&'static str],
}

/// The whole set, in the order the settings grid shows it.
pub const ICONS: &[BundledIcon] = &[
    BundledIcon { name: "tv", label: "TV", keywords: &["tv", "television", "channel", "live", "iptv"] },
    BundledIcon { name: "film", label: "Films", keywords: &["film", "movie", "cinema", "stremio", "flix"] },
    BundledIcon { name: "music", label: "Music", keywords: &["music", "song", "spotify", "tunes"] },
    BundledIcon { name: "radio", label: "Radio", keywords: &["radio", "podcast", "fm"] },
    BundledIcon { name: "game", label: "Games", keywords: &["game", "games", "play", "arcade", "steam", "retro"] },
    BundledIcon { name: "web", label: "Web", keywords: &["web", "browser", "internet", "search"] },
    BundledIcon { name: "news", label: "News", keywords: &["news", "paper", "times", "post", "headlines"] },
    BundledIcon { name: "photos", label: "Photos", keywords: &["photo", "photos", "pictures", "camera", "gallery"] },
    BundledIcon { name: "weather", label: "Weather", keywords: &["weather", "forecast", "met"] },
    BundledIcon { name: "book", label: "Reading", keywords: &["book", "books", "read", "library"] },
    BundledIcon { name: "chat", label: "Calls", keywords: &["call", "chat", "video call", "skype", "zoom", "meet"] },
    BundledIcon { name: "sport", label: "Sport", keywords: &["sport", "sports", "football", "golf", "cricket"] },
    BundledIcon { name: "folder", label: "Files", keywords: &["files", "folder", "documents", "usb"] },
    BundledIcon { name: "settings", label: "Settings", keywords: &["settings", "control", "setup"] },
];

/// Where the set lives on disk.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BundledSet {
    dir: PathBuf,
}

impl BundledSet {
    pub fn new(dir: impl Into<PathBuf>) -> BundledSet {
        BundledSet { dir: dir.into() }
    }

    /// Finds `resources/icons`: `TV_LAUNCHER_RESOURCES` first, then next to the
    /// program and in the folders above it (a development build in `target/`).
    pub fn locate() -> Option<BundledSet> {
        if cfg!(target_arch = "wasm32") {
            return Some(BundledSet::new(Path::new(crate::host::ASSETS_DIR).join("icons")));
        }
        if let Some(dir) = std::env::var_os("TV_LAUNCHER_RESOURCES") {
            return Some(BundledSet::new(Path::new(&dir).join("icons")));
        }
        #[cfg(target_os = "android")]
        let app = crate::android::home()?.join("resources");
        #[cfg(not(target_os = "android"))]
        let app = std::env::current_exe().ok()?;
        app.ancestors()
            .skip(1)
            .take(5)
            .map(|d| d.join("resources").join("icons"))
            .find(|d| d.join("tv.svg").is_file())
            .map(BundledSet::new)
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    pub fn icons(&self) -> &'static [BundledIcon] {
        ICONS
    }

    pub fn contains(name: &str) -> bool {
        ICONS.iter().any(|i| i.name == name)
    }

    /// The SVG file of an icon in the set.
    pub fn path(&self, name: &str) -> Option<PathBuf> {
        BundledSet::contains(name).then(|| self.dir.join(format!("{name}.svg")))
    }

    /// Draws a bundled icon at 512 x 512.
    pub fn render(&self, name: &str) -> Result<RgbaImage, String> {
        let path = self.path(name).ok_or_else(|| format!("there is no bundled icon called \"{name}\""))?;
        let bytes = crate::host::read(&path).map_err(|e| format!("{} could not be read ({e})", path.display()))?;
        picture::render_svg(&bytes, ICON_SIZE)
    }

    /// The icon whose keywords match the app's name or address, if any.
    pub fn guess(app: &AppEntry) -> Option<&'static str> {
        let mut text = app.name.to_lowercase();
        match &app.launch {
            Launch::Website { url, .. } => {
                if let Ok(u) = url::Url::parse(url) {
                    text.push(' ');
                    text.push_str(&u.host_str().unwrap_or_default().replace('.', " "));
                    text.push(' ');
                    text.push_str(&u.path().replace('/', " "));
                }
            }
            Launch::Program { command, .. } => text.push_str(&format!(" {}", file_stem(command))),
            Launch::Shortcut { path } => text.push_str(&format!(" {}", file_stem(path))),
            Launch::BuiltIn { screen } => text.push_str(&format!(" {screen}")),
            Launch::StoreApp { app_user_model_id } => {
                text.push_str(&format!(" {}", app_user_model_id.replace(['.', '_', '!'], " ")))
            }
        }
        let text = text.to_lowercase();
        let words: Vec<&str> = text.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
        ICONS
            .iter()
            .find(|icon| {
                icon.keywords.iter().any(|k| {
                    if k.contains(' ') {
                        text.contains(k)
                    } else {
                        words.iter().any(|w| w == k || (k.len() >= 5 && w.contains(k)))
                    }
                })
            })
            .map(|icon| icon.name)
    }
}

fn file_stem(path: &str) -> String {
    let name = path.rsplit(['/', '\\']).next().unwrap_or(path);
    name.rsplit_once('.').map_or(name, |(stem, _)| stem).to_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::apps::{BrowserChoice, ProfileMode, UserAgent, WindowMode};

    pub(crate) fn repo_set() -> BundledSet {
        BundledSet::new(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../resources/icons"))
    }

    fn site(name: &str, url: &str) -> AppEntry {
        AppEntry {
            schema: 1,
            keep_open: false,
            start_hidden: false,
            id: "x".into(),
            name: name.into(),
            launch: Launch::Website {
                url: url.into(),
                browser: BrowserChoice::Auto,
                window_mode: WindowMode::Fullscreen,
                user_agent: UserAgent::Default,
                profile: ProfileMode::Separate,
                installed_app_id: None,
                block_ads: None,
            },
            icon: Default::default(),
            tile: Default::default(),
            fullscreen: Default::default(),
        }
    }

    #[test]
    fn every_bundled_icon_exists_and_draws() {
        let set = repo_set();
        for icon in ICONS {
            let drawn = set.render(icon.name).unwrap_or_else(|e| panic!("{}: {e}", icon.name));
            assert_eq!(drawn.dimensions(), (ICON_SIZE, ICON_SIZE));
            // Full squares: the corners are opaque, so the tile colour matches.
            assert_eq!(drawn.get_pixel(4, 4).0[3], 255, "{}", icon.name);
            let colors = super::super::tile_colors(&super::super::dominant_color(&drawn).unwrap());
            assert!(super::super::color::label_contrast_ok(&colors), "{}", icon.name);
        }
        assert!(set.render("netflix").is_err());
        assert!(set.render("../secret").is_err());
    }

    #[test]
    fn guesses_from_words_not_brands() {
        assert_eq!(BundledSet::guess(&site("Local News", "https://example.org")), Some("news"));
        assert_eq!(BundledSet::guess(&site("Radio Four", "https://example.org/listen")), Some("radio"));
        assert_eq!(
            BundledSet::guess(&site("Food delivery", "https://example.org")),
            None,
            "no match inside other words"
        );
        assert_eq!(BundledSet::guess(&site("Something", "https://www.weather.example")), Some("weather"));
        assert_eq!(BundledSet::guess(&site("Qwerty", "https://example.org/")), None);
        let mut prog = site("Emulator", "https://x");
        prog.launch =
            Launch::Program { command: "C:\\Games\\RetroArch\\retroarch.exe".into(), args: vec![], working_dir: None };
        assert_eq!(BundledSet::guess(&prog), Some("game"));
    }
}
