//! Automatic accent colour (brief §2): picked from the wallpaper once, when the
//! wallpaper is set, in the style of Material You, then adjusted until text on
//! it passes the 4.5:1 contrast check.
//!
//! Steps, after Material's quantise-and-score pipeline, simplified:
//! 1. shrink the picture to at most 128 × 128 and drop transparent pixels;
//! 2. group the pixels into a 15-bit colour histogram;
//! 3. cluster the histogram with weighted k-means in CIELAB (k ≤ 16);
//! 4. score each cluster like Material's `Score`: how much of the picture
//!    has a nearby hue (±15°), plus a bonus for colourful clusters; clusters
//!    that are nearly grey or under 1 % of the picture are skipped;
//! 5. keep the winner's hue and colourfulness, set its lightness for the
//!    skin's background (light accent on a dark background and the reverse),
//!    pull it into sRGB, and choose `onAccent` text; adjust until 4.5:1.

use std::io::Cursor;

use image::{DynamicImage, ImageReader, Limits};

use crate::skin::{AccentMode, HexColor, SkinV1};

/// Text on the accent colour needs this contrast (WCAG AA).
pub const ON_ACCENT_CONTRAST: f64 = 4.5;

const CUTOFF_CHROMA: f64 = 5.0;
const CUTOFF_PROPORTION: f64 = 0.01;
const TARGET_CHROMA: f64 = 48.0;
const MAX_CLUSTERS: usize = 16;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AccentPair {
    pub accent: HexColor,
    pub on_accent: HexColor,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AccentError {
    NotAnImage,
}

impl AccentError {
    pub fn message(&self) -> String {
        match self {
            AccentError::NotAnImage => "The picture cannot be read, so the color was not changed.".into(),
        }
    }
}

/// Picks an accent from a wallpaper. `Ok(None)` means the picture has no
/// colour worth using (black and white, or grey): keep the current accent.
pub fn accent_from_image(image: &[u8], background: &HexColor) -> Result<Option<AccentPair>, AccentError> {
    Ok(accent_from_picture(&decode_picture(image)?, background))
}

/// Decodes a picture file's bytes, within limits (8192 px a side, 256 MB).
pub fn decode_picture(image: &[u8]) -> Result<DynamicImage, AccentError> {
    let mut reader = ImageReader::new(Cursor::new(image)).with_guessed_format().map_err(|_| AccentError::NotAnImage)?;
    let mut limits = Limits::default();
    limits.max_image_width = Some(8_192);
    limits.max_image_height = Some(8_192);
    limits.max_alloc = Some(256 << 20);
    reader.limits(limits);
    reader.decode().map_err(|_| AccentError::NotAnImage)
}

/// [`accent_from_image`] for a picture already decoded.
pub fn accent_from_picture(picture: &DynamicImage, background: &HexColor) -> Option<AccentPair> {
    let picture = picture.thumbnail(128, 128).to_rgba8();
    let pixels: Vec<[u8; 3]> = picture.pixels().filter(|p| p[3] >= 128).map(|p| [p[0], p[1], p[2]]).collect();
    source_colour(&pixels).map(|lab| accent_pair_from(lab, background))
}

/// Sets the skin's accent from the wallpaper if the skin asks for it
/// (`wallpaper.accent: auto`). Returns whether anything changed.
pub fn apply_auto_accent(skin: &mut SkinV1, image: &[u8]) -> Result<bool, AccentError> {
    if skin.wallpaper.accent != AccentMode::Auto {
        return Ok(false);
    }
    match accent_from_image(image, &skin.colors.background)? {
        Some(pair) => {
            skin.colors.accent = pair.accent;
            skin.colors.on_accent = pair.on_accent;
            Ok(true)
        }
        None => Ok(false),
    }
}

/// The most suitable source colour of a set of pixels, in CIELAB.
pub fn source_colour(pixels: &[[u8; 3]]) -> Option<Lab> {
    // 15-bit histogram with the mean colour of each bin.
    let mut bins: std::collections::HashMap<u16, (u64, [u64; 3])> = std::collections::HashMap::new();
    for &[r, g, b] in pixels {
        let key = (u16::from(r >> 3) << 10) | (u16::from(g >> 3) << 5) | u16::from(b >> 3);
        let e = bins.entry(key).or_insert((0, [0; 3]));
        e.0 += 1;
        e.1[0] += u64::from(r);
        e.1[1] += u64::from(g);
        e.1[2] += u64::from(b);
    }
    let mut points: Vec<(Lab, f64)> = bins
        .values()
        .map(|&(n, sum)| {
            let mean = |i: usize| (sum[i] / n) as u8;
            (Lab::from_rgb([mean(0), mean(1), mean(2)]), n as f64)
        })
        .collect();
    if points.is_empty() {
        return None;
    }
    // Deterministic order, so the same picture always gives the same accent.
    points.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.l.total_cmp(&b.0.l)));
    let total: f64 = points.iter().map(|p| p.1).sum();

    let clusters = kmeans(&points, MAX_CLUSTERS.min(points.len()));
    let with_share: Vec<(Lab, f64)> = clusters.into_iter().map(|(c, w)| (c, w / total)).collect();

    let mut best: Option<(f64, Lab)> = None;
    for (lab, share) in &with_share {
        let (chroma, hue) = lab.chroma_hue();
        if chroma < CUTOFF_CHROMA {
            continue;
        }
        let excited: f64 = with_share
            .iter()
            .filter(|(other, _)| {
                other.chroma_hue().0 >= CUTOFF_CHROMA && hue_distance(hue, other.chroma_hue().1) <= 15.0
            })
            .map(|(_, s)| s)
            .sum();
        if excited < CUTOFF_PROPORTION || *share < CUTOFF_PROPORTION {
            continue;
        }
        let weight = if chroma < TARGET_CHROMA { 0.1 } else { 0.3 };
        let score = excited * 100.0 * 0.7 + (chroma - TARGET_CHROMA) * weight;
        if best.is_none_or(|(s, _)| score > s) {
            best = Some((score, *lab));
        }
    }
    best.map(|(_, lab)| lab)
}

