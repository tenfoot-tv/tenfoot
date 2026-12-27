//! Pictures in a theme's colour (the owner, 15 December 2026): an app's icon
//! as light and dark tones of one colour on a dark plate of it, and a blue
//! backdrop turned to another colour. The colour is the theme's accent, so a
//! colour set or a colour the person mixed changes them too.

use image::{Rgba, RgbaImage, imageops};

use super::ICON_SIZE;

/// The hue the tones were chosen at (the classic blue).
const BLUE: f32 = 208.0;
/// An accent at least this strong gives full tones; a paler one (silver)
/// gives paler tones.
const FULL: f32 = 0.45;

/// The tones of one accent.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tones {
    hue: f32,
    strength: f32,
}

impl Tones {
    pub fn of([r, g, b]: [u8; 3]) -> Tones {
        let [hue, saturation, _] = hsv([r, g, b].map(|c| f32::from(c) / 255.0));
        Tones { hue, strength: (saturation / FULL).min(1.0) }
    }

    /// The original's blue: a blue picture needs no change.
    pub fn is_blue(&self) -> bool {
        (195.0..=222.0).contains(&self.hue) && self.strength > 0.8
    }

    /// The dark colour behind an icon.
    pub fn plate(&self) -> [u8; 3] {
        self.tone(0.92, 0.25).map(byte)
    }

    /// A tone as dark as the same one in blue, so text and glyphs keep their
    /// contrast in every colour.
    fn tone(&self, saturation: f32, value: f32) -> [f32; 3] {
        let tone = rgb([self.hue, saturation * self.strength, value]);
        dimmed(tone, luminance(rgb([BLUE, saturation, value])))
    }
}

/// An icon in the tones: its dark parts in the middle tone, its light parts
/// in the lightest, on the plate. A picture with its own background becomes
/// the plate itself, whichever of the two was light.
pub fn icon(picture: &RgbaImage, tones: &Tones) -> RgbaImage {
    let mut bins = [0u64; 256];
    let light = |p: &Rgba<u8>| (luma(p) * 255.0) as usize;
    picture.pixels().filter(|p| p.0[3] > 127).for_each(|p| bins[light(p)] += 1);
    let solid: u64 = bins.iter().sum();
    let share = |part: f32| {
        let at = (solid as f32 * part) as u64;
        let mut seen = 0;
        bins.iter()
            .position(|n| {
                seen += n;
                seen > at
            })
            .unwrap_or(255) as f32
            / 255.0
    };
    let (low, high) = (share(0.02), share(0.98));
    let place = |l: f32| ((l - low) / (high - low).max(0.05)).clamp(0.0, 1.0);
    // Opaque to its edges: the icon brings its own background.
    let full = solid as f32 > 0.97 * (picture.width() * picture.height()) as f32;
    let flip = full && place(share(0.5)) > 0.7;
    let plate = tones.plate();
    let dark = if full { plate.map(|c| f32::from(c) / 255.0) } else { tones.tone(0.88, 0.6) };
    let bright = tones.tone(0.26, 1.0);
    let mut drawn = picture.clone();
    for p in drawn.pixels_mut() {
        let l = place(luma(p));
        let l = if flip { 1.0 - l } else { l };
        let [r, g, b] = [0, 1, 2].map(|i| byte(dark[i] + (bright[i] - dark[i]) * l));
        *p = Rgba([r, g, b, p.0[3]]);
    }
    let [r, g, b] = plate;
    let mut out = RgbaImage::from_pixel(ICON_SIZE, ICON_SIZE, Rgba([r, g, b, 255]));
    // A glyph takes the same room whatever empty border it was saved with.
    let (glyph, side) = if full { (drawn, ICON_SIZE) } else { (seen_part(&drawn), ICON_SIZE * 13 / 20) };
    let scale = side as f32 / glyph.width().max(glyph.height()).max(1) as f32;
    let size = |n: u32| ((n as f32 * scale).round() as u32).clamp(1, side);
    let fitted = imageops::resize(&glyph, size(glyph.width()), size(glyph.height()), imageops::FilterType::CatmullRom);
    let middle = |n: u32| i64::from((ICON_SIZE - n) / 2);
    imageops::overlay(&mut out, &fitted, middle(fitted.width()), middle(fitted.height()));
    out
}

