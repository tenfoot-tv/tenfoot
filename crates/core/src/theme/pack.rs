//! Theme packs (plan §4.8, brief §4): a zip file for sharing a complete theme.
//!
//! Layout (known names only; anything else refuses the pack):
//!
//! | Path | What | Limit |
//! |---|---|---|
//! | `skin.json` | the `SkinV1` (required) | 32 KB |
//! | `theme.css` | optional style sheet, checked by [`super::css::check_css`] | 32 KB |
//! | `wallpapers/<name>.jpg/.jpeg/.png/.webp` | wallpapers, at most screen size | 8 MB each |
//! | `icons/<name>.png/.svg` | icon pack (feature A: replaces automatic icons) | 512 KB, 512 × 512 |
//! | `sounds/<name>.wav/.ogg` | UI sounds (off unless the owner turns them on) | 1 MB each |
//! | `readme.txt`, `license.txt` | for people | 64 KB |
//!
//! `<name>` is `a-z`, `0-9`, `-`, `_`, 1–60 characters. At most 64 files and
//! 32 MB in all. Sizes are measured while reading, never trusted from the zip
//! header. A pack never carries code: shells are built into the launcher.

use std::fs;
use std::io::{self, Cursor, Read};
use std::path::{Path, PathBuf};

use image::{ImageFormat, ImageReader};

use crate::skin::{SKIN_VERSION, SkinV1, WallpaperRef};

use super::css::{MAX_CSS_BYTES, check_css};
use super::shells::validate_skin;

/// Limits for one pack. [`PackLimits::for_screen`] sets the image size.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PackLimits {
    /// Size of the zip file itself.
    pub max_pack_bytes: u64,
    pub max_files: usize,
    /// All files together, uncompressed.
    pub max_total_bytes: u64,
    pub max_wallpaper_bytes: u64,
    pub max_icon_bytes: u64,
    pub max_sound_bytes: u64,
    pub max_text_bytes: u64,
    /// Wallpapers may be at most the screen size (plan §4.8).
    pub screen_width: u32,
    pub screen_height: u32,
    pub max_icon_px: u32,
}

impl PackLimits {
    pub fn for_screen(width: u32, height: u32) -> PackLimits {
        PackLimits { screen_width: width, screen_height: height, ..PackLimits::default() }
    }
}

