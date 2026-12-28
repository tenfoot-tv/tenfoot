//! The live look (from spike 0.13): a SkinV1 written into the Slint `Tokens`
//! global (the 11 colour roles, fonts, text scale, radii, wallpaper, motion),
//! plus the theme pack's style sheet (`pack.css`, src/style.rs). A shell's
//! own `shellTokens` are its screen's business (`Screen::skin_changed`).
//!
//! Where a skin comes from (launcher/ui/src/theme/apply.ts): the daemon's
//! `skin {shell, skin, safe}` message (`skin: null` or `safe` = the shell's
//! own skin); before it arrives, and in offline mode, the shell's own skin or
//! a `--skin <skin.json | theme code>` file.

use std::path::{Path, PathBuf};

use launcher_core::host;
use launcher_core::skin::{ColorRoles, HexColor, SkinV1, WallpaperRef};
use launcher_core::theme::system::{accent_ring, system_palette};
use launcher_core::theme::{safe_skin, share, validate_skin};
use slint::{Color, ComponentHandle, Image, Rgba8Pixel, SharedPixelBuffer};

use crate::core::pictures::open as open_picture;
use crate::look::{palette, system_look};
use crate::{AppWindow, FocusStyle, GlassNav, PackStyle, SystemLook, Tokens, style};

/// The bundled font families (ui/fonts, embedded in tenfoot.exe).
pub const FONTS: [&str; 2] = ["Atkinson Hyperlegible Next", "Lexend"];

/// A skin and the folder its pack files live in (wallpapers/, icons/, pack.css).
#[derive(Clone, Debug)]
pub struct Look {
    pub skin: SkinV1,
    pub folder: Option<PathBuf>,
}

impl Look {
    /// The shell's own look (safe theme mode uses this too).
    pub fn shell_default(shell: &str) -> Look {
        Look { skin: safe_skin(shell), folder: None }
    }
}

/// Reads a `skin.json` or a theme code file (`TVL1-`, `TVL2-`).
pub fn load(path: &Path) -> Result<Look, String> {
    let text = host::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let skin: SkinV1 = if text.trim_start().get(..3).is_some_and(|p| p.eq_ignore_ascii_case("TVL")) {
        share::read_code(text.trim()).map_err(|e| e.message())?.look.skin
    } else {
        serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?
    };
    validate_skin(&skin).map_err(|p| format!("This theme cannot be used: {}.", p.join("; ")))?;
    Ok(Look { skin, folder: path.parent().map(Path::to_path_buf) })
}

pub fn color(hex: &HexColor) -> Color {
    let s = hex.as_str();
    let (r, g, b) = hex.rgb();
    let a = if s.len() == 9 { u8::from_str_radix(&s[7..9], 16).unwrap_or(255) } else { 255 };
    Color::from_argb_u8(a, r, g, b)
}

/// A shell token's value: a colour, or a number with `rem` (or none).
pub fn token_color(skin: &SkinV1, name: &str) -> Option<Color> {
    skin.shell_tokens.get(name).and_then(|v| HexColor::parse(v)).map(|h| color(&h))
}

pub fn token_rem(skin: &SkinV1, name: &str) -> Option<f32> {
    let v = skin.shell_tokens.get(name)?;
    v.strip_suffix("rem").unwrap_or(v).trim().parse().ok()
}

/// The launcher's own files: the folder that holds `themes/default/wallpapers`
/// (next to tenfoot.exe when installed; the repository when built here).
pub fn find_assets() -> Option<PathBuf> {
    if cfg!(target_arch = "wasm32") {
        return Some(PathBuf::from(host::ASSETS_DIR));
    }
    let has = |d: &Path| d.join("themes/default/wallpapers").is_dir();
    if let Some(dir) = std::env::var_os("TENFOOT_ASSETS").map(PathBuf::from)
        && has(&dir)
    {
        return Some(dir);
    }
    let starts = [
        std::env::current_exe().ok().and_then(|e| e.parent().map(Path::to_path_buf)),
        std::env::current_dir().ok(),
        Some(PathBuf::from(env!("CARGO_MANIFEST_DIR"))),
    ];
    starts.into_iter().flatten().find_map(|start| start.ancestors().find(|d| has(d)).map(Path::to_path_buf))
}

