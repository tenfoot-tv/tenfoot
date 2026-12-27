//! Tile colours: the icon's dominant colour, the contrast-checked background
//! for `TileBackground::Auto`, and the monogram fallback (CONTRIBUTING.md rule 8:
//! labels at least 4.5:1).

use image::RgbaImage;

use crate::apps::TileBackground;
use crate::skin::HexColor;

/// The smallest label contrast on a tile (CONTRIBUTING.md rule 8).
pub const LABEL_CONTRAST: f64 = 4.5;
/// Label colours a tile may use: white, or near-black on light tiles.
pub const LIGHT_LABEL: &str = "#ffffff";
pub const DARK_LABEL: &str = "#111111";

/// Monogram tiles: deep colours that all pass with a white label.
const MONOGRAM_COLOURS: [&str; 8] =
    ["#1f4e8c", "#7a2e8e", "#922e1a", "#185a42", "#7a420d", "#3b3f9e", "#9c2950", "#285664"];

/// A tile's background and label colour, already contrast-checked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TileColors {
    pub background: HexColor,
    pub foreground: HexColor,
}

fn hex(r: u8, g: u8, b: u8) -> HexColor {
    HexColor::parse(&format!("#{r:02x}{g:02x}{b:02x}")).expect("six hex digits are a color")
}

fn constant(text: &str) -> HexColor {
    HexColor::parse(text).expect("built-in colors are valid")
}

/// The colour most of the icon is, ignoring clear pixels. Near-white and
/// near-black (outlines, backgrounds of logos) count only when the icon has
/// little else. `None` for a fully clear picture.
pub fn dominant_color(picture: &RgbaImage) -> Option<HexColor> {
    // 4 bits per channel: 4096 buckets, each holding a count and a colour sum.
    let mut buckets = vec![(0u32, [0u64; 3]); 4096];
    let step = ((picture.width() * picture.height()) / 65_536).max(1) as usize;
    for p in picture.pixels().step_by(step) {
        let [r, g, b, a] = p.0;
        if a < 128 {
            continue;
        }
        let i = (usize::from(r >> 4) << 8) | (usize::from(g >> 4) << 4) | usize::from(b >> 4);
        let bucket = &mut buckets[i];
        bucket.0 += 1;
        bucket.1[0] += u64::from(r);
        bucket.1[1] += u64::from(g);
        bucket.1[2] += u64::from(b);
    }
    let total: u32 = buckets.iter().map(|b| b.0).sum();
    if total == 0 {
        return None;
    }
    let colourful = |i: usize| {
        let (r, g, b) = ((i >> 8) as i32, ((i >> 4) & 15) as i32, (i & 15) as i32);
        let (hi, lo) = (r.max(g).max(b), r.min(g).min(b));
        let grey_extreme = hi - lo <= 1 && (hi <= 2 || lo >= 13);
        !grey_extreme
    };
    let colourful_total: u32 = buckets.iter().enumerate().filter(|(i, _)| colourful(*i)).map(|(_, b)| b.0).sum();
    // Logos on white: the logo's colour wins once it is a tenth of the icon.
    let prefer_colour = colourful_total * 10 >= total;
    let (_, (count, sum)) = buckets
        .iter()
        .enumerate()
        .filter(|(i, b)| b.0 > 0 && (!prefer_colour || colourful(*i)))
        .max_by_key(|(_, b)| b.0)?;
    let avg = |s: u64| (s / u64::from(*count)) as u8;
    Some(hex(avg(sum[0]), avg(sum[1]), avg(sum[2])))
}

fn mix(c: &HexColor, toward: u8, amount: f64) -> HexColor {
    let (r, g, b) = c.rgb();
    let m = |v: u8| (f64::from(v) + (f64::from(toward) - f64::from(v)) * amount).round() as u8;
    hex(m(r), m(g), m(b))
}

/// The tile colours for `base` (the icon's dominant colour): the label colour
/// with the better contrast, and the background darkened or lightened in small
/// steps until the label reaches 4.5:1. The hue stays recognisable.
pub fn tile_colors(base: &HexColor) -> TileColors {
    let light = constant(LIGHT_LABEL);
    let dark = constant(DARK_LABEL);
    let base = hex(base.rgb().0, base.rgb().1, base.rgb().2); // drops any alpha
    let use_light = base.contrast(&light) >= base.contrast(&dark);
    let (foreground, toward) = if use_light { (light, 0u8) } else { (dark, 255u8) };
    let mut background = base.clone();
    let mut step = 0;
    while background.contrast(&foreground) < LABEL_CONTRAST && step < 20 {
        step += 1;
        background = mix(&base, toward, f64::from(step) * 0.05);
    }
    TileColors { background, foreground }
}

/// The colours for a tile: the owner's colour as chosen (with the better label
/// colour), or the automatic one from the icon's dominant colour.
pub fn tile_colors_for(background: &TileBackground, dominant: Option<&HexColor>, fallback: &HexColor) -> TileColors {
    match background {
        TileBackground::Color { color } => {
            let light = constant(LIGHT_LABEL);
            let dark = constant(DARK_LABEL);
            let foreground = if color.contrast(&light) >= color.contrast(&dark) { light } else { dark };
            TileColors { background: hex(color.rgb().0, color.rgb().1, color.rgb().2), foreground }
        }
        TileBackground::Auto => tile_colors(dominant.unwrap_or(fallback)),
    }
}