impl Default for PackLimits {
    /// A 1920 × 1080 screen (the Wyse on a TV).
    fn default() -> PackLimits {
        PackLimits {
            max_pack_bytes: 32 << 20,
            max_files: 64,
            max_total_bytes: 32 << 20,
            max_wallpaper_bytes: 8 << 20,
            max_icon_bytes: 512 << 10,
            max_sound_bytes: 1 << 20,
            max_text_bytes: 64 << 10,
            screen_width: 1920,
            screen_height: 1080,
            max_icon_px: 512,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PackFileKind {
    Skin,
    Css,
    Wallpaper,
    Icon,
    Sound,
    Text,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PackFile {
    /// Path inside the pack, lower case, `/` separated.
    pub path: String,
    pub kind: PackFileKind,
    pub bytes: Vec<u8>,
}

/// A pack that passed every check.
#[derive(Clone, Debug, PartialEq)]
pub struct ThemePack {
    pub skin: SkinV1,
    pub css: Option<String>,
    pub files: Vec<PackFile>,
}

/// Why a pack was refused. [`PackError::message`] is for the TV.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PackError {
    NotAZip,
    TooBig,
    TooManyFiles,
    /// A path that is not one of the known names.
    UnknownFile(String),
    FileTooBig(String),
    Encrypted(String),
    NoSkin,
    NewerVersion(u32),
    BadSkin(Vec<String>),
    /// The skin names `pack:<file>` that is not a wallpaper in the pack.
    MissingWallpaper(String),
    NotAnImage(String),
    ImageTooLarge {
        path: String,
        width: u32,
        height: u32,
    },
    UnsafeIcon(String),
    BadSound(String),
    UnsafeCss(Vec<String>),
}

impl PackError {
    pub fn message(&self) -> String {
        match self {
            PackError::NotAZip => "This file is not a theme pack (it is not a zip file).".into(),
            PackError::TooBig => "This theme pack is too large.".into(),
            PackError::TooManyFiles => "This theme pack has too many files.".into(),
            PackError::UnknownFile(p) => format!("This theme pack has a file the launcher does not accept: {p}."),
            PackError::FileTooBig(p) => format!("A file in this theme pack is too large: {p}."),
            PackError::Encrypted(p) => format!("A file in this theme pack is locked with a password: {p}."),
            PackError::NoSkin => "This theme pack has no skin.json.".into(),
            PackError::NewerVersion(v) => {
                format!("This theme pack is from a newer launcher (version {v}). Update the launcher to use it.")
            }
            PackError::BadSkin(p) => format!("This theme cannot be used: {}.", p.join("; ")),
            PackError::MissingWallpaper(p) => format!("The wallpaper {p} is missing from this theme pack."),
            PackError::NotAnImage(p) => format!("This picture in the theme pack cannot be read: {p}."),
            PackError::ImageTooLarge { path, width, height } => {
                format!("The picture {path} is {width} × {height}, larger than the screen.")
            }
            PackError::UnsafeIcon(p) => format!("The icon {p} is not allowed (it contains a script or a web address)."),
            PackError::BadSound(p) => format!("This sound in the theme pack cannot be used: {p}."),
            PackError::UnsafeCss(p) => format!("The style sheet in this theme pack is not allowed: {}.", p.join("; ")),
        }
    }
}

/// The kind of a known path, or `None`.
pub fn classify(path: &str) -> Option<PackFileKind> {
    match path {
        "skin.json" => return Some(PackFileKind::Skin),
        "theme.css" => return Some(PackFileKind::Css),
        "readme.txt" | "license.txt" => return Some(PackFileKind::Text),
        _ => {}
    }
    let (folder, file) = path.split_once('/')?;
    let (stem, ext) = file.rsplit_once('.')?;
    let stem_ok = (1..=60).contains(&stem.len())
        && stem.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_');
    if !stem_ok {
        return None;
    }
    match (folder, ext) {
        ("wallpapers", "jpg" | "jpeg" | "png" | "webp") => Some(PackFileKind::Wallpaper),
        ("icons", "png" | "svg") => Some(PackFileKind::Icon),
        ("sounds", "wav" | "ogg") => Some(PackFileKind::Sound),
        _ => None,
    }
}

/// Reads and checks a pack from its bytes. Nothing is written anywhere.
pub fn read_pack(bytes: &[u8], limits: &PackLimits) -> Result<ThemePack, PackError> {
    if bytes.len() as u64 > limits.max_pack_bytes {
        return Err(PackError::TooBig);
    }
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).map_err(|_| PackError::NotAZip)?;
    if zip.len() > limits.max_files * 2 {
        return Err(PackError::TooManyFiles);
    }
    let mut files: Vec<PackFile> = Vec::new();
    let mut total = 0u64;
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i).map_err(|e| match e {
            zip::result::ZipError::UnsupportedArchive(m) if m.to_lowercase().contains("password") => {
                PackError::Encrypted(format!("file {}", i + 1))
            }
            _ => PackError::NotAZip,
        })?;
        let raw = entry.name().map_err(|_| PackError::NotAZip)?.into_owned();
        if entry.is_dir() {
            continue;
        }
        let path = raw.to_ascii_lowercase();
        let kind = classify(&path).ok_or_else(|| PackError::UnknownFile(raw.clone()))?;
        if entry.is_symlink() {
            return Err(PackError::UnknownFile(raw));
        }
        if entry.encrypted() {
            return Err(PackError::Encrypted(raw));
        }
        if files.iter().any(|f| f.path == path) {
            return Err(PackError::UnknownFile(raw));
        }
        if files.len() >= limits.max_files {
            return Err(PackError::TooManyFiles);
        }
        let limit = match kind {
            PackFileKind::Skin => crate::skin::theme_code::MAX_JSON_BYTES as u64,
            PackFileKind::Css => MAX_CSS_BYTES as u64,
            PackFileKind::Wallpaper => limits.max_wallpaper_bytes,
            PackFileKind::Icon => limits.max_icon_bytes,
            PackFileKind::Sound => limits.max_sound_bytes,
            PackFileKind::Text => limits.max_text_bytes,
        };
        // Read one byte more than allowed: the header's size may lie (zip bomb).
        let mut data = Vec::new();
        (&mut entry).take(limit + 1).read_to_end(&mut data).map_err(|_| PackError::NotAZip)?;
        if data.len() as u64 > limit {
            return Err(PackError::FileTooBig(raw));
        }
        total += data.len() as u64;
        if total > limits.max_total_bytes {
            return Err(PackError::TooBig);
        }
        files.push(PackFile { path, kind, bytes: data });
    }