fn wallpaper(skin: &SkinV1, folder: Option<&Path>, assets: Option<&Path>) -> Result<Option<Image>, String> {
    let find = |dir: PathBuf, stem: &str| {
        ["jpg", "png", "webp"].iter().map(|e| dir.join(format!("{stem}.{e}"))).find(|p| host::is_file(p))
    };
    let path = match skin.wallpaper.parse_ref() {
        Some(WallpaperRef::None) => return Ok(None),
        Some(WallpaperRef::Bundled(id)) => {
            let assets = assets.ok_or("the wallpapers folder is missing; showing the color")?;
            find(assets.join("themes/default/wallpapers"), id)
        }
        Some(WallpaperRef::Pack(file)) => {
            folder.and_then(|f| [f.join("wallpapers").join(file), f.join(file)].into_iter().find(|p| host::is_file(p)))
        }
        Some(WallpaperRef::User(file)) => launcher_core::config::ConfigPaths::from_env()
            .map(|p| p.wallpapers_dir().join(file))
            .filter(|p| host::is_file(p)),
        None => return Err(format!("\"{}\" is not a wallpaper reference", skin.wallpaper.reference)),
    };
    let path =
        path.ok_or_else(|| format!("the wallpaper {} is missing; showing the color", skin.wallpaper.reference))?;
    open_picture(&path).map(Some).ok_or_else(|| format!("{} cannot be read", path.display()))
}

/// The accent focus style's colour: the skin's accent where it keeps 3:1
/// against the background and both surfaces laid over it (what lies around a
/// focused item), otherwise the text colour (at least 7:1 by the skin rules).
pub fn focus_soft(skin: &SkinV1) -> HexColor {
    accent_ring(&skin.colors.accent, &skin.colors)
}

/// How the core marks the focused item: `--focus-style a|b|c|bold`.
pub fn parse_focus_style(name: &str) -> Option<FocusStyle> {
    match name {
        "a" | "soft" => Some(FocusStyle::Soft),
        "b" | "lift" => Some(FocusStyle::Lift),
        "c" | "accent" => Some(FocusStyle::Accent),
        "bold" => Some(FocusStyle::Bold),
        _ => None,
    }
}

/// Device settings that are not part of the skin (`display` from the daemon).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Display {
    pub text_scale: f64,
    pub reduce_motion: bool,
    pub lite: bool,
}

impl Default for Display {
    fn default() -> Display {
        Display { text_scale: 1.0, reduce_motion: false, lite: false }
    }
}

pub fn apply_display(ui: &AppWindow, display: Display) {
    let t = ui.global::<Tokens>();
    t.set_user_text_scale(display.text_scale as f32);
    t.set_reduce_motion(display.reduce_motion);
    t.set_lite(display.lite);
}

