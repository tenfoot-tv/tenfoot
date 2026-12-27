//! The "Tenfoot style sheet" (from spike 0.13): a small CSS subset, read with
//! the `cssparser` tokenizer, that a theme pack may carry as `pack.css`
//! instead of free-form `theme.css`. It styles named parts only, never layout:
//!
//! - selectors: `.tile`, `.tile:focus`, `.dock`, `.dock-title`, `.header`,
//!   `.clock`, `.weather-card`, `.chip`;
//! - properties: `color`, `background` (a colour, `linear-gradient(...)` or
//!   `url(<pack file>)`), `border-color`, `border-width`, `border-radius`,
//!   `font-family` (a bundled family), `font-size` (rem, at least 1.2),
//!   `font-weight`, `padding`, `gap`, `opacity` (0.6 to 1) and `box-shadow`
//!   (a prepared picture: `url(<pack file>)`, never a blur).
//!
//! Anything else refuses the whole sheet with one plain message per problem.
//! The focus ring is not a part: `outline` and every other ring property are
//! refused, and the ring is drawn by the core (ui/core/focus.slint).

use std::path::{Path, PathBuf};

use cssparser::{ParseError, Parser, Token};
use launcher_core::skin::HexColor;
use slint::Color;

use crate::PartStyle;
use crate::core::pictures::open as open_picture;
use crate::skin::FONTS;

const PARTS: [&str; 8] = ["tile", "tile:focus", "dock", "dock-title", "header", "clock", "weather-card", "chip"];
const MAX_BYTES: usize = 32 * 1024;

#[derive(Clone, Debug, PartialEq)]
enum Tok {
    Ident(String),
    Hash(String),
    Str(String),
    Url(String),
    Delim(char),
    Num(f32),
    Pct(f32),
    Dim(f32, String),
    Colon,
    Semi,
    Comma,
    Func(String, Vec<Tok>),
    Block(Vec<Tok>),
    Other(String),
}

fn tokens(p: &mut Parser<'_>) -> Vec<Tok> {
    let mut out = Vec::new();
    while let Ok(t) = p.next().cloned() {
        let tok = match t {
            Token::Ident(s) => Tok::Ident(s.to_string()),
            Token::Hash(s) | Token::IDHash(s) => Tok::Hash(s.to_string()),
            Token::QuotedString(s) => Tok::Str(s.to_string()),
            Token::UnquotedUrl(s) => Tok::Url(s.to_string()),
            Token::Delim(c) => Tok::Delim(c),
            Token::Number { value, .. } => Tok::Num(value),
            Token::Percentage { unit_value, .. } => Tok::Pct(unit_value * 100.0),
            Token::Dimension { value, unit, .. } => Tok::Dim(value, unit.to_ascii_lowercase()),
            Token::Colon => Tok::Colon,
            Token::Semicolon => Tok::Semi,
            Token::Comma => Tok::Comma,
            Token::Function(name) => {
                let inner = p.parse_nested_block(|p| Ok::<_, ParseError<()>>(tokens(p))).unwrap_or_default();
                Tok::Func(name.to_ascii_lowercase(), inner)
            }
            Token::CurlyBracketBlock => {
                Tok::Block(p.parse_nested_block(|p| Ok::<_, ParseError<()>>(tokens(p))).unwrap_or_default())
            }
            other => Tok::Other(format!("{other:?}")),
        };
        out.push(tok);
    }
    out
}

/// The parts a sheet styles, in the order of [`PARTS`].
#[derive(Clone, Default)]
pub struct Sheet {
    pub parts: [PartStyle; 8],
    pub warnings: Vec<String>,
}

impl Sheet {
    pub fn part(&self, name: &str) -> PartStyle {
        PARTS.iter().position(|p| *p == name).map(|i| self.parts[i].clone()).unwrap_or_default()
    }
}

fn colour(t: &Tok) -> Option<Color> {
    match t {
        Tok::Hash(h) => {
            let hex = HexColor::parse(&format!("#{h}"))?;
            let s = hex.as_str();
            let (r, g, b) = hex.rgb();
            let a = if s.len() == 9 { u8::from_str_radix(&s[7..9], 16).ok()? } else { 255 };
            Some(Color::from_argb_u8(a, r, g, b))
        }
        Tok::Ident(i) if i.eq_ignore_ascii_case("transparent") => Some(Color::from_argb_u8(0, 0, 0, 0)),
        _ => None,
    }
}

fn rem(t: &Tok) -> Option<f32> {
    match t {
        Tok::Dim(v, u) if u == "rem" && v.is_finite() && *v >= 0.0 && *v <= 40.0 => Some(*v),
        Tok::Num(v) if *v == 0.0 => Some(0.0),
        _ => None,
    }
}

