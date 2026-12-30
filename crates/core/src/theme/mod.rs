//! Theme codes, theme packs, the automatic accent and safe theme mode
//! (plan §4.8, brief §4; docs/contracts.md §2).
//!
//! - [`share`]: `TVL2-…` codes for one shell's look ([`share::encode_look`],
//!   [`share::read_code`], which also reads `TVL1-`), checked and made readable.
//! - [`code`]: the older `TVL1-…` theme codes ([`code::encode`], [`code::decode`]).
//! - [`contrast`]: raising colours to the contrast floor.
//! - [`pack`]: theme pack zip files, checked before anything is written.
//! - [`css`]: the safety rules for a pack's style sheet.
//! - [`accent`]: the accent colour picked from a wallpaper.
//! - [`shells`]: the built-in shells and [`safe_skin`].
//! - [`system`]: the system screens' fixed Neutral palette (visual redesign D1).
//!
//! This file holds what the daemon and `launcherctl` share: which skin is
//! active, and changing it. Loading the active skin never fails: anything
//! wrong gives the shell's default skin and the reason.

pub mod accent;
pub mod code;
pub mod contrast;
pub mod css;
pub mod pack;
pub mod presets;
pub mod share;
pub mod shells;
pub mod system;

use std::path::{Path, PathBuf};

use crate::config::{ConfigPaths, read_json, write_json};
use crate::skin::{SkinV1, WallpaperRef};

pub use shells::{
    DEFAULT_SHELL, ShellInfo, ShellOption, default_skin, find_shell, is_shell, safe_skin, shells, validate_skin,
};

/// `config.json`'s `activeSkin` value that means "the shell's own skin".
pub const DEFAULT_SKIN: &str = "default";

/// Where the active skin came from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SkinSource {
    /// `activeSkin` is `default`.
    ShellDefault,
    /// `skins/<name>.json`.
    Saved(String),
    /// Safe theme mode, or a saved skin that could not be used.
    Safe { reason: String },
}

#[derive(Clone, Debug, PartialEq)]
pub struct ActiveSkin {
    pub skin: SkinV1,
    pub source: SkinSource,
}

impl ActiveSkin {
    fn safe(shell: &str, reason: impl Into<String>) -> ActiveSkin {
        ActiveSkin { skin: safe_skin(shell), source: SkinSource::Safe { reason: reason.into() } }
    }
}

/// The skin to show. With `safe_mode` (the daemon decides, plan §3.5: three UI
/// failures in a row) it is always the active shell's default skin. Never fails.
pub fn load_active_skin(paths: &ConfigPaths, safe_mode: bool) -> ActiveSkin {
    let config = match paths.load_config() {
        Ok(c) => c,
        Err(e) => return ActiveSkin::safe(DEFAULT_SHELL, format!("the settings file cannot be read ({e})")),
    };
    let shell = config.active_shell.as_str();
    if !is_shell(shell) {
        return ActiveSkin::safe(DEFAULT_SHELL, format!("there is no look called \"{shell}\""));
    }
    if safe_mode {
        return ActiveSkin::safe(shell, "safe theme mode");
    }
    if config.active_skin == DEFAULT_SKIN {
        return ActiveSkin { skin: safe_skin(shell), source: SkinSource::ShellDefault };
    }
    match load_saved_skin(paths, &config.active_skin) {
        Ok(skin) if skin.shell == shell => ActiveSkin { skin, source: SkinSource::Saved(config.active_skin) },
        Ok(skin) => {
            ActiveSkin::safe(shell, format!("the theme \"{}\" is for another look ({})", skin.name, skin.shell))
        }
        Err(reason) => ActiveSkin::safe(shell, reason),
    }
}

/// Reads and checks `skins/<name>.json`.
pub fn load_saved_skin(paths: &ConfigPaths, name: &str) -> Result<SkinV1, String> {
    if !crate::apps::is_valid_id(name) {
        return Err(format!("\"{name}\" is not a theme name"));
    }
    let path = skin_file(paths, name);
    let skin: SkinV1 = match read_json(&path) {
        Ok(Some(skin)) => skin,
        Ok(None) => return Err(format!("there is no saved theme called \"{name}\"")),
        Err(e) => return Err(format!("the theme \"{name}\" cannot be read ({e})")),
    };
    // Saved for a shell Tenfoot no longer has: as its replacement shows it.
    let skin = shells::current_skin(skin);
    validate_skin(&skin).map_err(|p| format!("the theme \"{name}\" cannot be used: {}", p.join("; ")))?;
    Ok(skin)
}

pub fn skin_file(paths: &ConfigPaths, name: &str) -> PathBuf {
    paths.skins_dir().join(format!("{name}.json"))
}

/// Saves a checked skin under a file name made from its name, and returns
/// that file name. The same skin saved twice keeps one file; a different skin
/// with the same name gets `-2`, `-3` ...
pub fn save_skin(paths: &ConfigPaths, skin: &SkinV1) -> Result<String, String> {
    // One text size, in Settings, General (owner, 12 December 2026): a saved
    // theme never carries a size of its own, whatever a code or an older
    // file said.
    let mut own = skin.clone();
    own.text_scale = 1.0;
    let skin = &own;
    validate_skin(skin).map_err(|p| format!("This theme cannot be used: {}.", p.join("; ")))?;
    let base = slug(&skin.name);
    for n in 1..1_000 {
        let name = if n == 1 { base.clone() } else { format!("{}-{n}", truncate(&base, 36)) };
        if name == DEFAULT_SKIN {
            continue;
        }
        let path = skin_file(paths, &name);
        match read_json::<SkinV1>(&path) {
            Ok(Some(existing)) if existing != *skin => continue,
            Ok(Some(_)) => return Ok(name),
            _ => {}
        }
        write_json(&path, skin).map_err(|e| format!("The theme could not be saved ({e})."))?;
        return Ok(name);
    }
    Err("There are too many saved themes with this name.".into())
}

/// Saves the person's own colours (`theme save`, one per colour pick since
/// colours apply at once): the file of the theme being changed (the active
/// one, or the one with the same file name) is updated in place when it has
/// the same name and look, so picks never make `-2`, `-3` ... files. Anything
/// else is saved as [`save_skin`] does.
pub fn save_own_skin(paths: &ConfigPaths, skin: &SkinV1) -> Result<String, String> {
    let mut own = skin.clone();
    own.text_scale = 1.0;
    validate_skin(&own).map_err(|p| format!("This theme cannot be used: {}.", p.join("; ")))?;
    let active = paths.load_config().map(|c| c.active_skin).unwrap_or_default();
    for name in [active, slug(&own.name)] {
        if name == DEFAULT_SKIN || !crate::apps::is_valid_id(&name) {
            continue;
        }
        let path = skin_file(paths, &name);
        if let Ok(Some(existing)) = read_json::<SkinV1>(&path)
            && existing.name == own.name
            && existing.shell == own.shell
        {
            if existing != own {
                write_json(&path, &own).map_err(|e| format!("The theme could not be saved ({e})."))?;
            }
            return Ok(name);
        }
    }
    save_skin(paths, &own)
}