/// A blue picture in the tones' colour, every part as dark as it was.
pub fn turned(picture: &RgbaImage, tones: &Tones) -> RgbaImage {
    let mut out = picture.clone();
    for p in out.pixels_mut() {
        let was = [p.0[0], p.0[1], p.0[2]].map(|c| f32::from(c) / 255.0);
        let [hue, saturation, value] = hsv(was);
        let now = rgb([(hue - BLUE + tones.hue).rem_euclid(360.0), saturation * tones.strength, value]);
        let [r, g, b] = dimmed(now, luminance(was)).map(byte);
        *p = Rgba([r, g, b, p.0[3]]);
    }
    out
}

/// The part of the picture that is not empty.
fn seen_part(picture: &RgbaImage) -> RgbaImage {
    let (mut x0, mut y0, mut x1, mut y1) = (u32::MAX, u32::MAX, 0, 0);
    for (x, y, _) in picture.enumerate_pixels().filter(|(_, _, p)| p.0[3] > 15) {
        (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x), y1.max(y));
    }
    if x0 == u32::MAX {
        return picture.clone();
    }
    imageops::crop_imm(picture, x0, y0, x1 - x0 + 1, y1 - y0 + 1).to_image()
}

fn byte(c: f32) -> u8 {
    (c.clamp(0.0, 1.0) * 255.0).round() as u8
}

fn luma(p: &Rgba<u8>) -> f32 {
    (0.2126 * f32::from(p.0[0]) + 0.7152 * f32::from(p.0[1]) + 0.0722 * f32::from(p.0[2])) / 255.0
}

/// Relative luminance, near enough (a plain 2.2 curve).
fn luminance(c: [f32; 3]) -> f32 {
    0.2126 * c[0].powf(2.2) + 0.7152 * c[1].powf(2.2) + 0.0722 * c[2].powf(2.2)
}

/// The colour made darker until it is no lighter than `most`.
fn dimmed(c: [f32; 3], most: f32) -> [f32; 3] {
    let has = luminance(c);
    if has <= most { c } else { c.map(|v| v * (most / has).powf(1.0 / 2.2)) }
}

fn hsv([r, g, b]: [f32; 3]) -> [f32; 3] {
    let most = r.max(g).max(b);
    let range = most - r.min(g).min(b);
    if range <= f32::EPSILON {
        return [0.0, 0.0, most];
    }
    let sixth = if most == r {
        ((g - b) / range).rem_euclid(6.0)
    } else if most == g {
        (b - r) / range + 2.0
    } else {
        (r - g) / range + 4.0
    };
    [sixth * 60.0, range / most, most]
}