fn kmeans(points: &[(Lab, f64)], k: usize) -> Vec<(Lab, f64)> {
    let mut centres: Vec<Lab> = Vec::with_capacity(k);
    // Seeds: the heaviest bins that are not too close to an earlier seed.
    for (p, _) in points {
        if centres.len() == k {
            break;
        }
        if centres.iter().all(|c| c.distance2(p) > 100.0) {
            centres.push(*p);
        }
    }
    let mut weights = vec![0.0; centres.len()];
    for _ in 0..12 {
        let mut sums = vec![(0.0, 0.0, 0.0, 0.0); centres.len()];
        for (p, w) in points {
            let nearest = (0..centres.len())
                .min_by(|&a, &b| centres[a].distance2(p).total_cmp(&centres[b].distance2(p)))
                .unwrap_or(0);
            let s = &mut sums[nearest];
            s.0 += p.l * w;
            s.1 += p.a * w;
            s.2 += p.b * w;
            s.3 += w;
        }
        for (i, s) in sums.iter().enumerate() {
            if s.3 > 0.0 {
                centres[i] = Lab { l: s.0 / s.3, a: s.1 / s.3, b: s.2 / s.3 };
            }
            weights[i] = s.3;
        }
    }
    centres.into_iter().zip(weights).filter(|(_, w)| *w > 0.0).collect()
}

fn hue_distance(a: f64, b: f64) -> f64 {
    let d = (a - b).abs() % 360.0;
    d.min(360.0 - d)
}

/// The accent and its text colour for a source colour, on `background`.
pub fn accent_pair_from(source: Lab, background: &HexColor) -> AccentPair {
    let (chroma, hue) = source.chroma_hue();
    let dark_background = background.luminance() < 0.18;
    // Material's tonal-spot scheme: primary at tone 80 on dark, 40 on light,
    // with enough chroma to read as a colour but not shout.
    let lightness = if dark_background { 80.0 } else { 40.0 };
    let chroma = chroma.clamp(24.0, 56.0);
    let mut accent = Lab::from_lch(lightness, chroma, hue).into_gamut();
    // Text on the accent: a deep shade of the same hue on a light accent, a
    // near-white on a dark one.
    let on_accent = if dark_background {
        Lab::from_lch(12.0, (chroma / 4.0).min(10.0), hue).into_gamut()
    } else {
        Lab::from_lch(99.0, 2.0, hue).into_gamut()
    };
    let on_hex_first = on_accent.to_hex();
    // Move the accent away from its text until they pass (at most 60 steps).
    let step = if dark_background { 1.0 } else { -1.0 };
    let mut l = lightness;
    for _ in 0..60 {
        if accent.to_hex().contrast(&on_hex_first) >= ON_ACCENT_CONTRAST {
            break;
        }
        l = (l + step).clamp(0.0, 100.0);
        accent = Lab::from_lch(l, chroma, hue).into_gamut();
    }
    let accent_hex = accent.to_hex();
    let mut on_hex = on_hex_first;
    // Last resort: black or white always reaches 4.5:1 against something.
    if accent_hex.contrast(&on_hex) < ON_ACCENT_CONTRAST {
        let black = HexColor::parse("#000000").expect("literal color");
        let white = HexColor::parse("#ffffff").expect("literal color");
        on_hex = if accent_hex.contrast(&black) >= accent_hex.contrast(&white) { black } else { white };
    }
    AccentPair { accent: accent_hex, on_accent: on_hex }
}