/// Writes the skin into the UI. Returns notes for the console (contrast,
/// missing files, a refused style sheet).
pub fn apply(ui: &AppWindow, look: &Look, assets: Option<&Path>) -> Vec<String> {
    let skin = &look.skin;
    let t = ui.global::<Tokens>();
    let mut notes: Vec<String> = skin.contrast_warnings();
    let c = &skin.colors;
    t.set_skin_color_background(color(&c.background));
    t.set_skin_color_surface(color(&c.surface));
    t.set_skin_color_surface_strong(color(&c.surface_strong));
    t.set_skin_color_text(color(&c.text));
    t.set_skin_color_text_muted(color(&c.text_muted));
    t.set_skin_color_accent(color(&c.accent));
    t.set_skin_color_on_accent(color(&c.on_accent));
    t.set_skin_color_focus(color(&c.focus));
    t.set_skin_color_focus_inner(color(&c.focus_inner));
    t.set_skin_focus_soft(color(&focus_soft(skin)));
    t.set_skin_color_scrim(color(&c.scrim));
    t.set_skin_color_warning(color(&c.warning));
    t.set_skin_color_selected(color(&c.selected));
    t.set_skin_color_on_selected(color(&c.on_selected));
    // The system screens, in the look the home screen chose (src/look.rs):
    // their own palette made from the skin, which a colour set changes too;
    // the plain look is the fixed Neutral palette with the skin's accent as
    // its ring (visual redesign D1).
    let system = system_look(&skin.shell);
    t.set_system_look(system);
    let n = match system {
        SystemLook::Glass => {
            let backdrop = crate::screens::blue_bar::backdrop(color(&c.accent));
            let glass = ui.global::<GlassNav>();
            glass.set_own_backdrop(backdrop.is_some());
            glass.set_backdrop(backdrop.unwrap_or_default());
            ColorRoles { accent: focus_soft(skin), ..c.clone() }
        }
        SystemLook::Plain => system_palette(&c.accent),
        look => {
            let own = palette(skin, look);
            t.set_system_color_lit(color(&own.lit));
            t.set_system_color_on_lit(color(&own.on_lit));
            own.roles
        }
    };
    t.set_system_color_background(color(&n.background));
    t.set_system_color_surface(color(&n.surface));
    t.set_system_color_surface_strong(color(&n.surface_strong));
    t.set_system_color_text(color(&n.text));
    t.set_system_color_text_muted(color(&n.text_muted));
    t.set_system_color_accent(color(&n.accent));
    t.set_system_color_on_accent(color(&n.on_accent));
    t.set_system_color_focus(color(&n.focus));
    t.set_system_color_focus_inner(color(&n.focus_inner));
    t.set_system_color_scrim(color(&n.scrim));
    t.set_system_color_warning(color(&n.warning));
    t.set_system_color_selected(color(&n.selected));
    t.set_system_color_on_selected(color(&n.on_selected));
    // The shells' scrims take the skin's scrim colour; the default (#00000080)
    // gives exactly the shells' own black scrims.
    let scrim = color(&c.scrim);
    t.set_scrim_color(scrim.with_alpha(1.0));
    t.set_scrim_strength(f32::from(scrim.alpha()) / 128.0);
    for (role, family) in [("body", &skin.fonts.body), ("display", &skin.fonts.display)] {
        if !FONTS.iter().any(|f| f.eq_ignore_ascii_case(family)) {
            notes.push(format!(
                "MISSING: the font \"{family}\" ({role})  How to fix: choose {} in the theme",
                FONTS.join(" or ")
            ));
        }
    }
    t.set_skin_font_body(skin.fonts.body.as_str().into());
    t.set_skin_font_display(skin.fonts.display.as_str().into());
    t.set_skin_radius_tile(skin.radii.tile as f32);
    t.set_skin_radius_card(skin.radii.card as f32);
    t.set_skin_radius_dock(skin.radii.dock as f32);
    t.set_skin_motion_focus(i64::from(skin.motion.focus_ms));
    t.set_skin_motion_screen(i64::from(skin.motion.screen_ms));
    t.set_skin_focus_scale(skin.motion.focus_scale as f32);
    t.set_skin_shadows(skin.motion.shadows);

    match wallpaper(skin, look.folder.as_deref(), assets) {
        Ok(Some(img)) => {
            t.set_wallpaper(img);
            t.set_has_wallpaper(true);
            // Dusk's lamp, its blue circle and the dark between them, which a phone would cut off.
            let dusk = matches!(skin.wallpaper.parse_ref(), Some(WallpaperRef::Bundled("dusk")));
            t.set_wallpaper_middle(if dusk { 0.74 } else { 0.5 });
        }
        Ok(None) => t.set_has_wallpaper(false),
        Err(e) => {
            notes.push(e);
            t.set_has_wallpaper(false);
        }
    }
    notes.extend(apply_style(ui, look.folder.as_deref(), None));
    notes
}

/// Reads `pack.css` (or `css`) and applies it; a refused sheet clears every part.
pub fn apply_style(ui: &AppWindow, folder: Option<&Path>, css: Option<&Path>) -> Vec<String> {
    let p = ui.global::<PackStyle>();
    let path = css.map(Path::to_path_buf).or_else(|| folder.map(|f| f.join("pack.css")));
    let (sheet, mut notes) = match path.as_ref().and_then(|path| host::read_to_string(path).ok().map(|t| (path, t))) {
        None => (style::Sheet::default(), Vec::new()),
        Some((path, css)) => {
            let base = path.parent().unwrap_or(Path::new("."));
            match style::parse(&css, base) {
                Ok(sheet) => (sheet, vec![format!("style sheet {} applied", path.display())]),
                Err(problems) => {
                    let mut n = vec![format!("The style sheet {} is not allowed:", path.display())];
                    n.extend(problems.into_iter().map(|p| format!("  - {p}")));
                    (style::Sheet::default(), n)
                }
            }
        }
    };
    notes.extend(sheet.warnings.iter().cloned());
    p.set_tile(sheet.part("tile"));
    p.set_tile_focus(sheet.part("tile:focus"));
    p.set_dock(sheet.part("dock"));
    p.set_dock_title(sheet.part("dock-title"));
    p.set_header(sheet.part("header"));
    p.set_clock(sheet.part("clock"));
    p.set_weather(sheet.part("weather-card"));
    p.set_chip(sheet.part("chip"));
    notes
}