fn rgb([hue, saturation, value]: [f32; 3]) -> [f32; 3] {
    [5.0, 3.0, 1.0].map(|n: f32| {
        let k = (n + hue / 60.0).rem_euclid(6.0);
        value - value * saturation * k.min(4.0 - k).clamp(0.0, 1.0)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const ACCENTS: [[u8; 3]; 6] =
        [[0x72, 0xbc, 0xff], [0xe8, 0xee, 0xf6], [0x5f, 0xe0, 0xa0], [0xff, 0x7a, 0x7a], [0xff, 0xc2, 0x66], [0, 0, 0]];

    #[test]
    fn colours_go_there_and_back() {
        for c in [[0.1, 0.5, 0.9], [0.9, 0.2, 0.1], [0.3, 0.8, 0.2], [0.5, 0.5, 0.5]] {
            for (a, b) in c.iter().zip(rgb(hsv(c))) {
                assert!((a - b).abs() < 1e-4, "{c:?}");
            }
        }
    }

    #[test]
    fn an_icon_stands_out_from_its_plate_in_every_colour() {
        // A light glyph on nothing, a dark one, and one on its own white.
        let glyph = |ink: [u8; 3], ground: [u8; 4]| {
            RgbaImage::from_fn(64, 64, |x, y| {
                let inside = (16..48).contains(&x) && (24..40).contains(&y);
                // Half of the glyph in its own colour, half white.
                if !inside {
                    Rgba(ground)
                } else if x < 32 {
                    Rgba([ink[0], ink[1], ink[2], 255])
                } else {
                    Rgba([240, 240, 240, 255])
                }
            })
        };
        for accent in ACCENTS {
            let tones = Tones::of(accent);
            let plate = tones.plate();
            for picture in [glyph([255, 0, 0], [0; 4]), glyph([10, 10, 10], [0; 4]), glyph([200, 0, 0], [255; 4])] {
                let drawn = icon(&picture, &tones);
                assert_eq!(drawn.dimensions(), (ICON_SIZE, ICON_SIZE));
                assert_eq!(drawn.get_pixel(2, 2).0, [plate[0], plate[1], plate[2], 255], "{accent:?}: the plate");
                let l = |p: [u8; 3]| luminance(p.map(|c| f32::from(c) / 255.0)) + 0.05;
                let best = drawn.pixels().map(|p| l([p.0[0], p.0[1], p.0[2]])).fold(0.0, f32::max);
                assert!(best / l(plate) > 4.5, "{accent:?}: {}", best / l(plate));
            }
        }
    }

    #[test]
    fn a_turned_picture_is_never_lighter() {
        let blue = RgbaImage::from_fn(32, 8, |x, y| Rgba([0, (x * 5) as u8, (x * 7 + y) as u8, 255]));
        for accent in ACCENTS {
            for (a, b) in blue.pixels().zip(turned(&blue, &Tones::of(accent)).pixels()) {
                let l = |p: &Rgba<u8>| luminance([p.0[0], p.0[1], p.0[2]].map(|c| f32::from(c) / 255.0));
                assert!(l(b) <= l(a) + 0.01, "{accent:?}: {a:?} {b:?}");
            }
        }
        assert!(Tones::of(ACCENTS[0]).is_blue());
        assert!(ACCENTS[1..].iter().all(|a| !Tones::of(*a).is_blue()));
    }

    proptest::proptest! {
        /// Any colour the person picks for themed icons (owner, 20 December
        /// 2026) keeps every icon readable on its plate (CONTRIBUTING.md rule 8):
        /// the light drawing reaches the text floor, 7 to 1 (it is 11 or more
        /// for every hue). The middle tone, for an icon's darker details, only
        /// stays apart from the plate (1.4 at worst, in violet; 2.3 in the
        /// classic blue), as it always has on Blue Bar.
        #[test]
        fn any_icon_colour_keeps_icons_readable(r in 0u8..=255, g in 0u8..=255, b in 0u8..=255) {
            let tones = Tones::of([r, g, b]);
            let plate = tones.plate();
            let l = |p: [u8; 3]| luminance(p.map(|c| f32::from(c) / 255.0)) + 0.05;
            let bright = tones.tone(0.26, 1.0).map(byte);
            proptest::prop_assert!(l(bright) / l(plate) > 7.0, "{:?}: {}", [r, g, b], l(bright) / l(plate));
            let middle = tones.tone(0.88, 0.6).map(byte);
            proptest::prop_assert!(l(middle) / l(plate) > 1.4, "{:?}: {}", [r, g, b], l(middle) / l(plate));
            proptest::prop_assert_eq!(tones, Tones::of([r, g, b]), "the same colour, the same tones (one cache entry)");
        }
    }

    #[test]
    fn empty_pictures_are_no_problem() {
        let tones = Tones::of(ACCENTS[0]);
        icon(&RgbaImage::new(8, 8), &tones);
        icon(&RgbaImage::new(0, 0), &tones);
    }
}