    let skin_file = files.iter().find(|f| f.kind == PackFileKind::Skin).ok_or(PackError::NoSkin)?;
    let skin = parse_skin(&skin_file.bytes)?;

    let paths: Vec<&str> = files.iter().map(|f| f.path.as_str()).collect();
    if let Some(WallpaperRef::Pack(file)) = skin.wallpaper.parse_ref() {
        let found = files.iter().any(|f| f.kind == PackFileKind::Wallpaper && f.path == file.to_ascii_lowercase());
        if !found {
            return Err(PackError::MissingWallpaper(file.to_string()));
        }
    }
    for f in &files {
        match f.kind {
            PackFileKind::Wallpaper => check_image(f, limits.screen_width, limits.screen_height)?,
            PackFileKind::Icon if f.path.ends_with(".svg") => check_svg(f)?,
            PackFileKind::Icon => check_image(f, limits.max_icon_px, limits.max_icon_px)?,
            PackFileKind::Sound => check_sound(f)?,
            _ => {}
        }
    }
    let css = match files.iter().find(|f| f.kind == PackFileKind::Css) {
        Some(f) => {
            let text = std::str::from_utf8(&f.bytes)
                .map_err(|_| PackError::UnsafeCss(vec!["it is not plain text".into()]))?
                .to_string();
            let urls: Vec<&str> = paths
                .iter()
                .copied()
                .filter(|p| !matches!(classify(p), Some(PackFileKind::Skin | PackFileKind::Css | PackFileKind::Text)))
                .collect();
            check_css(&text, &urls).map_err(PackError::UnsafeCss)?;
            Some(text)
        }
        None => None,
    };
    Ok(ThemePack { skin, css, files })
}

fn parse_skin(bytes: &[u8]) -> Result<SkinV1, PackError> {
    let value: serde_json::Value =
        serde_json::from_slice(bytes).map_err(|_| PackError::BadSkin(vec!["skin.json is not valid JSON".into()]))?;
    if let Some(v) = value.get("version").and_then(serde_json::Value::as_u64)
        && v > u64::from(SKIN_VERSION)
    {
        return Err(PackError::NewerVersion(u32::try_from(v).unwrap_or(u32::MAX)));
    }
    let skin: SkinV1 = serde_json::from_value(value).map_err(|e| {
        let text = e.to_string();
        let plain = text.split(" at line ").next().unwrap_or(&text).to_string();
        PackError::BadSkin(vec![plain])
    })?;
    validate_skin(&skin).map_err(PackError::BadSkin)?;
    Ok(skin)
}

fn check_image(f: &PackFile, max_w: u32, max_h: u32) -> Result<(), PackError> {
    let expected = match f.path.rsplit_once('.').map(|(_, e)| e) {
        Some("jpg" | "jpeg") => ImageFormat::Jpeg,
        Some("png") => ImageFormat::Png,
        Some("webp") => ImageFormat::WebP,
        _ => return Err(PackError::NotAnImage(f.path.clone())),
    };
    let reader = ImageReader::new(Cursor::new(&f.bytes))
        .with_guessed_format()
        .map_err(|_| PackError::NotAnImage(f.path.clone()))?;
    // The contents must match the name, so a renamed file is never served as an image.
    if reader.format() != Some(expected) {
        return Err(PackError::NotAnImage(f.path.clone()));
    }
    let (width, height) = reader.into_dimensions().map_err(|_| PackError::NotAnImage(f.path.clone()))?;
    if width == 0 || height == 0 {
        return Err(PackError::NotAnImage(f.path.clone()));
    }
    if width > max_w || height > max_h {
        return Err(PackError::ImageTooLarge { path: f.path.clone(), width, height });
    }
    Ok(())
}