/// A file inside the pack folder: a plain name, optionally under one folder.
fn pack_file(t: &Tok, pack: &Path) -> Result<PathBuf, String> {
    let name = match t {
        Tok::Url(u) => u.clone(),
        Tok::Func(f, inner) if f == "url" => match inner.as_slice() {
            [Tok::Str(s)] => s.clone(),
            _ => return Err("url() must name one file in quotes".into()),
        },
        _ => return Err("expected url(<file in the pack>)".into()),
    };
    let ok_part = |s: &str| {
        !s.is_empty()
            && s.len() <= 60
            && s.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"-_.".contains(&b))
    };
    let parts: Vec<&str> = name.split('/').collect();
    let image = [".png", ".jpg", ".jpeg", ".svg", ".webp"].iter().any(|e| name.ends_with(e));
    if parts.len() > 2 || !parts.iter().all(|p| ok_part(p)) || name.contains("..") || !image {
        return Err(format!("url({name}) must name a picture inside the pack (no web address, no \"..\")"));
    }
    let path = pack.join(&name);
    if !launcher_core::host::is_file(&path) {
        return Err(format!("url({name}): the pack has no such file"));
    }
    Ok(path)
}

/// `linear-gradient(<angle>deg | to <side>, <colour> [<pct>], ...)`, two or three stops.
fn gradient(part: &mut PartStyle, args: &[Tok]) -> Result<(), String> {
    let groups: Vec<&[Tok]> = args.split(|t| *t == Tok::Comma).collect();
    let (angle, stops) = match groups.first() {
        Some([Tok::Dim(v, u)]) if u == "deg" => (*v, &groups[1..]),
        Some([Tok::Ident(to), Tok::Ident(side)]) if to == "to" => {
            let a = match side.as_str() {
                "top" => 0.0,
                "right" => 90.0,
                "bottom" => 180.0,
                "left" => 270.0,
                _ => return Err(format!("linear-gradient: \"to {side}\" is not a direction")),
            };
            (a, &groups[1..])
        }
        _ => (180.0, &groups[..]),
    };
    if !(2..=3).contains(&stops.len()) {
        return Err("linear-gradient takes two or three colors".into());
    }
    let n = stops.len() as f32 - 1.0;
    let mut out = Vec::new();
    for (i, stop) in stops.iter().enumerate() {
        let c = stop.first().and_then(colour).ok_or("linear-gradient colors must be #rrggbb or #rrggbbaa")?;
        let pos = match stop.get(1) {
            Some(Tok::Pct(p)) => p / 100.0,
            None => i as f32 / n,
            _ => return Err("linear-gradient stops must be percentages".into()),
        };
        out.push((c, pos));
    }
    let last = out[out.len() - 1];
    out.resize(3, last);
    part.g_angle = angle;
    (part.g0, part.p0) = out[0];
    (part.g1, part.p1) = out[1];
    (part.g2, part.p2) = out[2];
    part.set_gradient = true;
    Ok(())
}