/// Moves older saved themes' own text sizes into the one text size (Settings,
/// General), once for the whole install: every saved theme is written with 1
/// first, then the settings with the active theme's size multiplied in
/// (snapped to a size the control offers), so the person's text stays as big
/// as it was. Only the theme that was shown counts (a theme for another look
/// was never shown). Returns the new size when it moved. The themes go
/// first: a power cut between the two loses the theme's part rather than
/// counting it twice, and with every theme at 1 nothing can fold again.
pub fn fold_skin_text_scale(paths: &ConfigPaths) -> Result<Option<f64>, String> {
    let mut config = load_config(paths)?;
    let mut factor = 1.0;
    let Ok(entries) = std::fs::read_dir(paths.skins_dir()) else {
        return Ok(None);
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("json") {
            continue;
        }
        let Ok(Some(mut skin)) = read_json::<SkinV1>(&path) else { continue };
        if skin.text_scale == 1.0 {
            continue;
        }
        let shown = path.file_stem().and_then(|s| s.to_str()) == Some(config.active_skin.as_str())
            && shells::replacement(&skin.shell).map_or(skin.shell.as_str(), |(now, _)| now) == config.active_shell;
        if shown && skin.text_scale.is_finite() && skin.text_scale > 0.0 {
            factor = skin.text_scale;
        }
        skin.text_scale = 1.0;
        write_json(&path, &skin).map_err(|e| format!("The theme could not be saved ({e})."))?;
    }
    if factor == 1.0 {
        return Ok(None);
    }
    config.text_scale = crate::config::snap_text_scale(config.text_scale * factor);
    save_config(paths, &config)?;
    Ok(Some(config.text_scale))
}

/// Once per install, when the looks' own defaults have changed since its
/// settings were written (`look_defaults`): a person who already uses a shell
/// keeps it as it was. Its earlier picture becomes a saved theme of theirs and
/// its earlier settings become chosen ones; "Reset" gives the new look. True
/// when something was kept. A new install has no settings file, or one that
/// knows the defaults of today.
pub fn keep_earlier_looks(paths: &ConfigPaths) -> Result<bool, String> {
    if !paths.config_file().is_file() {
        return Ok(false);
    }
    let mut config = load_config(paths)?;
    if config.look_defaults >= crate::config::LOOK_DEFAULTS {
        return Ok(false);
    }
    let shell = "one-row";
    let active = config.active_shell == shell;
    let used = active
        || config.shell_skins.contains_key(shell)
        || config.shell_options.contains_key(shell)
        || config.home_widgets.contains_key(shell);
    if used {
        let own_skin =
            if active { config.active_skin == DEFAULT_SKIN } else { !config.shell_skins.contains_key(shell) };
        if own_skin {
            let mut skin = shells::earlier_skin(shell);
            skin.name = format!("{} (Dusk)", skin.name);
            let name = save_skin(paths, &skin)?;
            config.shell_skins.insert(shell.into(), name.clone());
            if active {
                config.active_skin = name;
            }
        }
        let options = config.shell_options.entry(shell.into()).or_default();
        for (id, value) in shells::earlier_options(shell) {
            options.entry((*id).into()).or_insert_with(|| (*value).into());
        }
    }
    config.look_defaults = crate::config::LOOK_DEFAULTS;
    save_config(paths, &config)?;
    Ok(used)
}

fn load_config(paths: &ConfigPaths) -> Result<crate::config::Config, String> {
    paths.load_config().map_err(|e| format!("The settings file cannot be read ({e})."))
}

fn save_config(paths: &ConfigPaths, config: &crate::config::Config) -> Result<(), String> {
    paths.save_config(config).map_err(|e| format!("The settings could not be saved ({e})."))
}

/// Makes a saved skin (or `default`) the active one; its shell becomes the
/// active shell, and remembers it as that shell's look (`shellSkins`).
/// Returns a plain sentence for the person.
pub fn set_active_skin(paths: &ConfigPaths, name: &str) -> Result<String, String> {
    let mut config = load_config(paths)?;
    if name == DEFAULT_SKIN {
        config.active_skin = DEFAULT_SKIN.into();
        let shell = config.active_shell.clone();
        config.shell_skins.remove(&shell);
    } else {
        let skin = load_saved_skin(paths, name).map_err(|e| capitalise(&e))?;
        config.shell_skins.insert(skin.shell.clone(), name.into());
        config.active_shell = skin.shell;
        config.active_skin = name.into();
    }
    save_config(paths, &config)?;
    Ok(format!("The theme is now \"{name}\"."))
}

/// Back to the active shell's own skin.
pub fn reset_skin(paths: &ConfigPaths) -> Result<String, String> {
    set_active_skin(paths, DEFAULT_SKIN)?;
    Ok("The theme is back to the look's own colors.".into())
}

fn shell_info(shell: &str) -> Result<ShellInfo, String> {
    find_shell(shell).ok_or_else(|| {
        let names: Vec<String> = shells().into_iter().map(|s| s.id).collect();
        format!("There is no look called \"{shell}\". Choose one of: {}.", names.join(", "))
    })
}

/// Switches the shell. The shell's own last look comes back: the skin it
/// used last (`shellSkins`), or its own skin. Its settings and widgets are
/// kept by shell anyway (`shellOptions`, `homeWidgets`).
pub fn set_shell(paths: &ConfigPaths, shell: &str) -> Result<String, String> {
    let info = shell_info(shell)?;
    let mut config = load_config(paths)?;
    config.active_skin = match config.shell_skins.get(&info.id) {
        Some(name) if load_saved_skin(paths, name).is_ok_and(|s| s.shell == info.id) => name.clone(),
        _ => DEFAULT_SKIN.into(),
    };
    config.active_shell = info.id;
    save_config(paths, &config)?;
    Ok(format!("The look is now \"{}\".", info.name))
}

/// "Reset to the shell's own look": its colours, settings and widgets go back
/// to how the shell comes. Saved skin files are kept.
pub fn reset_shell(paths: &ConfigPaths, shell: &str) -> Result<String, String> {
    let info = shell_info(shell)?;
    let mut config = load_config(paths)?;
    config.shell_skins.remove(&info.id);
    config.shell_options.remove(&info.id);
    config.home_widgets.remove(&info.id);
    if config.active_shell == info.id {
        config.active_skin = DEFAULT_SKIN.into();
    }
    save_config(paths, &config)?;
    Ok(format!("{} is back to how it comes.", info.name))
}

/// Imports a theme code (`TVL1-` or `TVL2-`): saves its skin, makes it
/// active and stores the shell's settings it carries. Returns the saved name
/// and a sentence for the person, which says what Tenfoot corrected.
pub fn import_code(paths: &ConfigPaths, text: &str) -> Result<(String, String), String> {
    let read = share::read_code(text).map_err(|e| e.message())?;
    let look = read.look;
    let name = save_skin(paths, &look.skin)?;
    set_active_skin(paths, &name)?;
    let mut config = load_config(paths)?;
    if look.options.is_empty() {
        config.shell_options.remove(&look.skin.shell);
    } else {
        config.shell_options.insert(look.skin.shell.clone(), look.options.clone());
    }
    save_config(paths, &config)?;

    let mut message = format!("The look “{}” is in use.", look.skin.name);
    for note in &read.notes {
        message.push(' ');
        message.push_str(note);
    }
    if let Some(WallpaperRef::Pack(_)) = look.skin.wallpaper.parse_ref() {
        let installed = look
            .pack_hint
            .as_deref()
            .is_some_and(|hint| paths.themes_dir().join(pack::pack_folder_name(hint)).is_dir());
        if !installed {
            message.push_str(" Its picture comes with a theme pack");
            if let Some(hint) = &look.pack_hint {
                message.push_str(&format!(" ({hint})"));
            }
            message.push_str(", so a built-in picture is shown until the pack is added.");
        }
    }
    Ok((name, message))
}