/// A CIELAB colour (D65).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lab {
    pub l: f64,
    pub a: f64,
    pub b: f64,
}

const WHITE: [f64; 3] = [0.950_47, 1.0, 1.088_83];

fn to_linear(c: u8) -> f64 {
    let c = f64::from(c) / 255.0;
    if c <= 0.040_45 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
}

fn from_linear(c: f64) -> f64 {
    let c = c.clamp(0.0, 1.0);
    if c <= 0.003_130_8 { c * 12.92 } else { 1.055 * c.powf(1.0 / 2.4) - 0.055 }
}

impl Lab {
    pub fn from_rgb([r, g, b]: [u8; 3]) -> Lab {
        let (r, g, b) = (to_linear(r), to_linear(g), to_linear(b));
        let x = 0.412_456_4 * r + 0.357_576_1 * g + 0.180_437_5 * b;
        let y = 0.212_672_9 * r + 0.715_152_2 * g + 0.072_175_0 * b;
        let z = 0.019_333_9 * r + 0.119_192_0 * g + 0.950_304_1 * b;
        let f = |t: f64| if t > 0.008_856 { t.cbrt() } else { 7.787 * t + 16.0 / 116.0 };
        let (fx, fy, fz) = (f(x / WHITE[0]), f(y / WHITE[1]), f(z / WHITE[2]));
        Lab { l: 116.0 * fy - 16.0, a: 500.0 * (fx - fy), b: 200.0 * (fy - fz) }
    }

    pub fn from_lch(l: f64, c: f64, h: f64) -> Lab {
        let rad = h.to_radians();
        Lab { l, a: c * rad.cos(), b: c * rad.sin() }
    }

    /// Chroma and hue angle in degrees (0–360).
    pub fn chroma_hue(&self) -> (f64, f64) {
        (self.a.hypot(self.b), self.b.atan2(self.a).to_degrees().rem_euclid(360.0))
    }

    fn distance2(&self, o: &Lab) -> f64 {
        (self.l - o.l).powi(2) + (self.a - o.a).powi(2) + (self.b - o.b).powi(2)
    }

    fn linear_rgb(&self) -> [f64; 3] {
        let fy = (self.l + 16.0) / 116.0;
        let fx = fy + self.a / 500.0;
        let fz = fy - self.b / 200.0;
        let inv = |f: f64| {
            let f3 = f * f * f;
            if f3 > 0.008_856 { f3 } else { (f - 16.0 / 116.0) / 7.787 }
        };
        let (x, y, z) = (inv(fx) * WHITE[0], inv(fy) * WHITE[1], inv(fz) * WHITE[2]);
        [
            3.240_454_2 * x - 1.537_138_5 * y - 0.498_531_4 * z,
            -0.969_266_0 * x + 1.876_010_8 * y + 0.041_556_0 * z,
            0.055_643_4 * x - 0.204_025_9 * y + 1.057_225_2 * z,
        ]
    }

    fn in_gamut(&self) -> bool {
        self.linear_rgb().iter().all(|c| (-0.000_5..=1.000_5).contains(c))
    }

    /// Lowers chroma (keeping hue and lightness) until the colour fits sRGB.
    pub fn into_gamut(self) -> Lab {
        if self.in_gamut() {
            return self;
        }
        let (chroma, hue) = self.chroma_hue();
        let (mut lo, mut hi) = (0.0, chroma);
        for _ in 0..24 {
            let mid = (lo + hi) / 2.0;
            if Lab::from_lch(self.l, mid, hue).in_gamut() { lo = mid } else { hi = mid }
        }
        Lab::from_lch(self.l, lo, hue)
    }