/// The corner scrim (living-room/theme/tokens.css): an ellipse gradient at the
/// top-left corner, #000000b3 to 72 %, then fading out. One quarter, drawn
/// once; Slint's own radial gradient is a centred circle only.
pub fn corner_scrim() -> Image {
    const N: u32 = 256;
    const ALPHA: f32 = 0.7;
    const SOLID_TO: f32 = 0.72;
    let mut buf = SharedPixelBuffer::<Rgba8Pixel>::new(N, N);
    for (i, px) in buf.make_mut_slice().iter_mut().enumerate() {
        let (x, y) = ((i as u32 % N) as f32 + 0.5, (i as u32 / N) as f32 + 0.5);
        let d = ((x / N as f32).powi(2) + (y / N as f32).powi(2)).sqrt();
        let a = if d <= SOLID_TO {
            ALPHA
        } else if d >= 1.0 {
            0.0
        } else {
            ALPHA * (1.0 - (d - SOLID_TO) / (1.0 - SOLID_TO))
        };
        *px = Rgba8Pixel { r: 255, g: 255, b: 255, a: (a * 255.0).round() as u8 };
    }
    Image::from_rgba8(buf)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;

    fn css_vars(text: &str) -> BTreeMap<String, String> {
        let mut out = BTreeMap::new();
        for line in text.lines() {
            let line = line.trim();
            if let Some(rest) = line.strip_prefix("--")
                && let Some((name, value)) = rest.split_once(':')
            {
                out.insert(name.trim().to_string(), value.trim().trim_end_matches(';').trim().to_string());
            }
        }
        out
    }

    /// `name: value;` lines of a .slint global, keyed by property name.
    fn slint_props(text: &str) -> BTreeMap<String, String> {
        let mut out = BTreeMap::new();
        for line in text.lines() {
            let line = line.trim();
            let Some(decl) = line.split_once("property <").and_then(|(_, rest)| rest.split_once("> ")) else {
                continue;
            };
            if let Some((name, value)) = decl.1.split_once(':') {
                out.insert(name.trim().to_string(), value.trim().trim_end_matches(';').trim().to_string());
            }
        }
        out
    }

    /// The CSS value as the .slint tokens file writes it.
    fn slint_form(css: &str) -> Option<String> {
        if css.starts_with('#') || css.ends_with("ms") {
            return Some(css.to_string());
        }
        if let Some(n) = css.strip_suffix("rem") {
            return Some(format!("{n} * rem"));
        }
        if let Some(n) = css.strip_prefix("calc(").and_then(|r| r.strip_suffix("rem * var(--text-scale-total))")) {
            return Some(format!("{n} * rem * text-scale"));
        }
        css.parse::<f64>().ok().map(|_| css.to_string())
    }

    /// Tokens the visual redesign changed in the Slint build only.
    const REDESIGNED: [&str; 4] = ["font-size-", "skin-radius-", "skin-focus-scale", "line-height"];

    /// ui/tokens.slint keeps the values of launcher/ui/src/theme/tokens.css.
    #[test]
    fn tokens_match_css() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let Ok(css) = std::fs::read_to_string(root.join("../ui/src/theme/tokens.css")) else {
            return; // The React build is retired (Wave 4): nothing to compare with.
        };
        let slint = std::fs::read_to_string(root.join("ui/tokens.slint")).expect("ui/tokens.slint");
        let (css, props) = (css_vars(&css), slint_props(&slint));
        let renamed = |name: &str| match name {
            "radius-tile" | "radius-card" | "radius-dock" => format!("skin-{name}"),
            "motion-focus" | "motion-screen" => format!("skin-{name}"),
            "focus-scale" => "skin-focus-scale".to_string(),
            // The React build's skin text scale has no Slint token since
            // 12 December 2026 (one text size): nothing to compare.
            "text-scale" => String::new(),
            other => other.to_string(),
        };
        let mut checked = 0;
        let mut wrong = Vec::new();
        for (name, value) in &css {
            let Some(want) = slint_form(value) else { continue };
            let key = renamed(name);
            let Some(have) = props.get(&key) else { continue };
            // Values the tokens file computes (Lite mode, reduced motion) are not copies.
            if have.contains('?') {
                continue;
            }
            // The visual redesign (docs/handoff/visual-redesign-prompt.md) is
            // the Slint build's own: its type roles, the skin defaults and the
            // focus scale no longer follow the retired React build.
            if REDESIGNED.iter().any(|r| key.starts_with(r)) {
                continue;
            }
            // The floors (`max(...)`: the ring's least width, the readable text floor) are Slint's own.
            let have = have
                .trim_start_matches("max(4px, ")
                .trim_start_matches("max(1px, ")
                .trim_start_matches("max(font-size-floor, ")
                .trim_end_matches(')');
            let want = if key.starts_with("skin-radius") { want.trim_end_matches(" * rem").to_string() } else { want };
            checked += 1;
            if have != want {
                wrong.push(format!("--{name}: CSS {value}, Slint {have}"));
            }
        }
        assert!(wrong.is_empty(), "ui/tokens.slint differs from tokens.css:\n{}", wrong.join("\n"));
        for must in ["color-background", "color-focus", "font-size-body", "space-m", "focus-ring-width"] {
            assert!(props.contains_key(must), "ui/tokens.slint has no {must}");
        }
        assert!(checked >= 20, "only {checked} tokens compared");
    }

    #[test]
    fn accent_focus_falls_back_to_the_text_colour() {
        let mut skin = safe_skin("living-room");
        assert_eq!(focus_soft(&skin), skin.colors.accent, "the default accent keeps 3:1");
        skin.colors.accent = HexColor::parse("#20264a").expect("colour");
        assert_eq!(focus_soft(&skin), skin.colors.text);
        assert_eq!(parse_focus_style("a"), Some(FocusStyle::Soft));
        assert_eq!(parse_focus_style("x"), None);
    }

    /// The system palette in ui/tokens.slint is the core's Neutral palette
    /// (src/skin.rs writes it too; the defaults show before the first skin).
    #[test]
    fn system_palette_matches_the_core() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let slint = std::fs::read_to_string(root.join("ui/tokens.slint")).expect("ui/tokens.slint");
        let props = slint_props(&slint);
        let n = launcher_core::theme::system::system_colors();
        for ((role, _), want) in launcher_core::skin::ColorRoles::ROLES.iter().zip([
            &n.background,
            &n.surface,
            &n.surface_strong,
            &n.text,
            &n.text_muted,
            &n.accent,
            &n.on_accent,
            &n.focus,
            &n.focus_inner,
            &n.scrim,
            &n.warning,
            &n.selected,
            &n.on_selected,
        ]) {
            let mut name = String::from("system-color-");
            for ch in role.chars() {
                if ch.is_ascii_uppercase() {
                    name.push('-');
                }
                name.push(ch.to_ascii_lowercase());
            }
            assert_eq!(props.get(&name).map(String::as_str), Some(want.as_str()), "{name}");
        }
    }

    #[test]
    fn shell_tokens_read_colours_and_rem() {
        let mut skin = safe_skin("living-room");
        skin.shell_tokens.insert("dockTop".into(), "30rem".into());
        skin.shell_tokens.insert("sun".into(), "#ff0000".into());
        assert_eq!(token_rem(&skin, "dockTop"), Some(30.0));
        assert_eq!(token_color(&skin, "sun"), Some(Color::from_rgb_u8(255, 0, 0)));
        assert_eq!(token_rem(&skin, "rowGap"), None);
    }

    #[test]
    fn loads_skin_files_and_theme_codes() {
        let data = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/data");
        let daylight = load(&data.join("skins/daylight/skin.json")).expect("daylight");
        assert!(daylight.folder.is_some());
        let plum = load(&data.join("skins/plum-night.code.txt")).expect("theme code");
        assert_eq!(plum.skin.shell, "living-room");
    }
}
