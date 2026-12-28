//! Runs the icon order for one tile (`apps::icon_source_order`) and applies
//! the owner's "Change icon" choices. The caller saves the changed app file
//! (`ConfigPaths::save_app`); the daemon is the only writer (CONTRIBUTING.md rule 1).

use std::path::{Path, PathBuf};

use image::RgbaImage;
use url::Url;

use super::ICON_SIZE;
use super::bundled::BundledSet;
use super::color::{TileColors, dominant_color, monogram_color, monogram_letters, tile_colors_for};
use super::discover::{self, Candidate, PageLinks};
use super::fetch::{self, Fetcher};
use super::picture::{self, Crop};
use super::store::{IconStore, Shelf};
use crate::apps::{AppEntry, IconRef, IconSource, Launch, ResolvedIcon, icon_source_order};
use crate::skin::HexColor;

/// Pictures smaller than this (a 16-pixel favicon) look like mud on a TV, so
/// the next source is tried instead. Scalable pictures always pass.
pub const MIN_SIDE: u32 = 48;

/// Reads the icon inside a program (.exe, .lnk). Windows: `windows::WindowsExeIcons`.
pub trait ExeIcons {
    fn extract(&self, path: &Path) -> Result<RgbaImage, String>;
}

/// For platforms without an extractor (and tests).
pub struct NoExeIcons;

impl ExeIcons for NoExeIcons {
    fn extract(&self, _path: &Path) -> Result<RgbaImage, String> {
        Err("reading icons from programs needs Windows".into())
    }
}

/// Where automatic icons may come from.
pub struct IconSources<'a> {
    pub fetcher: &'a dyn Fetcher,
    pub exe: &'a dyn ExeIcons,
    pub bundled: Option<&'a BundledSet>,
    /// The active theme pack's folder; its icon pack is `icons/<app id>.(png|svg|jpg|ico)`.
    pub pack_dir: Option<&'a Path>,
}

/// The result of automatic discovery, with what was tried in plain words.
#[derive(Clone, Debug, PartialEq)]
pub struct Resolution {
    pub icon: ResolvedIcon,
    pub tried: Vec<String>,
}

/// Runs the order for `app`, skipping the owner's choice (that is never
/// automatic), and caches the winner in `icons/auto/`. Never fails: the
/// monogram is the last resort. Store the result in `app.icon.resolved`.
pub fn resolve_auto(app: &AppEntry, sources: &IconSources, store: &IconStore) -> Resolution {
    let mut tried = Vec::new();
    let mut web: Option<PageLinks> = None;
    for &source in icon_source_order(&app.launch) {
        let found = match source {
            IconSource::Custom | IconSource::Monogram => continue,
            // No active pack is the normal case, not worth a line in the log.
            IconSource::ThemePack if sources.pack_dir.is_none() => continue,
            IconSource::ThemePack => pack_icon(sources.pack_dir, &app.id),
            IconSource::Manifest | IconSource::AppleTouch | IconSource::Favicon => {
                let Launch::Website { url, .. } = &app.launch else { continue };
                let links = web.get_or_insert_with(|| page_links(url, sources.fetcher, &mut tried));
                web_icon(source, links, sources.fetcher, &mut tried)
            }
            IconSource::Executable => program_path(&app.launch).and_then(|p| sources.exe.extract(&p)),
            IconSource::Bundled => match (sources.bundled, BundledSet::guess(app)) {
                (Some(set), Some(name)) => set.render(name),
                (None, _) => Err("the bundled icon set was not found".into()),
                (_, None) => Err("no bundled icon matches the name".into()),
            },
        };
        match found.and_then(usable) {
            Ok(picture) => {
                let icon = picture::to_icon(&picture);
                match store.save(Shelf::Auto, &app.id, &icon) {
                    Ok(file) => {
                        tried.push(format!("{}: found", source_name(source)));
                        return Resolution {
                            icon: ResolvedIcon { source, file, dominant_color: dominant_color(&icon) },
                            tried,
                        };
                    }
                    Err(e) => tried.push(format!("{}: {e}", source_name(source))),
                }
            }
            Err(e) => tried.push(format!("{}: {e}", source_name(source))),
        }
    }
    store.remove(Shelf::Auto, &app.id);
    tried.push("monogram: used".into());
    Resolution {
        icon: ResolvedIcon {
            source: IconSource::Monogram,
            file: String::new(),
            dominant_color: Some(monogram_color(&app.id)),
        },
        tried,
    }
}