fn declaration(part: &mut PartStyle, sel: &str, name: &str, value: &[Tok], pack: &Path) -> Result<(), String> {
    let one = || if value.len() == 1 { Ok(&value[0]) } else { Err(format!("{name} takes one value")) };
    let length = || one().and_then(|v| rem(v).ok_or_else(|| format!("{name} must be in rem (for example 1.2rem)")));
    match name {
        "color" => {
            part.color = one().ok().and_then(colour).ok_or("color must be #rrggbb or #rrggbbaa")?;
            part.set_color = true;
        }
        "background" | "background-color" | "background-image" => match one()? {
            Tok::Func(f, args) if f == "linear-gradient" => gradient(part, args)?,
            t @ (Tok::Url(_) | Tok::Func(..)) => {
                let path = pack_file(t, pack)?;
                part.bg_image = open_picture(&path).ok_or_else(|| format!("{} cannot be read", path.display()))?;
                part.set_bg_image = true;
            }
            t => {
                part.bg = colour(t).ok_or("background must be a color, linear-gradient(...) or url(...)")?;
                part.set_bg = true;
            }
        },
        "border-color" => {
            part.border_color = one().ok().and_then(colour).ok_or("border-color must be a color")?;
            part.set_border_color = true;
        }
        "border-width" => {
            part.border_width = length()?.min(0.6);
            part.set_border_width = true;
        }
        "border-radius" => {
            part.radius = length()?;
            part.set_radius = true;
        }
        "font-family" => {
            let family = match value {
                [Tok::Str(s)] => s.clone(),
                idents => idents
                    .iter()
                    .map(|t| {
                        if let Tok::Ident(i) = t { Ok(i.as_str()) } else { Err("font-family must be one family name") }
                    })
                    .collect::<Result<Vec<_>, _>>()?
                    .join(" "),
            };
            let found = FONTS.iter().find(|f| f.eq_ignore_ascii_case(&family));
            part.font_family = found
                .ok_or_else(|| format!("\"{family}\" is not a bundled font ({})", FONTS.join(", ")))?
                .to_string()
                .into();
        }
        "font-size" => {
            let size = length()?;
            if size < 1.2 {
                return Err(format!("font-size {size}rem is too small to read from the sofa (at least 1.2rem)"));
            }
            part.font_size = size;
        }
        "font-weight" => {
            part.font_weight = match one()? {
                Tok::Num(n) if (100.0..=900.0).contains(n) => *n as i32,
                Tok::Ident(i) if i == "normal" => 450,
                Tok::Ident(i) if i == "bold" => 650,
                _ => return Err("font-weight must be 100 to 900, normal or bold".into()),
            };
        }
        "padding" => {
            part.padding = length()?;
            part.set_padding = true;
        }
        "gap" => {
            part.gap = length()?;
            part.set_gap = true;
        }
        "opacity" => {
            let v = match one()? {
                Tok::Num(n) => *n,
                Tok::Pct(p) => p / 100.0,
                _ => return Err("opacity must be a number".into()),
            };
            if !(0.6..=1.0).contains(&v) {
                return Err(format!("opacity {v} would fade text below its contrast (0.6 to 1 only)"));
            }
            part.opacity = v;
            part.set_opacity = true;
        }
        "box-shadow" => {
            let t = one().map_err(|_| {
                "box-shadow may only name a prepared picture: url(shadow.png); blurred shadows are not allowed"
                    .to_string()
            })?;
            let path = pack_file(t, pack)
                .map_err(|e| format!("box-shadow may only name a prepared picture: url(shadow.png) ({e})"))?;
            part.shadow = open_picture(&path).ok_or_else(|| format!("{} cannot be read", path.display()))?;
            part.set_shadow = true;
        }
        n if n.starts_with("outline") || n.starts_with("--focus") || n == "focus-ring" => {
            return Err(format!("{sel} {{ {n} }}: the focus ring is drawn by Tenfoot and cannot be changed"));
        }
        n => return Err(format!("{n} is not one of the properties a pack may set (layout stays with the shell)")),
    }
    Ok(())
}

fn selector(prelude: &[Tok]) -> Result<&'static str, String> {
    let text = match prelude {
        [Tok::Delim('.'), Tok::Ident(n)] => n.clone(),
        [Tok::Delim('.'), Tok::Ident(n), Tok::Colon, Tok::Ident(s)] => format!("{n}:{s}"),
        other => return Err(format!("\"{}\" is not a part name; use one of .{}", describe(other), PARTS.join(", ."))),
    };
    PARTS
        .iter()
        .copied()
        .find(|p| *p == text)
        .ok_or_else(|| format!(".{text} is not a part name; use one of .{}", PARTS.join(", .")))
}

fn describe(toks: &[Tok]) -> String {
    toks.iter()
        .map(|t| match t {
            Tok::Ident(s) => s.clone(),
            Tok::Delim(c) => c.to_string(),
            Tok::Colon => ":".into(),
            Tok::Hash(h) => format!("#{h}"),
            other => format!("{other:?}"),
        })
        .collect()
}

