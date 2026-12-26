//! The skin: a versioned JSON document of colours, fonts, sizes, wallpaper,
//! sounds and motion (plan-amendments "Phase 1 design" item 4).
//!
//! Frozen contract: `docs/contracts.md` §2. Change it only through the lead.
//! The UI turns a skin into CSS variables with the same names as
//! [`SkinV1::css_variables`]; the theme agent keeps the TypeScript side in step.

use std::collections::BTreeMap;
use std::fmt;

use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// The only skin version this code reads and writes.
pub const SKIN_VERSION: u32 = 1;

/// Plan §6.4 limits that no skin may exceed.
pub const MAX_FOCUS_MS: u32 = 150;
pub const MAX_SCREEN_MS: u32 = 200;
pub const MAX_FOCUS_SCALE: f64 = 1.06;
/// Most shell-specific tokens a skin may carry.
pub const MAX_SHELL_TOKENS: usize = 64;

/// A `#rrggbb` or `#rrggbbaa` colour, stored in lower case.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct HexColor(String);

impl HexColor {
    pub fn parse(text: &str) -> Option<HexColor> {
        let hex = text.strip_prefix('#')?;
        let ok = (hex.len() == 6 || hex.len() == 8) && hex.bytes().all(|b| b.is_ascii_hexdigit());
        ok.then(|| HexColor(text.to_ascii_lowercase()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Red, green and blue, 0–255 (alpha is ignored).
    pub fn rgb(&self) -> (u8, u8, u8) {
        let byte = |i: usize| u8::from_str_radix(&self.0[i..i + 2], 16).unwrap_or(0);
        (byte(1), byte(3), byte(5))
    }

    /// WCAG 2 relative luminance.
    pub fn luminance(&self) -> f64 {
        let channel = |c: u8| {
            let c = f64::from(c) / 255.0;
            if c <= 0.039_28 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
        };
        let (r, g, b) = self.rgb();
        0.2126 * channel(r) + 0.7152 * channel(g) + 0.0722 * channel(b)
    }

    /// WCAG 2 contrast ratio between two opaque colours, 1.0–21.0.
    pub fn contrast(&self, other: &HexColor) -> f64 {
        let (a, b) = (self.luminance(), other.luminance());
        let (hi, lo) = if a > b { (a, b) } else { (b, a) };
        (hi + 0.05) / (lo + 0.05)
    }
}

impl fmt::Display for HexColor {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl Serialize for HexColor {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&self.0)
    }
}

impl<'de> Deserialize<'de> for HexColor {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let text = String::deserialize(d)?;
        HexColor::parse(&text).ok_or_else(|| serde::de::Error::custom(format!("\"{text}\" is not a #rrggbb color")))
    }
}

/// A complete skin.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SkinV1 {
    /// Always 1 for this struct. A larger number fails with a clear message.
    pub version: u32,
    pub name: String,
    /// The shell this skin was made for (`living-room`, `one-row`, `lavender`).
    pub shell: String,
    pub colors: ColorRoles,
    pub fonts: Fonts,
    /// No longer used (owner, 12 December 2026: one text size, Settings,
    /// General). Kept so older files and theme codes still load; a saved
    /// theme always has 1, and an older theme's size moves into the one text
    /// size once (`theme::fold_skin_text_scale`).
    pub text_scale: f64,
    pub radii: Radii,
    pub wallpaper: Wallpaper,
    #[serde(default)]
    pub sounds: Sounds,
    pub motion: Motion,
    /// Tokens only one shell understands, by name (camelCase), for `shell`.
    /// Values are a colour, a number, or a number with rem, %, or ms.
    #[serde(default)]
    pub shell_tokens: BTreeMap<String, String>,
}