/// The active look (skin and the shell's settings) as a `TVL2-` code.
pub fn export_code(paths: &ConfigPaths) -> Result<String, String> {
    let active = load_active_skin(paths, false);
    let config = paths.load_config().unwrap_or_default();
    let options = match find_shell(&active.skin.shell) {
        Some(info) => {
            let all = info.resolve_options(config.shell_options.get(&info.id));
            info.check_options(&all).unwrap_or_default()
        }
        None => Default::default(),
    };
    share::encode_look(&share::SharedLook { skin: active.skin, options, pack_hint: None }).map_err(|e| e.message())
}

/// The folder for theme code files: `theme-codes` in the config folder.
/// Export writes there; Import lists the `.txt` files in it.
pub fn codes_dir(paths: &ConfigPaths) -> PathBuf {
    paths.root.join(CODES_FOLDER)
}

pub const CODES_FOLDER: &str = "theme-codes";
/// Most code files listed.
pub const MAX_CODE_FILES: usize = 20;

/// Writes the active look's code to `theme-codes/<name>.txt`. Returns the code
/// and the file name.
pub fn export_code_file(paths: &ConfigPaths) -> Result<(String, String), String> {
    let code = export_code(paths)?;
    let name = load_active_skin(paths, false).skin.name;
    let file = format!("{}.txt", slug(&name));
    let dir = codes_dir(paths);
    std::fs::create_dir_all(&dir)
        .and_then(|()| std::fs::write(dir.join(&file), format!("{code}\r\n")))
        .map_err(|e| format!("The code could not be saved to a file ({e})."))?;
    Ok((code, file))
}

/// The `.txt` files in `theme-codes`, newest first, at most [`MAX_CODE_FILES`].
pub fn code_files(paths: &ConfigPaths) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(codes_dir(paths)) else { return Vec::new() };
    let mut files: Vec<(std::time::SystemTime, String)> = entries
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().into_string().ok()?;
            let meta = e.metadata().ok()?;
            (meta.is_file() && code_file_name_ok(&name))
                .then(|| (meta.modified().unwrap_or(std::time::UNIX_EPOCH), name))
        })
        .collect();
    files.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    files.into_iter().take(MAX_CODE_FILES).map(|(_, name)| name).collect()
}

/// A file name in `theme-codes`: a plain name ending in `.txt`, never a path.
pub fn code_file_name_ok(name: &str) -> bool {
    (5..=80).contains(&name.len())
        && name.to_ascii_lowercase().ends_with(".txt")
        && !name.starts_with('.')
        && !name.contains("..")
        && name.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | ' ' | '(' | ')'))
}

/// Imports the code in `theme-codes/<file>`.
pub fn import_code_file(paths: &ConfigPaths, file: &str) -> Result<(String, String), String> {
    if !code_file_name_ok(file) {
        return Err("That is not a theme code file.".into());
    }
    let path = codes_dir(paths).join(file);
    let size = std::fs::metadata(&path).map_err(|_| format!("The file \"{file}\" is not there any more."))?.len();
    if size > (code::MAX_CODE_CHARS * 2) as u64 {
        return Err("This file is too big to be a theme code.".into());
    }
    let bytes = std::fs::read(&path).map_err(|e| format!("The file \"{file}\" cannot be read ({e})."))?;
    let text = String::from_utf8(bytes).map_err(|_| "This file is not a theme code.".to_string())?;
    import_code(paths, text.trim_start_matches('\u{feff}'))
}

/// The wallpaper file a skin names, if it is on this computer. `bundled_dir`
/// is the launcher's own `themes/default/wallpapers` folder; `pack_dir` the
/// installed pack the skin came from. `None` means "use the fallback".
pub fn wallpaper_file(
    paths: &ConfigPaths,
    skin: &SkinV1,
    bundled_dir: &Path,
    pack_dir: Option<&Path>,
) -> Option<PathBuf> {
    let existing = |p: PathBuf| p.is_file().then_some(p);
    match skin.wallpaper.parse_ref()? {
        WallpaperRef::None => None,
        WallpaperRef::Bundled(id) => {
            ["jpg", "png", "webp"].iter().find_map(|ext| existing(bundled_dir.join(format!("{id}.{ext}"))))
        }
        WallpaperRef::Pack(file) => existing(pack_dir?.join(file)),
        WallpaperRef::User(file) => existing(paths.wallpapers_dir().join(file)),
    }
}

/// The largest picture file taken as a wallpaper.
pub const MAX_WALLPAPER_BYTES: u64 = 40 << 20;

/// The person's own picture as the background (Saturday item 10): checks the
/// file is a JPG, PNG or WebP picture, copies it into `wallpapers/` and makes
/// the active skin use it (`user:<file>`), with the accent taken from the
/// picture. `None`: back to the look's own picture. Returns a plain sentence.
pub fn set_user_wallpaper(paths: &ConfigPaths, file: Option<&Path>) -> Result<String, String> {
    match file {
        Some(file) => use_wallpaper(paths, Some(&prepare_wallpaper(paths, file)?)),
        None => use_wallpaper(paths, None),
    }
}

/// The largest picture kept: bigger ones are scaled down (4K), so the screen
/// never decodes a huge picture.
pub const MAX_WALLPAPER_SIZE: (u32, u32) = (3_840, 2_160);

/// A picture copied into `wallpapers/` ([`prepare_wallpaper`]), ready for
/// [`use_wallpaper`].
#[derive(Clone, Debug, PartialEq)]
pub struct PreparedWallpaper {
    /// The file name in `wallpapers/` (made from the picture's content).
    pub name: String,
    /// The picture's most suitable accent source, if it has colour.
    pub colour: Option<accent::Lab>,
}