fn usable(picture: RgbaImage) -> Result<RgbaImage, String> {
    if picture.width().min(picture.height()) < MIN_SIDE {
        return Err(format!("too small ({} x {} pixels)", picture.width(), picture.height()));
    }
    if picture::is_blank(&picture) {
        return Err("the picture is empty".into());
    }
    Ok(picture)
}

/// Plain name of a source for `launcherctl icons refresh` output.
pub fn source_name(source: IconSource) -> &'static str {
    match source {
        IconSource::Custom => "your own choice",
        IconSource::ThemePack => "theme pack",
        IconSource::Manifest => "web app manifest",
        IconSource::AppleTouch => "apple-touch-icon",
        IconSource::Favicon => "favicon",
        IconSource::Executable => "program icon",
        IconSource::Bundled => "bundled set",
        IconSource::Monogram => "monogram",
    }
}

fn pack_icon(pack_dir: Option<&Path>, id: &str) -> Result<RgbaImage, String> {
    let dir = pack_dir.ok_or("no theme pack is active")?.join("icons");
    for ext in ["png", "svg", "jpg", "ico"] {
        let path = dir.join(format!("{id}.{ext}"));
        if path.is_file() {
            return read_picture(&path).and_then(|bytes| picture::decode(&bytes));
        }
    }
    Err("the theme pack has no icon for this app".into())
}

/// Fetches the page once. When it cannot be read, the usual root addresses
/// (`/favicon.ico`, `/apple-touch-icon.png`) are still tried.
fn page_links(url: &str, fetcher: &dyn Fetcher, tried: &mut Vec<String>) -> PageLinks {
    let Ok(start) = Url::parse(url) else {
        tried.push(format!("page: \"{url}\" is not a web address"));
        return PageLinks::default();
    };
    match fetch_first(&discover::https_first(&start), fetcher, fetch::PAGE_LIMIT) {
        Ok((final_url, body)) => discover::parse_page(&String::from_utf8_lossy(&body), &final_url),
        Err(e) => {
            tried.push(format!("page: {e}"));
            discover::parse_page("", &start)
        }
    }
}

fn web_icon(
    source: IconSource,
    links: &PageLinks,
    fetcher: &dyn Fetcher,
    tried: &mut Vec<String>,
) -> Result<RgbaImage, String> {
    let candidates: Vec<Candidate> = match source {
        IconSource::Manifest => {
            let manifest_url = links.manifest.as_ref().ok_or("the page has no web app manifest")?;
            let (final_url, body) = fetch_first(&discover::https_first(manifest_url), fetcher, fetch::MANIFEST_LIMIT)?;
            let info = discover::parse_manifest(&String::from_utf8_lossy(&body), &final_url)?;
            info.icons
        }
        IconSource::AppleTouch => links.apple_touch.clone(),
        _ => links.favicons.clone(),
    };
    if candidates.is_empty() {
        return Err("no icon is listed".into());
    }
    for candidate in candidates {
        match fetch_first(&discover::https_first(&candidate.url), fetcher, fetch::IMAGE_LIMIT)
            .and_then(|(_, body)| picture::decode(&body))
            .and_then(usable)
        {
            Ok(picture) => return Ok(picture),
            Err(e) => {
                let url = candidate.url.as_str();
                let detail = if e.contains(url) { e } else { format!("{url} {e}") };
                tried.push(format!("{}: {detail}", source_name(source)));
            }
        }
    }
    Err("none of the listed icons could be used".into())
}