/// Named colour roles. Every shell uses these names; none adds its own colours
/// except through `shell_tokens`.
///
/// `selected` and `on_selected` came with the visual redesign (redesign prompt
/// §3.3): a skin written before them still loads, with the defaults of
/// [`ColorRoles::default_selected`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", from = "ColorRolesFile")]
pub struct ColorRoles {
    /// Behind everything when the wallpaper is missing or loading.
    pub background: HexColor,
    /// Cards and docks drawn over the wallpaper (usually with alpha).
    pub surface: HexColor,
    /// A stronger surface: dialogs, the settings screen.
    pub surface_strong: HexColor,
    pub text: HexColor,
    pub text_muted: HexColor,
    /// Auto-picked from the wallpaper when `wallpaper.accent` is `auto`.
    pub accent: HexColor,
    pub on_accent: HexColor,
    /// The thick focus outline (yellow in the default shell).
    pub focus: HexColor,
    /// The dark inner ring that keeps the outline visible on light tiles.
    pub focus_inner: HexColor,
    /// Darkens the wallpaper under text.
    pub scrim: HexColor,
    /// Errors only.
    pub warning: HexColor,
    /// What is chosen (a chosen chip, an On pill, the theme in use): a quiet
    /// fill, never the accent. The accent means only "where the focus is".
    pub selected: HexColor,
    /// Text and the check mark on `selected`.
    pub on_selected: HexColor,
}

/// `ColorRoles` as a file may hold it: skins and theme codes written before
/// the redesign have no `selected` / `onSelected`.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ColorRolesFile {
    background: HexColor,
    surface: HexColor,
    surface_strong: HexColor,
    text: HexColor,
    text_muted: HexColor,
    accent: HexColor,
    on_accent: HexColor,
    focus: HexColor,
    focus_inner: HexColor,
    scrim: HexColor,
    warning: HexColor,
    selected: Option<HexColor>,
    on_selected: Option<HexColor>,
}

impl From<ColorRolesFile> for ColorRoles {
    fn from(f: ColorRolesFile) -> ColorRoles {
        let (selected, on_selected) = ColorRoles::default_selected(&f.text, &f.background);
        ColorRoles {
            background: f.background,
            surface: f.surface,
            surface_strong: f.surface_strong,
            text: f.text,
            text_muted: f.text_muted,
            accent: f.accent,
            on_accent: f.on_accent,
            focus: f.focus,
            focus_inner: f.focus_inner,
            scrim: f.scrim,
            warning: f.warning,
            selected: f.selected.unwrap_or(selected),
            on_selected: f.on_selected.unwrap_or(on_selected),
        }
    }
}

/// The `selected` pair of a dark skin (light text): a quiet light fill.
pub const SELECTED_ON_DARK: (&str, &str) = ("#d9dde3", "#14171c");
/// The `selected` pair of a light skin (dark text): a deep fill.
pub const SELECTED_ON_LIGHT: (&str, &str) = ("#1f3d68", "#ffffff");

impl ColorRoles {
    /// `selected` and `on_selected` for a skin that does not name them: a
    /// light fill where the text is lighter than the background (dark skins),
    /// a deep one otherwise. Both pairs are over 7:1.
    pub fn default_selected(text: &HexColor, background: &HexColor) -> (HexColor, HexColor) {
        let (fill, ink) = if text.luminance() >= background.luminance() { SELECTED_ON_DARK } else { SELECTED_ON_LIGHT };
        let parse = |s: &str| HexColor::parse(s).expect("a literal color");
        (parse(fill), parse(ink))
    }

    /// Role names in the order the editor lists them, with their CSS variable.
    pub const ROLES: [(&'static str, &'static str); 13] = [
        ("background", "--color-background"),
        ("surface", "--color-surface"),
        ("surfaceStrong", "--color-surface-strong"),
        ("text", "--color-text"),
        ("textMuted", "--color-text-muted"),
        ("accent", "--color-accent"),
        ("onAccent", "--color-on-accent"),
        ("focus", "--color-focus"),
        ("focusInner", "--color-focus-inner"),
        ("scrim", "--color-scrim"),
        ("warning", "--color-warning"),
        ("selected", "--color-selected"),
        ("onSelected", "--color-on-selected"),
    ];

    fn values(&self) -> [&HexColor; 13] {
        [
            &self.background,
            &self.surface,
            &self.surface_strong,
            &self.text,
            &self.text_muted,
            &self.accent,
            &self.on_accent,
            &self.focus,
            &self.focus_inner,
            &self.scrim,
            &self.warning,
            &self.selected,
            &self.on_selected,
        ]
    }
}

/// Open-licensed font families bundled with the launcher (no web fonts).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Fonts {
    pub body: String,
    pub display: String,
}