/// SVG icons are shown as pictures (no scripts run there), but a pack still may
/// not carry scripts, event handlers or references to anything outside itself.
fn check_svg(f: &PackFile) -> Result<(), PackError> {
    let unsafe_icon = || PackError::UnsafeIcon(f.path.clone());
    let text = std::str::from_utf8(&f.bytes).map_err(|_| unsafe_icon())?.to_ascii_lowercase();
    // The SVG namespace names look like addresses but load nothing.
    let text =
        text.replace("\"http://www.w3.org/2000/svg\"", "\"\"").replace("\"http://www.w3.org/1999/xlink\"", "\"\"");
    if !text.contains("<svg") {
        return Err(PackError::NotAnImage(f.path.clone()));
    }
    let banned =
        ["<script", "javascript:", "<foreignobject", "<!entity", "<!doctype", "http:", "https:", "//", "data:"];
    let has_handler = text.match_indices(" on").any(|(i, _)| {
        let rest = &text[i + 3..];
        let name_len = rest.bytes().take_while(u8::is_ascii_alphabetic).count();
        name_len > 0 && rest[name_len..].trim_start().starts_with('=')
    });
    let refs_outside =
        ["href=\"", "href='"].iter().any(|h| text.match_indices(h).any(|(i, _)| !text[i + h.len()..].starts_with('#')));
    if banned.iter().any(|b| text.contains(b)) || has_handler || refs_outside {
        return Err(unsafe_icon());
    }
    Ok(())
}

fn check_sound(f: &PackFile) -> Result<(), PackError> {
    let ok = if f.path.ends_with(".wav") {
        f.bytes.len() > 12 && &f.bytes[..4] == b"RIFF" && &f.bytes[8..12] == b"WAVE"
    } else {
        f.bytes.starts_with(b"OggS")
    };
    if ok { Ok(()) } else { Err(PackError::BadSound(f.path.clone())) }
}

/// A pack's folder name in `themes/`: lower case, `a-z0-9-`, from its file
/// name or skin name.
pub fn pack_folder_name(name: &str) -> String {
    super::slug(name)
}