fn fetch_first(urls: &[Url], fetcher: &dyn Fetcher, limit: usize) -> Result<(Url, Vec<u8>), String> {
    let mut last = String::from("nothing to download");
    for url in urls {
        match fetcher.get(url.as_str(), limit) {
            Ok(done) => {
                let final_url = Url::parse(&done.final_url).unwrap_or_else(|_| url.clone());
                return Ok((final_url, done.body));
            }
            Err(e) => last = e,
        }
    }
    Err(last)
}

/// The file whose icon a program tile shows. Commands without a folder are
/// looked up on `PATH`, as Windows would.
pub fn program_path(launch: &Launch) -> Result<PathBuf, String> {
    match launch {
        Launch::Program { command, .. } => find_program(command).ok_or_else(|| format!("{command} was not found")),
        Launch::Shortcut { path } => Ok(PathBuf::from(path)),
        // Not a file there: the ID is what Android finds the icon by.
        Launch::StoreApp { app_user_model_id } if cfg!(target_os = "android") => Ok(PathBuf::from(app_user_model_id)),
        Launch::StoreApp { .. } => Err("icons of Store apps are not read yet".into()),
        Launch::Website { .. } => Err("a website has no program".into()),
        Launch::BuiltIn { .. } => Err("Tenfoot's own screens have no program".into()),
    }
}

fn find_program(command: &str) -> Option<PathBuf> {
    let path = Path::new(command);
    if path.components().count() > 1 || path.is_absolute() {
        return path.is_file().then(|| path.to_path_buf());
    }
    let names = if path.extension().is_some() {
        vec![command.to_owned()]
    } else {
        vec![format!("{command}.exe"), command.to_owned()]
    };
    std::env::split_paths(&std::env::var_os("PATH")?)
        .flat_map(|dir| names.iter().map(move |n| dir.join(n)))
        .find(|p| p.is_file())
}

/// Reads a picture file from a folder or USB stick, refusing very large files.
pub fn read_picture(path: &Path) -> Result<Vec<u8>, String> {
    let meta = std::fs::metadata(path).map_err(|e| format!("{} could not be opened ({e})", path.display()))?;
    if !meta.is_file() {
        return Err(format!("{} is not a file", path.display()));
    }
    if meta.len() > picture::MAX_FILE_BYTES {
        return Err(format!("{} is too large for an icon (the limit is 20 MB)", path.display()));
    }
    std::fs::read(path).map_err(|e| format!("{} could not be read ({e})", path.display()))
}

// ---- The owner's choices ("Change icon") ----

/// A picture from the bundled set.
pub fn set_bundled(app: &mut AppEntry, name: &str, store: &IconStore) -> Result<(), String> {
    if !BundledSet::contains(name) {
        return Err(format!("there is no bundled icon called \"{name}\""));
    }
    store.remove(Shelf::Custom, &app.id);
    app.icon.custom = Some(IconRef::Bundled { name: name.into() });
    Ok(())
}

/// A picture (PNG, JPG, ICO, SVG) cropped and fitted as the owner chose in the preview.
/// A picture the person chose themselves: never recoloured (Themed icons).
pub fn set_picture(app: &mut AppEntry, bytes: &[u8], crop: &Crop, store: &IconStore) -> Result<(), String> {
    set_decoded(app, &picture::decode(bytes)?, crop, store, false)
}

/// An already decoded picture (from a file, a program, an app logo or the
/// internet), cropped and fitted. `themable`: a look may recolour it (not a
/// picture from a folder or USB stick).
pub fn set_decoded(
    app: &mut AppEntry,
    decoded: &RgbaImage,
    crop: &Crop,
    store: &IconStore,
    themable: bool,
) -> Result<(), String> {
    let icon = picture::crop_and_fit(decoded, crop, ICON_SIZE);
    if picture::is_blank(&icon) {
        return Err("the picture is empty".into());
    }
    let file = store.save(Shelf::Custom, &app.id, &icon)?;
    app.icon.custom = Some(IconRef::Cached { file, themable });
    Ok(())
}