/// Corner radii in rem (1 rem is 1/96 of the screen width).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Radii {
    pub tile: f64,
    pub card: f64,
    pub dock: f64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Wallpaper {
    /// `bundled:<id>`, `pack:<file>`, `user:<file in the wallpaper cache>`,
    /// or `none` (no picture: the background colour only).
    #[serde(rename = "ref")]
    pub reference: String,
    pub accent: AccentMode,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum AccentMode {
    Auto,
    Manual,
}

/// Where a wallpaper comes from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WallpaperRef<'a> {
    /// `none`: no picture; shells show `--color-background`.
    None,
    Bundled(&'a str),
    Pack(&'a str),
    User(&'a str),
}

impl Wallpaper {
    pub fn parse_ref(&self) -> Option<WallpaperRef<'_>> {
        if self.reference == "none" {
            return Some(WallpaperRef::None);
        }
        let (kind, rest) = self.reference.split_once(':')?;
        let safe = !rest.is_empty()
            && rest.len() <= 120
            && !rest.contains("..")
            && !rest.starts_with('/')
            && !rest.contains('\\')
            && !rest.contains(':');
        if !safe {
            return None;
        }
        match kind {
            "bundled" => Some(WallpaperRef::Bundled(rest)),
            "pack" => Some(WallpaperRef::Pack(rest)),
            "user" => Some(WallpaperRef::User(rest)),
            _ => None,
        }
    }
}

/// UI sounds: off by default (brief §3).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Sounds {
    pub enabled: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pack: Option<String>,
}

/// Movement settings, capped by plan §6.4.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Motion {
    pub focus_ms: u32,
    pub screen_ms: u32,
    pub focus_scale: f64,
    /// Draw the prepared shadow image under the focused tile (never in Lite mode).
    pub shadows: bool,
}

fn kebab(name: &str) -> String {
    let mut out = String::with_capacity(name.len() + 4);
    for c in name.chars() {
        if c.is_ascii_uppercase() {
            out.push('-');
            out.push(c.to_ascii_lowercase());
        } else {
            out.push(c);
        }
    }
    out
}

fn is_token_name(name: &str) -> bool {
    (1..=40).contains(&name.len())
        && name.starts_with(|c: char| c.is_ascii_lowercase())
        && name.chars().all(|c| c.is_ascii_alphanumeric())
}

fn is_font_family(name: &str) -> bool {
    (1..=40).contains(&name.len()) && name.chars().all(|c| c.is_ascii_alphanumeric() || c == ' ' || c == '-')
}

/// A shell token value: a colour, or a number with an allowed unit.
fn is_token_value(value: &str) -> bool {
    if HexColor::parse(value).is_some() {
        return true;
    }
    let number_end = value.find(|c: char| !(c.is_ascii_digit() || c == '.')).unwrap_or(value.len());
    let (number, unit) = value.split_at(number_end);
    number.parse::<f64>().is_ok_and(|n| n.is_finite() && n <= 10_000.0) && matches!(unit, "" | "rem" | "%" | "ms")
}