/// The slow half of choosing a picture (file work only; the daemon runs it on
/// a worker): checks the file is a JPG, PNG or WebP picture of at most 40 MB
/// and not on the network, decodes it once, scales it down to 4K if larger,
/// and keeps it in `wallpapers/` under a name made from its content, so it
/// never replaces another picture. Written to a temporary file and renamed.
pub fn prepare_wallpaper(paths: &ConfigPaths, file: &Path) -> Result<PreparedWallpaper, String> {
    use std::io::Read;
    let text = file.to_string_lossy();
    if text.starts_with(r"\\") || text.starts_with("//") {
        return Err("Choose a picture on this PC or a USB stick, not on the network.".into());
    }
    let ext = file.extension().and_then(|e| e.to_str()).map(str::to_ascii_lowercase).unwrap_or_default();
    let ext = match ext.as_str() {
        "jpg" | "jpeg" => "jpg",
        "png" => "png",
        "webp" => "webp",
        _ => return Err("Choose a JPG, PNG or WebP picture.".into()),
    };
    let too_large = || "That picture is too large (more than 40 MB).".to_string();
    let opened = std::fs::File::open(file).map_err(|_| "That picture is not there any more.".to_string())?;
    if opened.metadata().map(|m| m.len()).unwrap_or(0) > MAX_WALLPAPER_BYTES {
        return Err(too_large());
    }
    // Bounded, in case the file grows after the size check.
    let mut bytes = Vec::new();
    opened
        .take(MAX_WALLPAPER_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| format!("The picture could not be read ({e})."))?;
    if bytes.len() as u64 > MAX_WALLPAPER_BYTES {
        return Err(too_large());
    }
    let picture = accent::decode_picture(&bytes).map_err(|_| "This file is not a picture.".to_string())?;
    let thumb = picture.thumbnail(128, 128).to_rgba8();
    let pixels: Vec<[u8; 3]> = thumb.pixels().filter(|p| p[3] >= 128).map(|p| [p[0], p[1], p[2]]).collect();
    let colour = accent::source_colour(&pixels);
    let (max_w, max_h) = MAX_WALLPAPER_SIZE;
    let (bytes, ext) = if picture.width() > max_w || picture.height() > max_h {
        let smaller = picture.resize(max_w, max_h, image::imageops::FilterType::Triangle).to_rgb8();
        let mut out = std::io::Cursor::new(Vec::new());
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 90)
            .encode_image(&smaller)
            .map_err(|e| format!("The picture could not be made smaller ({e})."))?;
        (out.into_inner(), "jpg")
    } else {
        (bytes, ext)
    };
    use sha2::{Digest, Sha256};
    let hash: String = Sha256::digest(&bytes).iter().take(8).map(|b| format!("{b:02x}")).collect();
    let name = format!("picture-{hash}.{ext}");
    let dir = paths.wallpapers_dir();
    std::fs::create_dir_all(&dir).map_err(|e| format!("The picture could not be kept ({e})."))?;
    let path = dir.join(&name);
    if !path.is_file() {
        let temp = dir.join(format!("{name}.tmp"));
        std::fs::write(&temp, &bytes).and_then(|()| std::fs::rename(&temp, &path)).map_err(|e| {
            let _ = std::fs::remove_file(&temp);
            format!("The picture could not be kept ({e}).")
        })?;
    }
    Ok(PreparedWallpaper { name, colour })
}

/// The quick half: makes the active skin use a prepared picture, with the
/// accent from it (`None`: back to the look's own picture; an accent the
/// person chose by hand stays). A skin the person saved is updated in place;
/// the look's own colours become "<look> (my colors)". Returns a sentence.
pub fn use_wallpaper(paths: &ConfigPaths, picture: Option<&PreparedWallpaper>) -> Result<String, String> {
    let active = load_active_skin(paths, false);
    let mut skin = active.skin;
    let own = safe_skin(&skin.shell);
    let said = match picture {
        None => {
            if skin.wallpaper.accent == crate::skin::AccentMode::Auto {
                skin.colors.accent = own.colors.accent.clone();
                skin.colors.on_accent = own.colors.on_accent.clone();
            }
            skin.wallpaper = own.wallpaper;
            "The look's own picture is back.".to_string()
        }
        Some(picture) => {
            skin.wallpaper.reference = format!("user:{}", picture.name);
            skin.wallpaper.accent = crate::skin::AccentMode::Auto;
            if let Some(colour) = picture.colour {
                let pair = accent::accent_pair_from(colour, &skin.colors.background);
                skin.colors.accent = pair.accent;
                skin.colors.on_accent = pair.on_accent;
            }
            "Your picture is the background now.".to_string()
        }
    };
    match active.source {
        // The person's own saved colours: updated in place.
        SkinSource::Saved(name) if skin.name != own.name => {
            validate_skin(&skin).map_err(|p| format!("This theme cannot be used: {}.", p.join("; ")))?;
            write_json(&skin_file(paths, &name), &skin).map_err(|e| format!("The theme could not be saved ({e})."))?;
            set_active_skin(paths, &name)?;
        }
        _ => {
            if skin.name == own.name {
                skin.name = share::my_colours_name(&own.name);
            }
            let name = save_skin(paths, &skin)?;
            set_active_skin(paths, &name)?;
        }
    }
    Ok(said)
}

/// A file or folder name from free text: lower case `a-z0-9-`, 1–40 characters.
pub fn slug(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars().flat_map(char::to_lowercase) {
        if c.is_ascii_alphanumeric() {
            out.push(c);
        } else if !out.ends_with('-') && !out.is_empty() {
            out.push('-');
        }
    }
    let out = truncate(out.trim_end_matches('-'), 40);
    if out.is_empty() { "theme".into() } else { out }
}

fn truncate(text: &str, max: usize) -> String {
    text.chars().take(max).collect::<String>().trim_end_matches('-').to_string()
}