/// The icon inside a program's .exe (or a shortcut's target).
pub fn set_from_program(
    app: &mut AppEntry,
    exe: &Path,
    extractor: &dyn ExeIcons,
    store: &IconStore,
) -> Result<(), String> {
    let picture = extractor.extract(exe)?;
    let icon = picture::to_icon(&picture);
    let file = store.save(Shelf::Custom, &app.id, &icon)?;
    app.icon.custom = Some(IconRef::Cached { file, themable: true });
    Ok(())
}

/// "Reset to automatic": forgets the owner's choice and its cached picture.
pub fn reset(app: &mut AppEntry, store: &IconStore) {
    app.icon.custom = None;
    store.remove(Shelf::Custom, &app.id);
}

/// The crop-and-fit preview the TV shows before the owner confirms: a small
/// PNG and the colour an automatic tile background would take from it.
pub fn preview(bytes: &[u8], crop: &Crop, size: u32) -> Result<(Vec<u8>, TileColors), String> {
    preview_decoded(&picture::decode(bytes)?, crop, size)
}

/// `preview` for an already decoded picture.
pub fn preview_decoded(decoded: &RgbaImage, crop: &Crop, size: u32) -> Result<(Vec<u8>, TileColors), String> {
    let icon = picture::crop_and_fit(decoded, crop, size.clamp(64, ICON_SIZE));
    if picture::is_blank(&icon) {
        return Err("the picture is empty".into());
    }
    let colors = tile_colors_for(&Default::default(), dominant_color(&icon).as_ref(), &monogram_color("preview"));
    Ok((picture::encode_png(&icon), colors))
}

// ---- What the home screen shows ----

/// The picture a tile shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TileLookIcon {
    /// A PNG or SVG file on disk (the daemon serves it to the UI).
    Image {
        path: PathBuf,
    },
    Monogram {
        letters: String,
    },
}

/// The file of the picture a tile shows, `None` for its letters: `tile_look`'s
/// choice without reading the picture.
pub fn icon_file(app: &AppEntry, store: &IconStore, bundled: Option<&BundledSet>) -> Option<PathBuf> {
    let custom = match &app.icon.custom {
        Some(IconRef::Bundled { name }) => bundled.and_then(|set| set.path(name)),
        Some(IconRef::Cached { file, .. }) => store.path_of(file),
        None => None,
    };
    let automatic = || app.icon.resolved.as_ref().and_then(|r| store.path_of(&r.file)).filter(|p| p.is_file());
    custom.filter(|p| p.is_file()).or_else(automatic)
}

/// A tile's icon and colours, the owner's choice first (`docs/contracts.md` §1).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TileLook {
    pub icon: TileLookIcon,
    pub source: IconSource,
    pub colors: TileColors,
}

