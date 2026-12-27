//! The person's pictures on screen: the daemon reads and shrinks them
//! (`files {action: picture}`) and names a file in Tenfoot's own cache; only
//! that folder is read here. Offline a drawn landscape stands in.

use std::path::Path;

use slint::{Image, Rgba8Pixel, SharedPixelBuffer};

use crate::screens::Shared;

/// The picture in a file, or None when there is none that can be drawn.
#[cfg(not(target_arch = "wasm32"))]
pub fn open(path: &Path) -> Option<Image> {
    Image::load_from_path(path).ok()
}

/// The picture in one of the page's files. Slint opens no files in a browser
/// and so remembers none: the last ones are kept here, each with a mark of the
/// content it was made from.
#[cfg(target_arch = "wasm32")]
pub fn open(path: &Path) -> Option<Image> {
    use std::collections::HashMap;
    use std::hash::{DefaultHasher, Hash, Hasher};
    use std::path::PathBuf;

    const KEPT: usize = 128;
    thread_local! {
        static OPENED: std::cell::RefCell<HashMap<PathBuf, (u64, Image)>> = std::cell::RefCell::default();
    }
    let bytes = launcher_core::host::read(path).ok()?;
    let mut hasher = DefaultHasher::new();
    bytes.hash(&mut hasher);
    let mark = hasher.finish();
    OPENED.with_borrow_mut(|opened| {
        if let Some((_, image)) = opened.get(path).filter(|(of, _)| *of == mark) {
            return Some(image.clone());
        }
        let format = path.extension().map(|e| e.to_string_lossy().to_ascii_lowercase());
        let image = Image::load_from_data(&bytes, format.as_deref()).ok()?;
        if opened.len() >= KEPT {
            opened.clear();
        }
        opened.insert(path.to_path_buf(), (mark, image.clone()));
        Some(image)
    })
}

/// The picture the daemon made ready for `path`.
pub fn load(shared: &Shared, path: &str, file: &str) -> Option<Image> {
    if shared.offline {
        return Some(sample(path));
    }
    let (folder, file) = (shared.paths.as_ref()?.pictures_cache_dir(), Path::new(file));
    if file.parent() != Some(folder.as_path()) {
        return None;
    }
    open(file)
}

/// A game's cover the daemon made ready; offline a drawn one.
pub fn load_cover(shared: &Shared, name: &str, file: &str) -> Option<Image> {
    if shared.offline {
        return Some(sample(name));
    }
    let (folder, file) = (shared.paths.as_ref()?.games_cache_dir(), Path::new(file));
    if file.parent() != Some(folder.as_path()) {
        return None;
    }
    open(file)
}

/// A picture's pixels made smaller: each of the `w` by `h` is the mean of
/// those it covers of the part at (`left`, `top`), `pw` by `ph` large.
fn shrunk(
    all: &SharedPixelBuffer<Rgba8Pixel>,
    (left, top, pw, ph): (u32, u32, u32, u32),
    (w, h): (u32, u32),
) -> SharedPixelBuffer<Rgba8Pixel> {
    let from = all.as_slice();
    let mut out = SharedPixelBuffer::<Rgba8Pixel>::new(w, h);
    let span = |i: u32, of: u32, n: u32| (i * of / n, ((i + 1) * of).div_ceil(n));
    for (i, p) in out.make_mut_slice().iter_mut().enumerate() {
        let i = i as u32;
        let ((x0, x1), (y0, y1)) = (span(i % w, pw, w), span(i / w, ph, h));
        // Clear pixels have no say in the colour: their own is often white.
        let (mut sum, mut alpha, mut n) = ([0_u32; 3], 0_u32, 0_u32);
        for y in y0..y1 {
            for x in x0..x1 {
                let p = from[((top + y) * all.width() + left + x) as usize];
                let a = u32::from(p.a);
                for (s, v) in sum.iter_mut().zip([p.r, p.g, p.b]) {
                    *s += u32::from(v) * a;
                }
                alpha += a;
                n += 1;
            }
        }
        let [r, g, b] = sum.map(|v| ((v + alpha / 2) / alpha.max(1)) as u8);
        let a = ((alpha + n / 2) / n.max(1)) as u8;
        *p = Rgba8Pixel { r, g, b, a };
    }
    out
}