    pub fn to_hex(&self) -> HexColor {
        let [r, g, b] = self.linear_rgb().map(|c| (from_linear(c) * 255.0).round() as u8);
        HexColor::parse(&format!("#{r:02x}{g:02x}{b:02x}")).expect("formatted color")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{ImageFormat, Rgb, RgbImage};

    fn hex(s: &str) -> HexColor {
        HexColor::parse(s).unwrap()
    }

    fn encode(img: &RgbImage) -> Vec<u8> {
        let mut out = Cursor::new(Vec::new());
        img.write_to(&mut out, ImageFormat::Png).unwrap();
        out.into_inner()
    }

    /// Mostly dark blue sky with a small orange sun.
    fn sunset() -> Vec<u8> {
        let img = RgbImage::from_fn(200, 120, |x, y| {
            let dx = f64::from(x) - 150.0;
            let dy = f64::from(y) - 40.0;
            if dx.hypot(dy) < 22.0 { Rgb([245, 140, 40]) } else { Rgb([20, 40, 110]) }
        });
        encode(&img)
    }

    #[test]
    fn lab_round_trips() {
        for rgb in [[0, 0, 0], [255, 255, 255], [255, 0, 0], [12, 200, 90], [233, 184, 114]] {
            let back = Lab::from_rgb(rgb).to_hex();
            assert_eq!(back.rgb(), (rgb[0], rgb[1], rgb[2]), "{rgb:?}");
        }
    }

    #[test]
    fn picks_the_dominant_colourful_hue() {
        let pair = accent_from_image(&sunset(), &hex("#171b38")).unwrap().unwrap();
        let (_, hue) = Lab::from_rgb({
            let (r, g, b) = pair.accent.rgb();
            [r, g, b]
        })
        .chroma_hue();
        let (_, sky) = Lab::from_rgb([20, 40, 110]).chroma_hue();
        assert!(hue_distance(hue, sky) < 20.0, "accent {} hue {hue:.0}, sky {sky:.0}", pair.accent);
        assert!(pair.accent.contrast(&pair.on_accent) >= ON_ACCENT_CONTRAST);
        // Light accent on a dark background, as in the default skin.
        assert!(pair.accent.luminance() > 0.3, "{}", pair.accent);
    }

    #[test]
    fn same_picture_same_accent() {
        let a = accent_from_image(&sunset(), &hex("#171b38")).unwrap();
        let b = accent_from_image(&sunset(), &hex("#171b38")).unwrap();
        assert_eq!(a, b);
    }

    #[test]
    fn grey_pictures_keep_the_current_accent() {
        let grey = RgbImage::from_fn(64, 64, |x, _| {
            let v = (x * 4) as u8;
            Rgb([v, v, v])
        });
        assert_eq!(accent_from_image(&encode(&grey), &hex("#171b38")), Ok(None));
    }

    #[test]
    fn not_a_picture() {
        assert_eq!(accent_from_image(b"nope", &hex("#000000")), Err(AccentError::NotAnImage));
        assert!(AccentError::NotAnImage.message().contains("not changed"));
    }

    /// Every hue, every lightness, both kinds of background: always 4.5:1.
    #[test]
    fn contrast_always_passes() {
        for bg in ["#000000", "#171b38", "#808080", "#f4f1ea", "#ffffff"] {
            for h in (0..360).step_by(15) {
                for (l, c) in [(10.0, 30.0), (50.0, 80.0), (70.0, 120.0), (95.0, 10.0)] {
                    let pair = accent_pair_from(Lab::from_lch(l, c, f64::from(h)), &hex(bg));
                    let ratio = pair.accent.contrast(&pair.on_accent);
                    assert!(
                        ratio >= ON_ACCENT_CONTRAST,
                        "bg {bg} h {h}: {} on {} is {ratio:.2}",
                        pair.on_accent,
                        pair.accent
                    );
                }
            }
        }
    }

    #[test]
    fn only_auto_skins_change() {
        let mut skin = crate::theme::shells::safe_skin("living-room");
        skin.wallpaper.accent = AccentMode::Manual;
        let before = skin.clone();
        assert_eq!(apply_auto_accent(&mut skin, &sunset()), Ok(false));
        assert_eq!(skin, before);
        skin.wallpaper.accent = AccentMode::Auto;
        assert_eq!(apply_auto_accent(&mut skin, &sunset()), Ok(true));
        assert_ne!(skin.colors.accent, before.colors.accent);
        assert!(skin.contrast_warnings().iter().all(|w| !w.contains("highlight")), "{:?}", skin.contrast_warnings());
    }
}