/// Reads a pack style sheet. `pack` is the folder its `url()`s point into.
/// Any problem refuses the whole sheet, with every problem listed.
pub fn parse(css: &str, pack: &Path) -> Result<Sheet, Vec<String>> {
    if css.len() > MAX_BYTES {
        return Err(vec![format!("the style sheet is larger than {} KB", MAX_BYTES / 1024)]);
    }
    let mut parser = Parser::new(css);
    let all = tokens(&mut parser);
    let mut sheet = Sheet::default();
    let mut problems = Vec::new();
    let mut prelude = Vec::new();
    for tok in all {
        let Tok::Block(body) = tok else {
            if let Tok::Other(o) = &tok
                && o.contains("AtKeyword")
            {
                problems.push("@-rules (such as @import or @media) are not allowed".into());
            }
            if tok == Tok::Semi {
                prelude.clear();
                continue;
            }
            prelude.push(tok);
            continue;
        };
        let sel = match selector(&prelude) {
            Ok(s) => s,
            Err(e) => {
                problems.push(e);
                prelude.clear();
                continue;
            }
        };
        prelude.clear();
        let index = PARTS.iter().position(|p| *p == sel).unwrap_or(0);
        for decl in body.split(|t| *t == Tok::Semi).filter(|d| !d.is_empty()) {
            let (Some(Tok::Ident(name)), Some(Tok::Colon)) = (decl.first(), decl.get(1)) else {
                problems.push(format!(".{sel}: \"{}\" is not a property", describe(decl)));
                continue;
            };
            let value = &decl[2..];
            if value
                .windows(2)
                .any(|w| matches!(w, [Tok::Delim('!'), Tok::Ident(i)] if i.eq_ignore_ascii_case("important")))
            {
                problems.push(format!(".{sel} {{ {name} }}: !important is not allowed"));
                continue;
            }
            let name = name.to_ascii_lowercase();
            if let Err(e) = declaration(&mut sheet.parts[index], sel, &name, value, pack) {
                problems.push(format!(".{sel}: {e}"));
            }
        }
    }
    if !prelude.is_empty() {
        problems.push(format!("\"{}\" is not a complete rule", describe(&prelude)));
    }
    // Text colour against a solid background on the same part: warn below 4.5:1.
    for (i, p) in sheet.parts.iter().enumerate() {
        if p.set_color && p.set_bg {
            let ratio = contrast(p.color, p.bg);
            if ratio < 4.5 {
                sheet.warnings.push(format!(".{}: text on its background is only {ratio:.1}:1", PARTS[i]));
            }
        }
    }
    if problems.is_empty() { Ok(sheet) } else { Err(problems) }
}

fn luminance(c: Color) -> f64 {
    let ch = |v: u8| {
        let v = f64::from(v) / 255.0;
        if v <= 0.040_45 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
    };
    0.2126 * ch(c.red()) + 0.7152 * ch(c.green()) + 0.0722 * ch(c.blue())
}

/// The WCAG contrast ratio of two opaque colours (1 to 21).
pub fn contrast(a: Color, b: Color) -> f64 {
    let (x, y) = (luminance(a), luminance(b));
    (x.max(y) + 0.05) / (x.min(y) + 0.05)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/data/packs/ocean")
    }

    #[test]
    fn reads_the_allowed_subset() {
        let css = r#"
            /* a comment */
            .tile { border-radius: 0.6rem; color: #ffffff; font-weight: bold }
            .tile:focus { background: #ffd23f; color: #1a1206 }
            .dock { background: linear-gradient(180deg, #0a2a3acc 0%, #06141ee6 100%); border-color: #7fd0ff55 }
            .dock-title { font-family: "Atkinson Hyperlegible Next"; font-size: 2.4rem }
            .chip { gap: 0.6rem; padding: 1rem }
            .header { opacity: 0.9 }
        "#;
        let sheet = parse(css, &dir()).expect("valid sheet");
        assert!(sheet.part("tile").set_radius);
        assert_eq!(sheet.part("tile:focus").color, Color::from_rgb_u8(0x1a, 0x12, 0x06));
        assert_eq!(sheet.part("dock-title").font_family.as_str(), "Atkinson Hyperlegible Next");
        assert!(sheet.warnings.is_empty(), "{:?}", sheet.warnings);
    }

    #[test]
    fn refuses_everything_else_with_a_reason() {
        let css = r#"
            .tile:focus { outline: none }
            .tile { outline-width: 0 }
            .tile { display: none }
            .tile { box-shadow: 0 0 20px black }
            .tile { font-size: 0.5rem }
            .tile { color: red !important }
            body { color: #ffffff }
            .tile > .name { color: #ffffff }
            .dock { background: url(https://example.com/x.png) }
            .dock { background: url(../secret.png) }
            .tile { font-family: Comic Sans }
            @import url(x.css);
        "#;
        let problems = parse(css, &dir()).err().expect("refused");
        let all = problems.join("\n");
        for needle in [
            "focus ring is drawn by Tenfoot",
            "display is not one of the properties",
            "box-shadow may only name a prepared picture",
            "too small to read",
            "!important",
            "\"body\" is not a part name",
            "is not a part name",
            "must name a picture inside the pack",
            "is not a bundled font",
            "@-rules",
        ] {
            assert!(all.contains(needle), "missing {needle:?} in:\n{all}");
        }
    }

    #[test]
    fn warns_on_low_contrast() {
        let sheet = parse(".tile { color: #777777; background: #888888 }", &dir()).expect("valid");
        assert_eq!(sheet.warnings.len(), 1);
    }
}