/// True when the label passes on this background (the owner's colour check).
pub fn label_contrast_ok(colors: &TileColors) -> bool {
    colors.background.contrast(&colors.foreground) >= LABEL_CONTRAST
}

/// One or two capital letters for a monogram tile: "Roku Channel" -> "RC",
/// "YouTube" -> "Y", "bbc iplayer" -> "BI". Digits count as letters.
pub fn monogram_letters(name: &str) -> String {
    let words: Vec<&str> = name.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
    let first = |w: &str| w.chars().next().map(|c| c.to_uppercase().collect::<String>()).unwrap_or_default();
    match words.as_slice() {
        [] => "?".into(),
        [one] => first(one),
        [a, b, ..] => first(a) + &first(b),
    }
}

/// A monogram tile's colour, the same every time for the same app ID.
pub fn monogram_color(id: &str) -> HexColor {
    let hash = id.bytes().fold(0x811c_9dc5u32, |h, b| (h ^ u32::from(b)).wrapping_mul(0x0100_0193));
    constant(MONOGRAM_COLOURS[(hash as usize) % MONOGRAM_COLOURS.len()])
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;

    fn c(text: &str) -> HexColor {
        HexColor::parse(text).unwrap()
    }

    #[test]
    fn dominant_ignores_clear_pixels_and_white_background() {
        // A red logo (20 %) on a white square with a clear border.
        let pic = RgbaImage::from_fn(100, 100, |x, y| {
            if x < 10 || y < 10 {
                Rgba([0, 0, 0, 0])
            } else if x < 50 && y < 55 {
                Rgba([200, 20, 30, 255])
            } else {
                Rgba([255, 255, 255, 255])
            }
        });
        let d = dominant_color(&pic).unwrap();
        let (r, g, b) = d.rgb();
        assert!(r > 180 && g < 40 && b < 50, "{d}");

        // An icon that is all black and white stays black or white.
        let mono = RgbaImage::from_fn(10, 10, |x, _| if x < 7 { Rgba([0, 0, 0, 255]) } else { Rgba([255; 4]) });
        assert_eq!(dominant_color(&mono).unwrap(), c("#000000"));
        assert_eq!(dominant_color(&RgbaImage::new(5, 5)), None);
    }

    #[test]
    fn tile_colours_always_pass_the_label_check() {
        // Every grey and a spread of hues, including the awkward mid-tones.
        let mut samples = vec![];
        for v in (0..=255).step_by(15) {
            samples.push(hex(v, v, v));
            samples.push(hex(v, 255 - v, 128));
            samples.push(hex(255, v, 0));
            samples.push(hex(0, v, 255));
        }
        for base in samples {
            let t = tile_colors(&base);
            assert!(label_contrast_ok(&t), "{base} -> {} on {}", t.foreground, t.background);
        }
    }

    #[test]
    fn tile_colours_keep_dark_and_light_tiles_as_they_are() {
        let navy = c("#1d1838");
        assert_eq!(tile_colors(&navy).background, navy);
        assert_eq!(tile_colors(&navy).foreground, c(LIGHT_LABEL));
        let pale = c("#f6e7b4");
        assert_eq!(tile_colors(&pale).background, pale);
        assert_eq!(tile_colors(&pale).foreground, c(DARK_LABEL));
        // A mid orange is adjusted, but stays orange-ish.
        let t = tile_colors(&c("#ff8800"));
        let (r, g, b) = t.background.rgb();
        assert!(r > g && g > b, "{}", t.background);
    }

    #[test]
    fn owner_colour_is_kept_and_checked() {
        let fallback = c("#222222");
        let mid = TileBackground::Color { color: c("#777777") };
        let t = tile_colors_for(&mid, None, &fallback);
        assert_eq!(t.background, c("#777777"));
        assert!(!label_contrast_ok(&t), "a mid grey fails and the UI warns");
        let auto = tile_colors_for(&TileBackground::Auto, Some(&c("#808080")), &fallback);
        assert!(label_contrast_ok(&auto));
        assert_eq!(tile_colors_for(&TileBackground::Auto, None, &fallback).background, fallback);
    }

    #[test]
    fn monograms() {
        assert_eq!(monogram_letters("Roku Channel"), "RC");
        assert_eq!(monogram_letters("YouTube"), "Y");
        assert_eq!(monogram_letters("  bbc iplayer radio "), "BI");
        assert_eq!(monogram_letters("ärzte-tv"), "ÄT");
        assert_eq!(monogram_letters("--"), "?");
        assert_eq!(monogram_color("youtube"), monogram_color("youtube"));
        for colour in MONOGRAM_COLOURS {
            assert!(c(colour).contrast(&c(LIGHT_LABEL)) >= 7.0, "{colour}");
        }
    }
}