impl SkinV1 {
    /// Checks every value against the limits. `allowed_shell_tokens` is the
    /// token list from the shell's `shell.json`. Returns every problem.
    pub fn validate(&self, allowed_shell_tokens: &[&str]) -> Result<(), Vec<String>> {
        let mut p = Vec::new();
        if self.version != SKIN_VERSION {
            p.push(format!("this skin is version {}; this launcher reads version {SKIN_VERSION}", self.version));
        }
        let name_chars = self.name.trim().chars().count();
        if name_chars == 0 || name_chars > 40 {
            p.push("the skin name must have 1 to 40 characters".into());
        }
        if !crate::apps::is_valid_id(&self.shell) {
            p.push(format!("\"{}\" is not a shell name", self.shell));
        }
        for (label, font) in [("body", &self.fonts.body), ("display", &self.fonts.display)] {
            if !is_font_family(font) {
                p.push(format!("the {label} font name \"{font}\" is not allowed"));
            }
        }
        if !(1.0..=2.0).contains(&self.text_scale) {
            p.push("text scale must be between 1.0 and 2.0".into());
        }
        for (label, r) in [("tile", self.radii.tile), ("card", self.radii.card), ("dock", self.radii.dock)] {
            if !(0.0..=4.0).contains(&r) {
                p.push(format!("the {label} corner radius must be 0 to 4 rem"));
            }
        }
        if self.wallpaper.parse_ref().is_none() {
            p.push(format!(
                "wallpaper \"{}\" must be none, bundled:<id>, pack:<file> or user:<file>",
                self.wallpaper.reference
            ));
        }
        if self.motion.focus_ms > MAX_FOCUS_MS {
            p.push(format!("focus movement may take at most {MAX_FOCUS_MS} ms"));
        }
        if self.motion.screen_ms > MAX_SCREEN_MS {
            p.push(format!("screen changes may take at most {MAX_SCREEN_MS} ms"));
        }
        if !(1.0..=MAX_FOCUS_SCALE).contains(&self.motion.focus_scale) {
            p.push("the focused tile may grow by at most 6 %".into());
        }
        if self.shell_tokens.len() > MAX_SHELL_TOKENS {
            p.push(format!("at most {MAX_SHELL_TOKENS} shell tokens"));
        }
        for (name, value) in &self.shell_tokens {
            if !is_token_name(name) || !allowed_shell_tokens.contains(&name.as_str()) {
                p.push(format!("shell {} has no token called \"{name}\"", self.shell));
            } else if !is_token_value(value) {
                p.push(format!("token {name}: \"{value}\" is not a color or size"));
            }
        }
        if p.is_empty() { Ok(()) } else { Err(p) }
    }

    /// Accessibility floor (CONTRIBUTING.md rule 8): returns warnings, never blocks,
    /// one per colour for its weakest pair in `theme::contrast::PAIRS`. The
    /// editor shows them; safe theme mode does not depend on them.
    pub fn contrast_warnings(&self) -> Vec<String> {
        crate::theme::contrast::shortfalls(&self.colors)
            .into_iter()
            .map(|(p, ratio)| format!("{}: contrast {ratio:.1}:1, needs {}:1", p.what, p.min))
            .collect()
    }

    /// The CSS custom properties this skin defines, in a stable order.
    pub fn css_variables(&self) -> Vec<(String, String)> {
        let mut v: Vec<(String, String)> = ColorRoles::ROLES
            .iter()
            .zip(self.colors.values())
            .map(|((_, var), color)| ((*var).to_string(), color.to_string()))
            .collect();
        let family = |name: &str| format!("\"{name}\", system-ui, sans-serif");
        v.push(("--font-body".into(), family(&self.fonts.body)));
        v.push(("--font-display".into(), family(&self.fonts.display)));
        v.push(("--text-scale".into(), self.text_scale.to_string()));
        v.push(("--radius-tile".into(), format!("{}rem", self.radii.tile)));
        v.push(("--radius-card".into(), format!("{}rem", self.radii.card)));
        v.push(("--radius-dock".into(), format!("{}rem", self.radii.dock)));
        v.push(("--motion-focus".into(), format!("{}ms", self.motion.focus_ms)));
        v.push(("--motion-screen".into(), format!("{}ms", self.motion.screen_ms)));
        v.push(("--focus-scale".into(), self.motion.focus_scale.to_string()));
        v.push(("--shadow-opacity-focused".into(), if self.motion.shadows { "1" } else { "0" }.into()));
        for (name, value) in &self.shell_tokens {
            v.push((format!("--shell-{}-{}", self.shell, kebab(name)), value.clone()));
        }
        v
    }
}

/// Theme codes (brief §4): `TVL1-<base64url(deflate(JSON))>-<checksum>`.
///
/// The JSON is a [`ThemeCodePayload`]. The checksum is the CRC-32 (IEEE) of the
/// uncompressed JSON bytes as 8 lower-case hex digits. Encoding and decoding
/// live in `theme.rs` (theme agent, Wave 2); these types are the contract.
pub mod theme_code {
    use super::SkinV1;
    use serde::{Deserialize, Serialize};

    /// Readable prefix; the digit is the format version.
    pub const PREFIX: &str = "TVL1";
    /// Longest code accepted, so pasting a novel fails fast.
    pub const MAX_CODE_CHARS: usize = 8_192;
    /// Largest uncompressed JSON accepted (zip-bomb guard).
    pub const MAX_JSON_BYTES: usize = 32_768;