/// The middle square of a picture, `side` pixels large; `None` for a drawn
/// one, which has no pixels to give.
pub fn square(picture: &Image, side: u32) -> Option<SharedPixelBuffer<Rgba8Pixel>> {
    let all = picture.to_rgba8()?;
    let (w, h) = (all.width(), all.height());
    let s = w.min(h);
    (s > 0).then(|| shrunk(&all, ((w - s) / 2, (h - s) / 2, s, s), (side, side)))
}

/// A picture at most `height` high: a list of many stays light.
pub fn small(picture: &Image, height: u32) -> Option<Image> {
    let all = picture.to_rgba8()?;
    let (w, h) = (all.width(), all.height());
    if h <= height {
        return Some(picture.clone());
    }
    Some(Image::from_rgba8(shrunk(&all, (0, 0, w, h), ((w * height / h).max(1), height))))
}

/// What `Pictures.sized` was asked for: the part of the picture, and the size.
type Part = (u32, u32, u32, u32, u32, u32);

/// The copies made last, the newest at the end.
const COPIES: usize = 160;

thread_local! {
    static SIZED: std::cell::RefCell<Vec<(Image, Part, Image)>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// The screens ask for their pictures at the size they draw them.
pub fn wire(ui: &crate::AppWindow) {
    use slint::ComponentHandle;
    ui.global::<crate::Pictures>().on_sized(|picture, x, y, w, h, to_w, to_h| {
        sized(&picture, [x, y, w, h, to_w, to_h].map(|v| u32::try_from(v).unwrap_or(0)))
    });
}

/// The part of `picture` at `x`, `y`, `w` by `h` (0: all of it), made
/// smaller to fit `to_w` by `to_h`; never larger than it is.
fn sized(picture: &Image, [x, y, w, h, to_w, to_h]: [u32; 6]) -> Image {
    let size = picture.size();
    let (x, y, w, h) = if w == 0 || h == 0 { (0, 0, size.width, size.height) } else { (x, y, w, h) };
    if w == 0 || h == 0 || to_w == 0 || to_h == 0 || x + w > size.width || y + h > size.height {
        return picture.clone();
    }
    let fit = (f64::from(to_w) / f64::from(w)).min(f64::from(to_h) / f64::from(h)).min(1.0);
    let to = |v: u32| ((f64::from(v) * fit).round() as u32).max(1);
    let part = (x, y, w, h, to(w), to(h));
    if part == (0, 0, size.width, size.height, size.width, size.height) {
        return picture.clone();
    }
    SIZED.with_borrow_mut(|copies| {
        if let Some(i) = copies.iter().position(|(of, p, _)| *p == part && of == picture) {
            let found = copies.remove(i);
            let copy = found.2.clone();
            copies.push(found);
            return copy;
        }
        // A drawing has no pixels of its own: it is drawn sharp at any size.
        let Some(all) = picture.to_rgba8() else { return picture.clone() };
        let copy = Image::from_rgba8(shrunk(&all, (x, y, w, h), (to(w), to(h))));
        if copies.len() >= COPIES {
            copies.remove(0);
        }
        copies.push((picture.clone(), part, copy.clone()));
        copy
    })
}

/// Sky, sun and hills, a little different for every name.
fn sample(name: &str) -> Image {
    const W: u32 = 960;
    const H: u32 = 640;
    let seed = name.bytes().fold(7_u32, |h, b| h.wrapping_mul(31).wrapping_add(u32::from(b)));
    let part = |shift: u32| (seed >> shift & 15) as f32 / 15.0;
    let mix = |a: [f32; 3], b: [f32; 3], t: f32| [0, 1, 2].map(|i| a[i] + (b[i] - a[i]) * t.clamp(0.0, 1.0));
    let (top, low) = ([38.0 + 60.0 * part(0), 92.0, 168.0], [250.0, 186.0 - 40.0 * part(4), 120.0 + 60.0 * part(8)]);
    let (sun_x, sun_y) = (0.2 + 0.6 * part(12), 0.34 + 0.2 * part(16));
    let mut pixels = SharedPixelBuffer::<Rgba8Pixel>::new(W, H);
    for (i, pixel) in pixels.make_mut_slice().iter_mut().enumerate() {
        let (x, y) = ((i as u32 % W) as f32 / W as f32, (i as u32 / W) as f32 / H as f32);
        let mut c = mix(top, low, y / 0.72);
        let sun = ((x - sun_x) * 1.5).hypot(y - sun_y);
        c = mix(c, [255.0, 244.0, 214.0], (0.085 - sun) * 90.0);
        for (n, ink) in [[74.0, 96.0, 128.0], [44.0, 70.0, 84.0], [20.0, 38.0, 44.0]].into_iter().enumerate() {
            let n = n as f32;
            let wave = (x * (5.0 + 2.0 * n) + 6.0 * part(20) + n * 2.0).sin() * 0.045 + (x * 13.0 + n).sin() * 0.014;
            if y > 0.62 + 0.12 * n + wave {
                c = ink;
            }
        }
        *pixel = Rgba8Pixel::new(c[0] as u8, c[1] as u8, c[2] as u8, 255);
    }
    Image::from_rgba8(pixels)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_tenfoots_own_cache_is_read() {
        let paths = launcher_core::config::ConfigPaths::new(Path::new("does-not-exist"));
        let shared = Shared { paths: Some(paths), ..Shared::default() };
        assert!(load(&shared, r"E:\a.jpg", r"E:\a.jpg").is_none());
        assert!(load(&Shared::default(), r"E:\a.jpg", r"E:\a.jpg").is_none(), "no config folder");
        let offline = Shared { offline: true, ..Shared::default() };
        assert!(load(&offline, r"E:\a.jpg", "").is_some());
    }
}

#[cfg(test)]
mod size_tests {
    use super::*;

    /// A white disc on clear white, 512 px.
    fn disc() -> Image {
        let mut all = SharedPixelBuffer::<Rgba8Pixel>::new(512, 512);
        for (i, p) in all.make_mut_slice().iter_mut().enumerate() {
            let (x, y) = ((i % 512) as f32 - 255.5, (i / 512) as f32 - 255.5);
            let inside = x.hypot(y) < 240.0;
            *p = if inside { Rgba8Pixel::new(200, 20, 20, 255) } else { Rgba8Pixel::new(255, 255, 255, 0) };
        }
        Image::from_rgba8(all)
    }

    #[test]
    fn a_smaller_picture_has_soft_edges_in_its_own_colour() {
        let small = sized(&disc(), [0, 0, 0, 0, 100, 100]).to_rgba8().expect("pixels");
        assert_eq!((small.width(), small.height()), (100, 100));
        let soft: Vec<_> = small.as_slice().iter().filter(|p| p.a > 0 && p.a < 255).collect();
        assert!(soft.len() > 150, "the edge is soft: {}", soft.len());
        assert!(soft.iter().all(|p| (p.r, p.g, p.b) == (200, 20, 20)), "no white from the clear pixels");
    }

    #[test]
    fn never_larger_and_only_once() {
        let disc = disc();
        assert_eq!(sized(&disc, [0, 0, 0, 0, 900, 900]).size().width, 512);
        assert_eq!(sized(&disc, [16, 16, 480, 480, 60, 60]).size().width, 60);
        let before = SIZED.with_borrow(Vec::len);
        sized(&disc, [16, 16, 480, 480, 60, 60]);
        assert_eq!(SIZED.with_borrow(Vec::len), before, "the second time it is the copy");
    }
}