/// Works out what a tile shows from its app file. A missing cached file falls
/// back to the automatic icon and then to the monogram, never to nothing.
pub fn tile_look(app: &AppEntry, store: &IconStore, bundled: Option<&BundledSet>) -> TileLook {
    let monogram = monogram_color(&app.id);
    let custom = match &app.icon.custom {
        Some(IconRef::Bundled { name }) => bundled.and_then(|set| {
            let path = set.path(name).filter(|p| p.is_file())?;
            let dominant = set.render(name).ok().and_then(|pic| dominant_color(&pic));
            Some((path, dominant))
        }),
        Some(IconRef::Cached { file, .. }) => store.path_of(file).filter(|p| p.is_file()).map(|path| {
            let dominant = store.load(file).ok().and_then(|pic| dominant_color(&pic));
            (path, dominant)
        }),
        None => None,
    };
    let (icon, source, dominant): (TileLookIcon, IconSource, Option<HexColor>) = if let Some((path, dominant)) = custom
    {
        (TileLookIcon::Image { path }, IconSource::Custom, dominant)
    } else {
        match app.icon.resolved.as_ref().and_then(|r| Some((r, store.path_of(&r.file).filter(|p| p.is_file())?))) {
            Some((r, path)) => (TileLookIcon::Image { path }, r.source, r.dominant_color.clone()),
            None => (
                TileLookIcon::Monogram { letters: monogram_letters(&app.name) },
                IconSource::Monogram,
                Some(monogram.clone()),
            ),
        }
    };
    TileLook { icon, source, colors: tile_colors_for(&app.tile.background, dominant.as_ref(), &monogram) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::apps::{BrowserChoice, ProfileMode, TileBackground, UserAgent, WindowMode};
    use crate::icons::fetch::tests::FakeFetcher;
    use crate::icons::picture::tests::{png_of, two_colour};
    use crate::icons::store::tests::temp_paths;
    use image::Rgba;

    fn site(id: &str, url: &str) -> AppEntry {
        AppEntry {
            schema: 1,
            keep_open: false,
            start_hidden: false,
            id: id.into(),
            name: "Example TV".into(),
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

    fn solid(side: u32, rgb: [u8; 3]) -> Vec<u8> {
        png_of(&RgbaImage::from_pixel(side, side, Rgba([rgb[0], rgb[1], rgb[2], 255])))
    }

    fn bundled() -> BundledSet {
        BundledSet::new(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../resources/icons"))
    }

    struct FakeExe(Result<RgbaImage, String>);
    impl ExeIcons for FakeExe {
        fn extract(&self, _path: &Path) -> Result<RgbaImage, String> {
            self.0.clone()
        }
    }

    fn sources<'a>(fetcher: &'a FakeFetcher, set: &'a BundledSet, pack: Option<&'a Path>) -> IconSources<'a> {
        IconSources { fetcher, exe: &NoExeIcons, bundled: Some(set), pack_dir: pack }
    }

    const PAGE: &str = r#"<html><head>
        <link rel="manifest" href="/manifest.json">
        <link rel="apple-touch-icon" href="/touch.png">
        <link rel="icon" href="/fav.png" sizes="32x32">
        </head></html>"#;

    #[test]
    fn manifest_wins_and_is_cached_at_its_own_size() {
        let paths = temp_paths("manifest");
        let store = IconStore::new(&paths);
        let fetcher = FakeFetcher::default()
            .redirect("https://tv.example/", "https://tv.example/home")
            .serve("https://tv.example/home", PAGE)
            .serve(
                "https://tv.example/manifest.json",
                r#"{"icons":[{"src":"/big.png","sizes":"256x256"},{"src":"/broken.png","sizes":"512x512"}]}"#,
            )
            .serve("https://tv.example/broken.png", "not a picture")
            .serve("https://tv.example/big.png", solid(256, [200, 30, 40]));
        let set = bundled();
        let found = resolve_auto(&site("tv", "http://tv.example/"), &sources(&fetcher, &set, None), &store);
        assert_eq!(found.icon.source, IconSource::Manifest, "{:?}", found.tried);
        let cached = store.load(&found.icon.file).unwrap();
        assert_eq!(cached.dimensions(), (256, 256), "a 256 px icon is not blown up to 512");
        assert_eq!(found.icon.dominant_color, Some(HexColor::parse("#c81e28").unwrap()));
        // https was tried first; the page was fetched once; the broken 512 was skipped.
        let asked = fetcher.asked.borrow();
        assert_eq!(asked[0], "https://tv.example/");
        assert_eq!(asked.iter().filter(|u| u.ends_with("/home") || u.ends_with(".example/")).count(), 1);
        assert!(found.tried.iter().any(|t| t.contains("broken.png")), "{:?}", found.tried);
        let _ = std::fs::remove_dir_all(&paths.root);
    }

    #[test]
    fn falls_through_apple_touch_and_tiny_favicon_to_bundled_then_monogram() {
        let paths = temp_paths("fallback");
        let store = IconStore::new(&paths);
        let set = bundled();
        // No manifest file, apple-touch missing, favicon too small.
        let fetcher = FakeFetcher::default()
            .serve("https://daily.example/", PAGE)
            .serve("https://daily.example/fav.png", solid(32, [0, 0, 0]));
        let mut app = site("paper", "https://daily.example/");
        app.name = "Daily News".into();
        let found = resolve_auto(&app, &sources(&fetcher, &set, None), &store);
        assert_eq!(found.icon.source, IconSource::Bundled, "{:?}", found.tried);
        assert!(found.tried.iter().any(|t| t.contains("too small")), "{:?}", found.tried);

        // Offline and no keyword: monogram, and the old auto file is removed.
        let offline = FakeFetcher::default();
        app.name = "Qwerty".into();
        let old = store.path_of(&found.icon.file).unwrap();
        let found = resolve_auto(&app, &sources(&offline, &set, None), &store);
        assert_eq!(found.icon.source, IconSource::Monogram);
        assert_eq!(found.icon.file, "");
        assert!(!old.exists());
        assert!(found.tried.iter().any(|t| t.starts_with("page:")));
        let _ = std::fs::remove_dir_all(&paths.root);
    }

    #[test]
    fn apple_touch_and_favicon_in_order() {
        let paths = temp_paths("touch");
        let store = IconStore::new(&paths);
        let set = bundled();
        let fetcher = FakeFetcher::default()
            .serve("https://a.example/", PAGE)
            .serve("https://a.example/touch.png", solid(180, [10, 120, 10]))
            .serve("https://a.example/fav.png", solid(64, [0, 0, 200]));
        let found = resolve_auto(&site("a", "https://a.example/"), &sources(&fetcher, &set, None), &store);
        assert_eq!(found.icon.source, IconSource::AppleTouch);
        let fetcher = FakeFetcher::default()
            .serve("https://a.example/", PAGE)
            .serve("https://a.example/fav.png", solid(64, [0, 0, 200]));
        let found = resolve_auto(&site("a", "https://a.example/"), &sources(&fetcher, &set, None), &store);
        assert_eq!(found.icon.source, IconSource::Favicon);
        let _ = std::fs::remove_dir_all(&paths.root);
    }

    #[test]
    fn theme_pack_beats_automatic_but_not_the_owner() {
        let paths = temp_paths("pack");
        let store = IconStore::new(&paths);
        let set = bundled();
        let pack = paths.root.join("themes").join("warm");
        std::fs::create_dir_all(pack.join("icons")).unwrap();
        std::fs::write(pack.join("icons").join("tv.png"), solid(128, [250, 200, 0])).unwrap();
        let fetcher = FakeFetcher::default().serve("https://tv.example/", PAGE);
        let mut app = site("tv", "https://tv.example/");
        let found = resolve_auto(&app, &sources(&fetcher, &set, Some(&pack)), &store);
        assert_eq!(found.icon.source, IconSource::ThemePack);
        assert!(fetcher.asked.borrow().is_empty(), "nothing is downloaded when the pack has the icon");
        app.icon.resolved = Some(found.icon);

        set_bundled(&mut app, "music", &store).unwrap();
        let look = tile_look(&app, &store, Some(&set));
        assert_eq!(look.source, IconSource::Custom);
        assert_eq!(look.icon, TileLookIcon::Image { path: set.path("music").unwrap() });

        reset(&mut app, &store);
        assert_eq!(tile_look(&app, &store, Some(&set)).source, IconSource::ThemePack);
        let _ = std::fs::remove_dir_all(&paths.root);
    }

    #[test]
    fn programs_use_the_exe_then_bundled() {
        let paths = temp_paths("exe");
        let store = IconStore::new(&paths);
        let set = bundled();
        let fetcher = FakeFetcher::default();
        let mut app = site("game", "https://x.example");
        app.name = "Retro Games".into();
        let me = std::env::current_exe().unwrap();
        app.launch = Launch::Program { command: me.display().to_string(), args: vec![], working_dir: None };
        let exe = FakeExe(Ok(RgbaImage::from_pixel(256, 256, Rgba([0, 90, 200, 255]))));
        let src = IconSources { fetcher: &fetcher, exe: &exe, bundled: Some(&set), pack_dir: None };
        assert_eq!(resolve_auto(&app, &src, &store).icon.source, IconSource::Executable);
        let broken = FakeExe(Err("no icon".into()));
        let src = IconSources { exe: &broken, ..src };
        assert_eq!(resolve_auto(&app, &src, &store).icon.source, IconSource::Bundled);
        assert!(fetcher.asked.borrow().is_empty(), "programs never touch the network");

        app.launch = Launch::Program { command: "surely-not-a-program-x9".into(), args: vec![], working_dir: None };
        assert!(program_path(&app.launch).is_err());
        let _ = std::fs::remove_dir_all(&paths.root);
    }

    #[test]
    fn owner_picture_is_cropped_saved_and_reset() {
        let paths = temp_paths("owner");
        let store = IconStore::new(&paths);
        let mut app = site("photos", "https://p.example");
        let fill = Crop { mode: picture::FitMode::Fill, ..Crop::default() };
        set_picture(&mut app, &png_of(&two_colour(300, 100)), &fill, &store).unwrap();
        let Some(IconRef::Cached { file, themable: false }) = app.icon.custom.clone() else { panic!("{:?}", app.icon) };
        assert!(file.starts_with("custom/photos-"));
        let saved = store.load(&file).unwrap();
        assert_eq!(saved.dimensions(), (ICON_SIZE, ICON_SIZE));
        assert!(saved.pixels().all(|p| p.0[3] == 255));

        assert!(set_picture(&mut app, b"not a picture", &fill, &store).is_err());
        assert_eq!(
            app.icon.custom,
            Some(IconRef::Cached { file: file.clone(), themable: false }),
            "a failed choice changes nothing"
        );
        assert!(set_bundled(&mut app, "brand-logo", &store).is_err());

        let exe = FakeExe(Ok(RgbaImage::from_pixel(48, 48, Rgba([9, 9, 9, 255]))));
        set_from_program(&mut app, Path::new("C:/x.exe"), &exe, &store).unwrap();
        assert!(!store.path_of(&file).unwrap().exists(), "the earlier owner picture is replaced");
        assert!(
            matches!(app.icon.custom, Some(IconRef::Cached { themable: true, .. })),
            "a program's icon may take a look's colours"
        );

        reset(&mut app, &store);
        assert_eq!(app.icon.custom, None);
        let look = tile_look(&app, &store, None);
        assert_eq!(look.icon, TileLookIcon::Monogram { letters: "ET".into() });
        let _ = std::fs::remove_dir_all(&paths.root);
    }

    #[test]
    fn preview_and_tile_colours() {
        let (png, colors) = preview(&solid(100, [255, 210, 63]), &Crop::default(), 256).unwrap();
        assert_eq!(picture::decode(&png).unwrap().dimensions(), (256, 256));
        assert!(crate::icons::color::label_contrast_ok(&colors));

        let paths = temp_paths("look");
        let store = IconStore::new(&paths);
        let mut app = site("look", "https://l.example");
        app.tile.background = TileBackground::Color { color: HexColor::parse("#ffffff").unwrap() };
        let look = tile_look(&app, &store, None);
        assert_eq!(look.colors.background.as_str(), "#ffffff");
        assert_eq!(look.colors.foreground.as_str(), "#111111");
        // A resolved file that went missing falls back to the monogram.
        app.icon.resolved = Some(ResolvedIcon {
            source: IconSource::Favicon,
            file: "auto/look-00000000.png".into(),
            dominant_color: None,
        });
        assert_eq!(tile_look(&app, &store, None).source, IconSource::Monogram);
    }
}