    /// What a theme code carries: a skin (with its shell name and wallpaper
    /// reference) and never any image.
    #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
    #[serde(rename_all = "camelCase")]
    pub struct ThemeCodePayload {
        pub skin: SkinV1,
        /// Name of a theme pack file that holds the real wallpaper, if any.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub pack_hint: Option<String>,
    }

    /// Why a code was refused. Every variant has a message for the TV.
    #[derive(Clone, Debug, PartialEq)]
    pub enum ThemeCodeError {
        /// Not of the form `TVL<n>-...-...`.
        NotACode,
        /// `TVL2-` or later: made by a newer launcher.
        NewerVersion(u32),
        TooLong,
        /// The checksum does not match: a character was lost when copying.
        Damaged,
        /// It decodes, but the skin breaks the rules.
        InvalidSkin(Vec<String>),
    }

    impl ThemeCodeError {
        /// Plain words for the TV screen and `launcherctl`.
        pub fn message(&self) -> String {
            match self {
                ThemeCodeError::NotACode => "This is not a theme code. Theme codes start with TVL.".into(),
                ThemeCodeError::NewerVersion(v) => {
                    format!("This theme code is from a newer launcher (version {v}). Update the launcher to use it.")
                }
                ThemeCodeError::TooLong => "This theme code is too long.".into(),
                ThemeCodeError::Damaged => "This theme code is damaged. Copy it again, all of it.".into(),
                ThemeCodeError::InvalidSkin(problems) => {
                    format!("This theme cannot be used: {}.", problems.join("; "))
                }
            }
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A valid skin for tests in this crate.
    pub fn sample() -> SkinV1 {
        let c = |s: &str| HexColor::parse(s).unwrap();
        SkinV1 {
            version: 1,
            name: "Dusk".into(),
            shell: "living-room".into(),
            colors: ColorRoles {
                background: c("#171b38"),
                surface: c("#080c1c8c"),
                surface_strong: c("#0d1226"),
                text: c("#ffffff"),
                text_muted: c("#d6dcf0"),
                accent: c("#e9b872"),
                on_accent: c("#1a1206"),
                focus: c("#ffd23f"),
                focus_inner: c("#0d1226"),
                scrim: c("#00000080"),
                warning: c("#ffb4a8"),
                selected: c("#d9dde3"),
                on_selected: c("#14171c"),
            },
            fonts: Fonts { body: "Inter".into(), display: "Outfit".into() },
            text_scale: 1.0,
            radii: Radii { tile: 1.2, card: 1.4, dock: 1.8 },
            wallpaper: Wallpaper { reference: "bundled:dusk".into(), accent: AccentMode::Auto },
            sounds: Sounds::default(),
            motion: Motion { focus_ms: 150, screen_ms: 200, focus_scale: 1.06, shadows: true },
            shell_tokens: BTreeMap::from([("tileHeight".into(), "11rem".into())]),
        }
    }

    #[test]
    fn hex_colours() {
        assert!(HexColor::parse("#FFD23F").is_some());
        assert_eq!(HexColor::parse("#FFD23F").unwrap().as_str(), "#ffd23f");
        assert!(HexColor::parse("#ffd23f80").is_some());
        assert!(HexColor::parse("ffd23f").is_none());
        assert!(HexColor::parse("#fff").is_none());
        assert!(HexColor::parse("#gggggg").is_none());
        let white = HexColor::parse("#ffffff").unwrap();
        let black = HexColor::parse("#000000").unwrap();
        assert!((white.contrast(&black) - 21.0).abs() < 0.01);
    }

    #[test]
    fn sample_is_valid_and_round_trips() {
        let skin = sample();
        assert_eq!(skin.validate(&["tileHeight"]), Ok(()));
        assert!(skin.contrast_warnings().is_empty(), "{:?}", skin.contrast_warnings());
        let json = serde_json::to_string(&skin).unwrap();
        assert!(json.contains(r#""ref":"bundled:dusk""#));
        let back: SkinV1 = serde_json::from_str(&json).unwrap();
        assert_eq!(back, skin);
    }

    /// A skin from before the redesign (no `selected` / `onSelected`) still
    /// loads; a dark one gets the light chosen fill, a light one the deep one,
    /// and both read at 7:1.
    #[test]
    fn skins_without_the_selected_roles_still_load() {
        let mut json: serde_json::Value = serde_json::to_value(sample()).unwrap();
        let colors = json["colors"].as_object_mut().unwrap();
        colors.remove("selected");
        colors.remove("onSelected");
        let dark: SkinV1 = serde_json::from_value(json.clone()).unwrap();
        assert_eq!(dark.colors.selected.as_str(), SELECTED_ON_DARK.0);
        assert_eq!(dark.colors.on_selected.as_str(), SELECTED_ON_DARK.1);
        json["colors"]["text"] = "#101c33".into();
        json["colors"]["background"] = "#eaf2fc".into();
        let light: SkinV1 = serde_json::from_value(json).unwrap();
        assert_eq!(light.colors.selected.as_str(), SELECTED_ON_LIGHT.0);
        for pair in [SELECTED_ON_DARK, SELECTED_ON_LIGHT] {
            let (fill, ink) = (HexColor::parse(pair.0).unwrap(), HexColor::parse(pair.1).unwrap());
            assert!(ink.contrast(&fill) >= 7.0, "{pair:?}");
        }
        let json = serde_json::to_string(&dark).unwrap();
        assert!(json.contains(r##""onSelected":"#14171c""##), "{json}");
    }

    #[test]
    fn limits_are_enforced() {
        let mut skin = sample();
        skin.version = 2;
        skin.motion.focus_ms = 400;
        skin.motion.focus_scale = 1.2;
        skin.text_scale = 3.0;
        skin.wallpaper.reference = "user:../../secrets".into();
        skin.shell_tokens.insert("sneaky".into(), "1rem".into());
        skin.shell_tokens.insert("tileHeight".into(), "url(http://x)".into());
        let problems = skin.validate(&["tileHeight"]).unwrap_err();
        assert_eq!(problems.len(), 7, "{problems:#?}");
    }

    #[test]
    fn contrast_warnings_do_not_block() {
        let mut skin = sample();
        skin.colors.text = HexColor::parse("#30365a").unwrap();
        assert_eq!(skin.validate(&["tileHeight"]), Ok(()));
        assert_eq!(skin.contrast_warnings().len(), 1);
    }

    #[test]
    fn css_variable_names() {
        let vars = sample().css_variables();
        let get = |k: &str| vars.iter().find(|(n, _)| n == k).map(|(_, v)| v.as_str());
        assert_eq!(get("--color-surface-strong"), Some("#0d1226"));
        assert_eq!(get("--color-on-selected"), Some("#14171c"));
        assert_eq!(get("--radius-tile"), Some("1.2rem"));
        assert_eq!(get("--motion-focus"), Some("150ms"));
        assert_eq!(get("--shell-living-room-tile-height"), Some("11rem"));
        assert_eq!(get("--font-display"), Some("\"Outfit\", system-ui, sans-serif"));
    }

    #[test]
    fn wallpaper_refs() {
        let w = |r: &str| Wallpaper { reference: r.into(), accent: AccentMode::Manual };
        assert_eq!(w("bundled:dusk").parse_ref(), Some(WallpaperRef::Bundled("dusk")));
        assert_eq!(w("pack:hills.jpg").parse_ref(), Some(WallpaperRef::Pack("hills.jpg")));
        assert_eq!(w("user:a/b.jpg").parse_ref(), Some(WallpaperRef::User("a/b.jpg")));
        assert_eq!(w("none").parse_ref(), Some(WallpaperRef::None));
        for bad in ["dusk", "none:", "None", "http://x/y.jpg", "user:C:\\x.jpg", "pack:../x", "user:/etc/x"] {
            assert_eq!(w(bad).parse_ref(), None, "{bad}");
        }
    }

    #[test]
    fn theme_code_errors_read_plainly() {
        use theme_code::ThemeCodeError;
        assert!(ThemeCodeError::NewerVersion(2).message().contains("newer"));
        assert!(ThemeCodeError::Damaged.message().contains("Copy it again"));
    }
}