/// Writes a checked pack to `themes_dir/<name>/`, replacing an older copy.
/// It is written to a temporary folder first, so a failure never leaves half a pack.
pub fn install_pack(pack: &ThemePack, themes_dir: &Path, name: &str) -> io::Result<PathBuf> {
    let folder = pack_folder_name(name);
    let target = themes_dir.join(&folder);
    let temp = themes_dir.join(format!(".{folder}.installing"));
    if temp.exists() {
        fs::remove_dir_all(&temp)?;
    }
    for f in &pack.files {
        // Paths were checked by `classify`: one known folder at most, no `..`.
        let path = temp.join(f.path.replace('/', std::path::MAIN_SEPARATOR_STR));
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        fs::write(path, &f.bytes)?;
    }
    if target.exists() {
        fs::remove_dir_all(&target)?;
    }
    fs::rename(&temp, &target)?;
    Ok(target)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::theme::shells::safe_skin;
    use std::io::Write;
    use zip::CompressionMethod;
    use zip::write::SimpleFileOptions;

    pub fn png(width: u32, height: u32) -> Vec<u8> {
        let img = image::RgbImage::from_pixel(width, height, image::Rgb([40, 90, 200]));
        let mut out = Cursor::new(Vec::new());
        img.write_to(&mut out, ImageFormat::Png).unwrap();
        out.into_inner()
    }

    fn zip_of(files: &[(&str, &[u8])]) -> Vec<u8> {
        let mut w = zip::ZipWriter::new(Cursor::new(Vec::new()));
        let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
        for (name, data) in files {
            w.start_file(*name, opts).unwrap();
            w.write_all(data).unwrap();
        }
        w.finish().unwrap().into_inner()
    }

    fn skin_json(wallpaper: &str) -> Vec<u8> {
        let mut s = safe_skin("dock");
        s.name = "Blue hills".into();
        s.wallpaper.reference = wallpaper.into();
        serde_json::to_vec(&s).unwrap()
    }

    fn good_files() -> Vec<(&'static str, Vec<u8>)> {
        vec![
            ("skin.json", skin_json("pack:wallpapers/hills.png")),
            ("wallpapers/hills.png", png(64, 36)),
            ("icons/star.png", png(32, 32)),
            (
                "icons/moon.svg",
                br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1 1"><use href="#a"/></svg>"##.to_vec(),
            ),
            ("sounds/click.wav", b"RIFF\x04\0\0\0WAVEfmt ".to_vec()),
            ("theme.css", b".living_room { background-image: url(wallpapers/hills.png) }".to_vec()),
            ("readme.txt", b"Made for the family TV.".to_vec()),
        ]
    }

    fn build(files: &[(&str, Vec<u8>)]) -> Vec<u8> {
        let refs: Vec<(&str, &[u8])> = files.iter().map(|(n, d)| (*n, d.as_slice())).collect();
        zip_of(&refs)
    }

    fn with(replace: &'static str, data: Vec<u8>) -> Vec<u8> {
        let mut files = good_files();
        files.retain(|(n, _)| *n != replace);
        files.push((replace, data));
        build(&files)
    }

    #[test]
    fn a_good_pack_is_read_and_installed() {
        let pack = read_pack(&build(&good_files()), &PackLimits::default()).unwrap();
        assert_eq!(pack.skin.name, "Blue hills");
        assert!(pack.css.is_some());
        assert_eq!(pack.files.len(), 7);

        let dir = std::env::temp_dir().join(format!("tvl-pack-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let installed = install_pack(&pack, &dir, "Blue Hills!").unwrap();
        assert_eq!(installed, dir.join("blue-hills"));
        assert!(installed.join("wallpapers").join("hills.png").is_file());
        // Installing again replaces the old copy.
        install_pack(&pack, &dir, "Blue Hills!").unwrap();
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn unknown_and_dangerous_names_are_refused() {
        for name in [
            "../evil.json",
            "/abs.txt",
            "wallpapers/../../x.png",
            "wallpapers/sub/x.png",
            "C:/x.png",
            "run.exe",
            "theme.js",
            "index.html",
            "wallpapers/x.svg",
            "wallpapers/a b.png",
            "icons/x.ico",
        ] {
            let err = read_pack(&with(name, png(4, 4)), &PackLimits::default()).unwrap_err();
            assert!(matches!(err, PackError::UnknownFile(_)), "{name}: {err:?}");
        }
        let mut dup = good_files();
        dup.push(("SKIN.JSON", skin_json("bundled:dusk")));
        assert!(matches!(read_pack(&build(&dup), &PackLimits::default()), Err(PackError::UnknownFile(_))));
    }

    #[test]
    fn size_limits_hold_even_when_the_header_lies() {
        let limits = PackLimits::default();
        // A highly compressible file far over the limit: refused while reading.
        let bomb = with("readme.txt", vec![b'a'; (limits.max_text_bytes * 50) as usize]);
        assert!(bomb.len() < 200_000);
        assert!(matches!(read_pack(&bomb, &limits), Err(PackError::FileTooBig(_))));
        let small = PackLimits { max_total_bytes: 100, ..PackLimits::default() };
        assert_eq!(read_pack(&build(&good_files()), &small), Err(PackError::TooBig));
        let few = PackLimits { max_files: 3, ..PackLimits::default() };
        assert_eq!(read_pack(&build(&good_files()), &few), Err(PackError::TooManyFiles));
        let tiny = PackLimits { max_pack_bytes: 10, ..PackLimits::default() };
        assert_eq!(read_pack(&build(&good_files()), &tiny), Err(PackError::TooBig));
    }

    #[test]
    fn images_must_be_real_and_fit_the_screen() {
        let limits = PackLimits::for_screen(1280, 720);
        let err = read_pack(&with("wallpapers/hills.png", png(1281, 10)), &limits).unwrap_err();
        assert!(matches!(err, PackError::ImageTooLarge { width: 1281, .. }), "{err:?}");
        let err = read_pack(&with("icons/star.png", png(600, 600)), &limits).unwrap_err();
        assert!(matches!(err, PackError::ImageTooLarge { .. }), "{err:?}");
        let err = read_pack(&with("wallpapers/hills.png", b"MZ not a picture".to_vec()), &limits).unwrap_err();
        assert!(matches!(err, PackError::NotAnImage(_)), "{err:?}");
        // A PNG named .jpg is refused.
        let mut files = good_files();
        files.push(("wallpapers/fake.jpg", png(4, 4)));
        assert!(matches!(read_pack(&build(&files), &limits), Err(PackError::NotAnImage(_))));
    }

    #[test]
    fn skins_are_checked() {
        let err = read_pack(&with("skin.json", skin_json("pack:wallpapers/missing.png")), &PackLimits::default())
            .unwrap_err();
        assert_eq!(err, PackError::MissingWallpaper("wallpapers/missing.png".into()));
        let mut files = good_files();
        files.retain(|(n, _)| *n != "skin.json");
        assert_eq!(read_pack(&build(&files), &PackLimits::default()), Err(PackError::NoSkin));
        let mut newer: serde_json::Value = serde_json::from_slice(&skin_json("bundled:dusk")).unwrap();
        newer["version"] = 2.into();
        let err = read_pack(&with("skin.json", serde_json::to_vec(&newer).unwrap()), &PackLimits::default());
        assert_eq!(err, Err(PackError::NewerVersion(2)));
        let mut bad: serde_json::Value = serde_json::from_slice(&skin_json("bundled:dusk")).unwrap();
        bad["motion"]["focusMs"] = 2000.into();
        let err = read_pack(&with("skin.json", serde_json::to_vec(&bad).unwrap()), &PackLimits::default());
        assert!(matches!(err, Err(PackError::BadSkin(_))), "{err:?}");
        let err = read_pack(&with("skin.json", b"{ nope".to_vec()), &PackLimits::default());
        assert!(matches!(err, Err(PackError::BadSkin(_))), "{err:?}");
    }

    #[test]
    fn malicious_css_icons_and_sounds_are_refused() {
        let limits = PackLimits::default();
        for css in [
            "@import url(https://evil.example/a.css);",
            "a { background: url(https://evil.example/beacon.png) }",
            "a { background: url(readme.txt) }",
            "a { background: url(skin.json) }",
            r"a { background: \75rl(x) }",
        ] {
            let err = read_pack(&with("theme.css", css.as_bytes().to_vec()), &limits).unwrap_err();
            assert!(matches!(err, PackError::UnsafeCss(_)), "{css}: {err:?}");
        }
        for svg in [
            r#"<svg><script>alert(1)</script></svg>"#,
            r#"<svg onload="alert(1)"></svg>"#,
            r#"<svg><image href="https://evil.example/x.png"/></svg>"#,
            r#"<svg><use href="other.svg#a"/></svg>"#,
            r#"<svg><foreignObject><div/></foreignObject></svg>"#,
            r#"<!DOCTYPE svg [<!ENTITY x SYSTEM "file:///c:/x">]><svg>&x;</svg>"#,
        ] {
            let err = read_pack(&with("icons/moon.svg", svg.as_bytes().to_vec()), &limits).unwrap_err();
            assert!(matches!(err, PackError::UnsafeIcon(_)), "{svg}: {err:?}");
        }
        let err = read_pack(&with("sounds/click.wav", b"MZ\x90\0 program".to_vec()), &limits).unwrap_err();
        assert!(matches!(err, PackError::BadSound(_)), "{err:?}");
    }

    #[test]
    fn not_a_zip() {
        assert_eq!(read_pack(b"hello", &PackLimits::default()), Err(PackError::NotAZip));
        assert_eq!(read_pack(&png(4, 4), &PackLimits::default()), Err(PackError::NotAZip));
        // A truncated zip.
        let good = build(&good_files());
        assert!(read_pack(&good[..good.len() / 2], &PackLimits::default()).is_err());
    }

    #[test]
    fn every_error_reads_plainly() {
        let errors = [
            PackError::NotAZip,
            PackError::TooBig,
            PackError::TooManyFiles,
            PackError::UnknownFile("x".into()),
            PackError::FileTooBig("x".into()),
            PackError::Encrypted("x".into()),
            PackError::NoSkin,
            PackError::NewerVersion(2),
            PackError::BadSkin(vec!["x".into()]),
            PackError::MissingWallpaper("x".into()),
            PackError::NotAnImage("x".into()),
            PackError::ImageTooLarge { path: "x".into(), width: 1, height: 1 },
            PackError::UnsafeIcon("x".into()),
            PackError::BadSound("x".into()),
            PackError::UnsafeCss(vec!["x".into()]),
        ];
        for e in errors {
            let m = e.message();
            assert!(m.ends_with('.') && !m.contains("Error"), "{m}");
        }
    }
}