fn capitalise(text: &str) -> String {
    let mut c = text.chars();
    match c.next() {
        Some(first) => format!("{}{}.", first.to_uppercase(), c.as_str()),
        None => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use crate::skin::HexColor;
    use std::fs;

    fn temp(name: &str) -> ConfigPaths {
        let dir = std::env::temp_dir().join(format!("tvl-theme-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        ConfigPaths::new(dir)
    }

    fn on_the_dock() -> Config {
        Config { active_shell: "dock".into(), ..Config::default() }
    }

    /// Settings as a Tenfoot from before 29 December 2026 wrote them.
    fn older_install(paths: &ConfigPaths, change: impl FnOnce(&mut Config)) {
        let mut config = on_the_dock();
        change(&mut config);
        let mut json = serde_json::to_value(&config).unwrap();
        json.as_object_mut().unwrap().remove("lookDefaults");
        write_json(&paths.config_file(), &json).unwrap();
    }

    fn weather(paths: &ConfigPaths) -> String {
        let config = paths.load_config().unwrap();
        find_shell("one-row").unwrap().resolve_options(config.shell_options.get("one-row"))["weather"].clone()
    }

    #[test]
    fn one_row_in_use_keeps_its_picture_and_its_weather_box() {
        let paths = temp("keep-one-row");
        older_install(&paths, |c| c.active_shell = "one-row".into());
        assert_eq!(keep_earlier_looks(&paths), Ok(true));
        let skin = load_active_skin(&paths, false).skin;
        assert_eq!((skin.shell.as_str(), skin.wallpaper.reference.as_str()), ("one-row", "bundled:dusk"));
        assert_eq!(skin.colors, safe_skin("one-row").colors);
        assert_eq!(weather(&paths), "box");
        // Once only: the person may then take the new look.
        reset_shell(&paths, "one-row").unwrap();
        assert_eq!(keep_earlier_looks(&paths), Ok(false));
        assert_eq!(load_active_skin(&paths, false).skin.wallpaper.reference, "bundled:cat");
        assert_eq!(weather(&paths), "plain");
        let _ = fs::remove_dir_all(&paths.root);
    }

    #[test]
    fn an_own_theme_and_own_settings_for_one_row_stay() {
        let paths = temp("keep-own-one-row");
        let mut own = safe_skin("one-row");
        own.name = "Mine".into();
        own.wallpaper.reference = "bundled:plum".into();
        let name = save_skin(&paths, &own).unwrap();
        let options = std::collections::BTreeMap::from([("row-names".to_string(), "hide".to_string())]);
        older_install(&paths, |c| {
            c.active_shell = "one-row".into();
            c.active_skin = name.clone();
            c.shell_skins.insert("one-row".into(), name.clone());
            c.shell_options.insert("one-row".into(), options);
        });
        assert_eq!(keep_earlier_looks(&paths), Ok(true));
        assert_eq!(load_active_skin(&paths, false).skin, own);
        assert_eq!(paths.load_config().unwrap().shell_options["one-row"]["row-names"], "hide");
        assert_eq!(weather(&paths), "box");
        let _ = fs::remove_dir_all(&paths.root);
    }

    #[test]
    fn other_home_screens_and_new_installs_are_left_alone() {
        let paths = temp("keep-others");
        assert_eq!(keep_earlier_looks(&paths), Ok(false), "no settings file yet");
        assert!(!paths.config_file().exists());
        older_install(&paths, |_| {});
        assert_eq!(keep_earlier_looks(&paths), Ok(false));
        assert_eq!(paths.load_config().unwrap().active_shell, "dock");
        set_shell(&paths, "one-row").unwrap();
        assert_eq!(load_active_skin(&paths, false).skin, safe_skin("one-row"), "never used: the look of today");
        // One row left for another home screen comes back as it was.
        older_install(&paths, |c| {
            c.home_widgets.insert("one-row".into(), Vec::new());
        });
        assert_eq!(keep_earlier_looks(&paths), Ok(true));
        assert_eq!(load_active_skin(&paths, false).skin.shell, "dock");
        set_shell(&paths, "one-row").unwrap();
        assert_eq!(load_active_skin(&paths, false).skin.wallpaper.reference, "bundled:dusk");
        let _ = fs::remove_dir_all(&paths.root);
    }

    fn blue() -> SkinV1 {
        let mut s = safe_skin("dock");
        s.name = "Grandma's Blue!".into();
        s.colors.accent = HexColor::parse("#7fb2ff").unwrap();
        s
    }

    /// A small picture file, warm orange.
    fn photo(dir: &Path, name: &str) -> PathBuf {
        let img = image::RgbImage::from_fn(64, 36, |x, _| image::Rgb([230, (120 + x) as u8, 60]));
        fs::create_dir_all(dir).unwrap();
        let path = dir.join(name);
        img.save(&path).unwrap();
        path
    }

    /// Owner, 12 December 2026: one text size (Settings, General). A theme
    /// never carries a text size of its own: saving or importing one keeps 1.
    #[test]
    fn a_saved_theme_has_no_text_size_of_its_own() {
        let paths = temp("no-skin-text");
        let mut skin = blue();
        skin.text_scale = 1.5;
        let name = save_skin(&paths, &skin).unwrap();
        assert_eq!(load_saved_skin(&paths, &name).unwrap().text_scale, 1.0);
        let _ = fs::remove_dir_all(&paths.root);
    }

    /// An older saved theme with its own text size: the size moves into the
    /// one text size once, so the person's text stays as big as it was.
    #[test]
    fn an_older_themes_text_size_moves_into_the_one_text_size() {
        let paths = temp("fold-text");
        let mut skin = blue();
        skin.text_scale = 1.25;
        let name = save_skin(&paths, &blue()).unwrap();
        // Written as an older Tenfoot did, with the theme's own size.
        write_json(&skin_file(&paths, &name), &skin).unwrap();
        let config = Config { text_scale: 1.25, active_skin: name.clone(), ..on_the_dock() };
        paths.save_config(&config).unwrap();

        assert_eq!(fold_skin_text_scale(&paths).unwrap(), Some(1.5));
        assert_eq!(paths.load_config().unwrap().text_scale, 1.5, "1.25 x 1.25, the nearest size");
        assert_eq!(load_saved_skin(&paths, &name).unwrap().text_scale, 1.0);
        // Once only.
        assert_eq!(fold_skin_text_scale(&paths).unwrap(), None);
        assert_eq!(paths.load_config().unwrap().text_scale, 1.5);
        let _ = fs::remove_dir_all(&paths.root);
    }

    /// Review, 12 December 2026: every colour pick is a `theme save` now, so
    /// the person's own colours are one file, updated in place, however many
    /// picks (and an older file that differs only in its text size is that
    /// file too).
    #[test]
    fn many_colour_picks_keep_one_file() {
        let paths = temp("many-picks");
        let mut older = blue();
        older.text_scale = 1.25;
        fs::create_dir_all(paths.skins_dir()).unwrap();
        write_json(&skin_file(&paths, &slug(&older.name)), &older).unwrap();
        for n in 0..20u8 {
            let mut skin = blue();
            skin.colors.accent = HexColor::parse(&format!("#7fb2{:02x}", 0x40 + n)).unwrap();
            let name = save_own_skin(&paths, &skin).unwrap();
            set_active_skin(&paths, &name).unwrap();
            assert_eq!(name, slug(&skin.name));
            assert_eq!(load_saved_skin(&paths, &name).unwrap().colors, skin.colors);
        }
        assert_eq!(fs::read_dir(paths.skins_dir()).unwrap().count(), 1, "one file for the person's colors");
        // Another theme with the same name for another look is not overwritten.
        let mut lavender = safe_skin("lavender");
        lavender.name = blue().name;
        let other = save_own_skin(&paths, &lavender).unwrap();
        assert_ne!(other, slug(&blue().name));
        let _ = fs::remove_dir_all(&paths.root);
    }

    /// Review, 12 December 2026: two looks' saved themes both at 1.25 fold
    /// once (the active one's size), never again when the other look is used.
    #[test]
    fn the_text_size_folds_once_for_every_look() {
        let paths = temp("fold-every-look");
        let mut living = blue();
        living.text_scale = 1.25;
        let mut lavender = safe_skin("lavender");
        lavender.name = "Purple".into();
        lavender.text_scale = 1.25;
        fs::create_dir_all(paths.skins_dir()).unwrap();
        write_json(&skin_file(&paths, "living"), &living).unwrap();
        write_json(&skin_file(&paths, "purple"), &lavender).unwrap();
        let mut shell_skins = std::collections::BTreeMap::new();
        shell_skins.insert("lavender".to_string(), "purple".to_string());
        let config = Config { active_skin: "living".into(), shell_skins, ..on_the_dock() };
        paths.save_config(&config).unwrap();

        assert_eq!(fold_skin_text_scale(&paths).unwrap(), Some(1.25));
        assert_eq!(load_saved_skin(&paths, "purple").unwrap().text_scale, 1.0, "every saved theme loses its size");
        set_shell(&paths, "lavender").unwrap();
        assert_eq!(fold_skin_text_scale(&paths).unwrap(), None);
        assert_eq!(paths.load_config().unwrap().text_scale, 1.25, "not 1.25 x 1.25");
        let _ = fs::remove_dir_all(&paths.root);
    }

    /// An active theme for another look was never shown (the safe skin was):
    /// its size is not folded in.
    #[test]
    fn a_theme_for_another_look_is_not_folded() {
        let paths = temp("fold-other-look");
        let mut lavender = safe_skin("lavender");
        lavender.name = "Purple".into();
        lavender.text_scale = 1.5;
        fs::create_dir_all(paths.skins_dir()).unwrap();
        write_json(&skin_file(&paths, "purple"), &lavender).unwrap();
        let config = Config { active_skin: "purple".into(), ..on_the_dock() };
        paths.save_config(&config).unwrap();
        assert_eq!(config.active_shell, "dock");
        assert_eq!(fold_skin_text_scale(&paths).unwrap(), None);
        assert_eq!(paths.load_config().unwrap().text_scale, 1.0);
        assert_eq!(load_saved_skin(&paths, "purple").unwrap().text_scale, 1.0);
        let _ = fs::remove_dir_all(&paths.root);
    }

    /// Saturday item 10: the person's own picture as the background.
    #[test]
    fn own_picture_becomes_the_wallpaper() {
        let paths = temp("own-picture");
        let pics = paths.root.join("usb");
        let file = photo(&pics, "Beach Day.png");
        let said = set_user_wallpaper(&paths, Some(&file)).unwrap();
        assert_eq!(said, "Your picture is the background now.");
        let skin = load_active_skin(&paths, false).skin;
        let kept = skin.wallpaper.reference.strip_prefix("user:").expect("a user: picture").to_string();
        assert!(kept.ends_with(".png"), "{kept}");
        assert_eq!(skin.wallpaper.accent, crate::skin::AccentMode::Auto);
        assert!(paths.wallpapers_dir().join(&kept).is_file(), "copied into Tenfoot's own folder");
        let own = safe_skin(DEFAULT_SHELL);
        assert_ne!(skin.colors.accent, own.colors.accent, "the accent comes from the picture");
        assert!(validate_skin(&skin).is_ok(), "the contrast floor holds");

        // Not a picture: refused, nothing changes.
        fs::write(pics.join("notes.txt"), "hello").unwrap();
        fs::write(pics.join("fake.jpg"), "not really").unwrap();
        for bad in ["notes.txt", "fake.jpg", "missing.png"] {
            assert!(set_user_wallpaper(&paths, Some(&pics.join(bad))).is_err(), "{bad} refused");
        }
        assert_eq!(load_active_skin(&paths, false).skin.wallpaper.reference, format!("user:{kept}"));

        // Back to the look's own picture.
        set_user_wallpaper(&paths, None).unwrap();
        assert_eq!(load_active_skin(&paths, false).skin.wallpaper.reference, own.wallpaper.reference);
        let _ = fs::remove_dir_all(&paths.root);
    }

    /// Review #4: two pictures with the same file name (cameras number their
    /// photos) are both kept; choosing one never changes another's file.
    #[test]
    fn same_named_pictures_never_overwrite_each_other() {
        let paths = temp("same-name");
        let first = photo(&paths.root.join("usb"), "IMG_0001.png");
        let blue = image::RgbImage::from_fn(64, 36, |_, y| image::Rgb([40, 60, (150 + y) as u8]));
        let other_dir = paths.root.join("phone");
        fs::create_dir_all(&other_dir).unwrap();
        let second = other_dir.join("IMG_0001.png");
        blue.save(&second).unwrap();
        let a = prepare_wallpaper(&paths, &first).unwrap();
        let a_bytes = fs::read(paths.wallpapers_dir().join(&a.name)).unwrap();
        let b = prepare_wallpaper(&paths, &second).unwrap();
        assert_ne!(a.name, b.name, "different pictures, different files");
        assert_eq!(fs::read(paths.wallpapers_dir().join(&a.name)).unwrap(), a_bytes, "the first is untouched");
        // The same picture again keeps one file.
        assert_eq!(prepare_wallpaper(&paths, &first).unwrap().name, a.name);
        let names: Vec<_> = fs::read_dir(paths.wallpapers_dir()).unwrap().flatten().map(|e| e.file_name()).collect();
        assert_eq!(names.len(), 2, "no temporary files left: {names:?}");
        let _ = fs::remove_dir_all(&paths.root);
    }

    /// Review #5: a network path is refused (no SMB connection from the
    /// daemon), and a picture larger than 4K is kept scaled down.
    #[test]
    fn network_paths_are_refused_and_big_pictures_scaled_down() {
        let paths = temp("big-picture");
        for unc in [r"\\server\share\a.png", "//server/share/a.png", r"\\?\UNC\server\share\a.png"] {
            assert!(prepare_wallpaper(&paths, Path::new(unc)).is_err(), "{unc} refused");
        }
        let wide = image::RgbImage::from_fn(5_000, 400, |x, _| image::Rgb([(x % 256) as u8, 90, 160]));
        let dir = paths.root.join("usb");
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join("panorama.png");
        wide.save(&file).unwrap();
        let kept = prepare_wallpaper(&paths, &file).unwrap();
        let (w, h) = image::image_dimensions(paths.wallpapers_dir().join(&kept.name)).unwrap();
        assert!(w <= 3_840 && h <= 2_160, "{w}x{h}");
        assert_eq!((w, h), (3_840, 307), "the shape is kept");
        let _ = fs::remove_dir_all(&paths.root);
    }

    /// Review #11: choosing pictures updates the person's saved colours in
    /// place (no new "(my colors)-N" each time), and the look's own picture
    /// keeps an accent the person chose by hand.
    #[test]
    fn pictures_update_the_saved_colours_in_place() {
        let paths = temp("in-place");
        let first = photo(&paths.root.join("usb"), "one.png");
        set_user_wallpaper(&paths, Some(&first)).unwrap();
        let blue = image::RgbImage::from_fn(64, 36, |_, y| image::Rgb([40, 60, (150 + y) as u8]));
        let second = paths.root.join("usb").join("two.png");
        blue.save(&second).unwrap();
        set_user_wallpaper(&paths, Some(&second)).unwrap();
        set_user_wallpaper(&paths, None).unwrap();
        let skins: Vec<_> = fs::read_dir(paths.skins_dir()).unwrap().flatten().collect();
        assert_eq!(skins.len(), 1, "one saved skin, updated in place");

        // An accent chosen by hand (Manual) stays when the look's picture comes back.
        let mut skin = load_active_skin(&paths, false).skin;
        skin.wallpaper.accent = crate::skin::AccentMode::Manual;
        skin.colors.accent = HexColor::parse("#7fb2ff").unwrap();
        let name = save_skin(&paths, &skin).unwrap();
        set_active_skin(&paths, &name).unwrap();
        set_user_wallpaper(&paths, None).unwrap();
        assert_eq!(load_active_skin(&paths, false).skin.colors.accent, HexColor::parse("#7fb2ff").unwrap());
        let _ = fs::remove_dir_all(&paths.root);
    }

    #[test]
    fn slugs() {
        assert_eq!(slug("Grandma's Blue!"), "grandma-s-blue");
        assert_eq!(slug("  "), "theme");
        assert_eq!(slug("Été 2026"), "t-2026");
        assert!(crate::apps::is_valid_id(&slug(&"x".repeat(90))));
        assert!(crate::apps::is_valid_id(&slug("--a--")));
    }

    #[test]
    fn empty_folder_gives_the_shell_default() {
        let paths = temp("empty");
        let active = load_active_skin(&paths, false);
        assert_eq!(active.source, SkinSource::ShellDefault);
        assert_eq!(active.skin, safe_skin(DEFAULT_SHELL));
    }

    #[test]
    fn broken_things_fall_back_to_safe_mode() {
        let paths = temp("broken");
        // A saved skin that breaks the rules.
        let mut bad = serde_json::to_value(blue()).unwrap();
        bad["motion"]["focusMs"] = 5000.into();
        write_json(&skin_file(&paths, "bad"), &bad).unwrap();
        fs::create_dir_all(paths.skins_dir()).unwrap();
        fs::write(skin_file(&paths, "garbage"), "{ not json").unwrap();
        for (shell, skin) in [
            ("dock", "bad"),
            ("dock", "garbage"),
            ("dock", "missing"),
            ("x-shell", "default"),
            ("lavender", "../../etc"),
        ] {
            let config = Config { active_shell: shell.into(), active_skin: skin.into(), ..Config::default() };
            paths.save_config(&config).unwrap();
            let active = load_active_skin(&paths, false);
            assert!(matches!(active.source, SkinSource::Safe { .. }), "{shell}/{skin}: {:?}", active.source);
            assert_eq!(validate_skin(&active.skin), Ok(()));
        }
        // An unreadable config file.
        fs::write(paths.config_file(), "{{{").unwrap();
        assert_eq!(load_active_skin(&paths, false).skin, safe_skin(DEFAULT_SHELL));
        fs::remove_dir_all(&paths.root).unwrap();
    }

    /// Big & Clear, Reactor, Meadow and Marquee were removed (9 December
    /// 2026). A config that still names one, a skin saved for one, or a
    /// theme code made for one shows the Dock's own look: no error,
    /// no safe mode.
    #[test]
    fn a_removed_shell_falls_back_to_the_dock() {
        let paths = temp("removed");
        let mut old = safe_skin(DEFAULT_SHELL);
        old.shell = "reactor".into();
        old.name = "Reactor blue".into();
        old.shell_tokens.clear();
        write_json(&skin_file(&paths, "reactor-blue"), &old).unwrap();
        let config = Config { active_shell: "reactor".into(), active_skin: "reactor-blue".into(), ..Config::default() };
        paths.save_config(&config).unwrap();
        assert_eq!(paths.load_config().unwrap().active_shell, DEFAULT_SHELL);
        let active = load_active_skin(&paths, false);
        assert_eq!(active, ActiveSkin { skin: safe_skin(DEFAULT_SHELL), source: SkinSource::ShellDefault });
        assert_eq!(load_active_skin(&paths, true).skin, safe_skin(DEFAULT_SHELL));

        // The skin saved for Reactor, chosen again: the Dock's own.
        assert_eq!(load_saved_skin(&paths, "reactor-blue"), Ok(safe_skin(DEFAULT_SHELL)));
        set_active_skin(&paths, "reactor-blue").unwrap();
        assert_eq!(load_active_skin(&paths, false).skin, safe_skin(DEFAULT_SHELL));
        assert_eq!(paths.load_config().unwrap().active_shell, DEFAULT_SHELL);

        // A theme code made for Reactor, with its glow setting.
        let code = share::test_code(br#"{"s":"reactor","o":{"glow":"off"}}"#);
        let (_, message) = import_code(&paths, &code).unwrap();
        assert!(message.contains(share::REMOVED_NOTE), "{message}");
        let config = paths.load_config().unwrap();
        assert_eq!(config.active_shell, DEFAULT_SHELL);
        assert!(!config.shell_options.contains_key("reactor"));
        assert_eq!(load_active_skin(&paths, false).skin, safe_skin(DEFAULT_SHELL));
        fs::remove_dir_all(&paths.root).unwrap();
    }

    fn blue_for(shell: &str) -> SkinV1 {
        SkinV1 { shell: shell.into(), ..blue() }
    }

    /// Living Room, Guide and Split Horizon Minimal were removed (30
    /// December 2026): the Dock takes the Living Room's people with their own
    /// colours and the settings it shares, and keeps them.
    #[test]
    fn people_on_the_living_room_move_to_the_dock_with_their_colors() {
        let paths = temp("moved");
        write_json(&skin_file(&paths, "mine"), &blue_for("living-room")).unwrap();
        let options = [("background", "rain"), ("apps-place", "bottom"), ("themed-icons", "on")]
            .map(|(id, value)| (id.to_string(), value.to_string()));
        let mut config = Config { active_shell: "living-room".into(), active_skin: "mine".into(), ..Config::default() };
        config.shell_options.insert("living-room".into(), options.into());
        config.shell_options.insert("dock".into(), [("themed-icons".to_string(), "off".to_string())].into());
        paths.save_config(&config).unwrap();

        let config = paths.load_config().unwrap();
        assert_eq!((config.active_shell.as_str(), config.active_skin.as_str()), ("dock", "mine"));
        let options = &config.shell_options["dock"];
        assert_eq!(options.get("background").map(String::as_str), Some("rain"));
        assert_eq!(options.get("themed-icons").map(String::as_str), Some("off"), "the Dock's own choice stays");
        assert!(!options.contains_key("apps-place"), "a setting the Dock does not have");
        assert_eq!(load_active_skin(&paths, false).skin, blue());

        // Away and back: still theirs.
        set_shell(&paths, "lavender").unwrap();
        set_shell(&paths, "dock").unwrap();
        assert_eq!(load_active_skin(&paths, false).skin, blue());
        fs::remove_dir_all(&paths.root).unwrap();
    }

    #[test]
    fn each_removed_shell_moves_to_the_closest_one() {
        for (old, now, keeps) in
            [("living-room", "dock", true), ("horizon-minimal", "split-horizon", true), ("guide", "lavender", false)]
        {
            let paths = temp(&format!("moved-{old}"));
            let mut config = Config { active_shell: old.into(), ..Config::default() };
            paths.save_config(&config).unwrap();
            let active = load_active_skin(&paths, false);
            assert_eq!(active, ActiveSkin { skin: safe_skin(now), source: SkinSource::ShellDefault }, "{old}");

            write_json(&skin_file(&paths, "mine"), &blue_for(old)).unwrap();
            config.active_skin = "mine".into();
            paths.save_config(&config).unwrap();
            let skin = load_active_skin(&paths, false).skin;
            assert_eq!(skin.shell, now);
            assert_eq!(skin.colors == blue().colors, keeps, "{old}");
            fs::remove_dir_all(&paths.root).unwrap();
        }
    }

    #[test]
    fn safe_mode_uses_the_active_shells_default() {
        let paths = temp("safe");
        let name = save_skin(&paths, &blue()).unwrap();
        set_active_skin(&paths, &name).unwrap();
        assert_eq!(load_active_skin(&paths, false).skin, blue());
        assert_eq!(load_active_skin(&paths, true).skin, safe_skin("dock"));
        set_shell(&paths, "lavender").unwrap();
        let active = load_active_skin(&paths, true);
        assert_eq!(active.skin, safe_skin("lavender"));
        assert_eq!(active.source, SkinSource::Safe { reason: "safe theme mode".into() });
        fs::remove_dir_all(&paths.root).unwrap();
    }

    #[test]
    fn save_set_reset_and_shell() {
        let paths = temp("store");
        assert_eq!(save_skin(&paths, &blue()).unwrap(), "grandma-s-blue");
        // Same skin again: same file. Different skin, same name: a new file.
        assert_eq!(save_skin(&paths, &blue()).unwrap(), "grandma-s-blue");
        let mut other = blue();
        other.colors.text_muted = HexColor::parse("#eeeeee").unwrap();
        assert_eq!(save_skin(&paths, &other).unwrap(), "grandma-s-blue-2");

        set_active_skin(&paths, "grandma-s-blue").unwrap();
        let active = load_active_skin(&paths, false);
        assert_eq!(active.source, SkinSource::Saved("grandma-s-blue".into()));
        assert!(set_active_skin(&paths, "nothing-here").unwrap_err().starts_with("There is no saved theme"));

        reset_skin(&paths).unwrap();
        assert_eq!(load_active_skin(&paths, false).source, SkinSource::ShellDefault);

        set_shell(&paths, "lavender").unwrap();
        assert_eq!(load_active_skin(&paths, false).skin, safe_skin("lavender"));
        assert!(set_shell(&paths, "windows-xp").unwrap_err().contains("dock"));
        fs::remove_dir_all(&paths.root).unwrap();
    }

    #[test]
    fn each_shell_keeps_its_own_look() {
        let paths = temp("per-shell");
        let name = save_skin(&paths, &blue()).unwrap();
        set_active_skin(&paths, &name).unwrap();
        let mut config = paths.load_config().unwrap();
        config.shell_options.insert("lavender".into(), [("name".to_string(), "on".to_string())].into());
        paths.save_config(&config).unwrap();

        // Away and back: the Dock's colours come back.
        set_shell(&paths, "lavender").unwrap();
        assert_eq!(load_active_skin(&paths, false).skin, safe_skin("lavender"));
        set_shell(&paths, "dock").unwrap();
        assert_eq!(load_active_skin(&paths, false).skin, blue());

        // A remembered skin that is gone or broken: the shell's own.
        fs::remove_file(skin_file(&paths, &name)).unwrap();
        set_shell(&paths, "lavender").unwrap();
        set_shell(&paths, "dock").unwrap();
        assert_eq!(load_active_skin(&paths, false).source, SkinSource::ShellDefault);

        // Reset one shell: its colours, settings and widgets; the others stay.
        let name = save_skin(&paths, &blue()).unwrap();
        set_active_skin(&paths, &name).unwrap();
        let mut config = paths.load_config().unwrap();
        config.home_widgets.insert("lavender".into(), vec![]);
        paths.save_config(&config).unwrap();
        assert!(reset_shell(&paths, "lavender").unwrap().starts_with("Lavender"));
        let config = paths.load_config().unwrap();
        assert!(!config.shell_options.contains_key("lavender") && !config.home_widgets.contains_key("lavender"));
        assert_eq!(config.shell_skins.get("dock"), Some(&name));
        reset_shell(&paths, "dock").unwrap();
        assert_eq!(load_active_skin(&paths, false).source, SkinSource::ShellDefault);
        assert!(paths.load_config().unwrap().shell_skins.is_empty());
        assert!(reset_shell(&paths, "nowhere").is_err());
        fs::remove_dir_all(&paths.root).unwrap();
    }

    #[test]
    fn codes_carry_settings_and_go_through_files() {
        let paths = temp("code-files");
        set_shell(&paths, "lavender").unwrap();
        let mut config = paths.load_config().unwrap();
        config.shell_options.insert("lavender".into(), [("name".to_string(), "on".to_string())].into());
        paths.save_config(&config).unwrap();
        let (code, file) = export_code_file(&paths).unwrap();
        assert!(code.starts_with("TVL2-"));
        assert_eq!(file, "lavender.txt");
        assert_eq!(code_files(&paths), vec![file.clone()]);

        // Somewhere else: the file brings the look and its setting.
        let other = temp("code-files-2");
        fs::create_dir_all(codes_dir(&other)).unwrap();
        fs::copy(codes_dir(&paths).join(&file), codes_dir(&other).join("from grandma.txt")).unwrap();
        fs::write(codes_dir(&other).join("notes.md"), "not listed").unwrap();
        assert_eq!(code_files(&other), vec!["from grandma.txt".to_string()]);
        let (_, message) = import_code_file(&other, "from grandma.txt").unwrap();
        assert!(message.contains("is in use"), "{message}");
        let config = other.load_config().unwrap();
        assert_eq!(config.active_shell, "lavender");
        assert_eq!(config.shell_options["lavender"]["name"], "on");

        // Never a path, never a big file.
        for bad in ["../config.json", "..\\x.txt", "C:\\x.txt", "a/b.txt", ".txt", "x.json"] {
            assert!(import_code_file(&other, bad).is_err(), "{bad}");
        }
        fs::write(codes_dir(&other).join("big.txt"), "A".repeat(code::MAX_CODE_CHARS * 3)).unwrap();
        assert!(import_code_file(&other, "big.txt").unwrap_err().contains("too big"));
        assert!(import_code_file(&other, "gone.txt").unwrap_err().contains("not there"));
        fs::remove_dir_all(&paths.root).unwrap();
        fs::remove_dir_all(&other.root).unwrap();
    }

    #[test]
    fn import_says_what_it_corrected() {
        let paths = temp("corrected");
        let mut grey = safe_skin("dock");
        grey.name = "Grey".into();
        grey.colors.text = HexColor::parse("#30384a").unwrap();
        let code = code::encode(&grey, None).unwrap();
        let (_, message) = import_code(&paths, &code).unwrap();
        assert!(message.contains(share::CONTRAST_NOTE), "{message}");
        let active = load_active_skin(&paths, false).skin;
        assert!(contrast::meets_floor(&active.colors));
        fs::remove_dir_all(&paths.root).unwrap();
    }

    #[test]
    fn import_and_export() {
        let paths = temp("codes");
        let code = code::encode(&blue(), None).unwrap();
        let (name, message) = import_code(&paths, &code).unwrap();
        assert_eq!(name, "grandma-s-blue");
        assert!(message.contains("Grandma's Blue!"));
        let again = export_code(&paths).unwrap();
        assert!(again.starts_with("TVL2-") && again.len() < code.len(), "{again}");
        assert_eq!(share::read_code(&again).unwrap().look.skin, blue());
        assert!(import_code(&paths, "TVL9-x").unwrap_err().contains("newer launcher"));
        assert!(import_code(&paths, "hello").unwrap_err().contains("not a theme code"));

        let mut packed = blue();
        packed.name = "Hills".into();
        packed.wallpaper.reference = "pack:wallpapers/hills.jpg".into();
        let code = code::encode(&packed, Some("hills.zip")).unwrap();
        let (_, message) = import_code(&paths, &code).unwrap();
        assert!(message.contains("hills.zip") && message.contains("built-in picture"), "{message}");
        fs::remove_dir_all(&paths.root).unwrap();
    }

    #[test]
    fn wallpaper_files() {
        let paths = temp("wall");
        let bundled = paths.root.join("bundled");
        fs::create_dir_all(&bundled).unwrap();
        fs::write(bundled.join("dusk.webp"), b"x").unwrap();
        let mut skin = safe_skin(DEFAULT_SHELL);
        skin.wallpaper.reference = "bundled:dusk".into();
        assert_eq!(wallpaper_file(&paths, &skin, &bundled, None), Some(bundled.join("dusk.webp")));
        skin.wallpaper.reference = "bundled:nope".into();
        assert_eq!(wallpaper_file(&paths, &skin, &bundled, None), None);
        skin.wallpaper.reference = "pack:wallpapers/a.png".into();
        assert_eq!(wallpaper_file(&paths, &skin, &bundled, None), None);
        skin.wallpaper.reference = "user:../x.png".into();
        assert_eq!(wallpaper_file(&paths, &skin, &bundled, None), None);
        fs::remove_dir_all(&paths.root).unwrap();
    }
}
