//! WCAG 2.2 Focus Appearance, measured on the rendered pixels: the focused
//! item is drawn twice, focused and not (the core's focus left where it is,
//! only Slint's `Focus.focused` cleared), and the pixels around its edge are
//! compared. The indicator passes when the pixels that changed by at least
//! 3:1 cover at least a 2 px thick perimeter of the unfocused item.
//!
//! The band compared reaches 1.5 rem outside the item and 0.5 rem inside it,
//! so a ring, a rim, growth and an edge colour change all count, but the
//! item's own content shifting as it grows does not.

use slint::{ComponentHandle, Rgba8Pixel, SharedPixelBuffer};
use tenfoot_ui::app::AppRc;
use tenfoot_ui::core::navigation::Rect;
use tenfoot_ui::{Focus, Tokens};

/// WCAG 2.2 (2.4.13): the change has at least this contrast.
pub const MIN_CONTRAST: f64 = 3.0;
/// ... over at least the area of a perimeter this thick.
pub const MIN_PERIMETER: f32 = 2.0;
const BAND_OUT_REM: f32 = 1.5;
const BAND_IN_REM: f32 = 0.5;
/// A pixel counts as the ring's colour within this much per channel.
const RING_TOLERANCE: i32 = 6;

#[derive(Clone, Debug)]
pub struct Appearance {
    /// Pixels in the band that changed by at least 3:1.
    pub area: f32,
    /// A 2 px perimeter of the unfocused item.
    pub needed: f32,
    /// The ring colour's contrast with the unfocused pixels it replaced
    /// (its adjacent colours): the lowest and the median.
    pub ring_min: f64,
    pub ring_median: f64,
    /// The unfocused item's rectangle and its colour at the middle of its top edge.
    pub rect: Rect,
    pub face: [u8; 3],
}

impl Appearance {
    pub fn passes(&self) -> bool {
        self.area >= self.needed
    }

    /// The area as a multiple of what WCAG asks.
    pub fn ratio(&self) -> f32 {
        self.area / self.needed.max(1.0)
    }
}

fn channel(c: u8) -> f64 {
    let c = f64::from(c) / 255.0;
    if c <= 0.039_28 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
}

pub fn luminance(p: [u8; 3]) -> f64 {
    0.2126 * channel(p[0]) + 0.7152 * channel(p[1]) + 0.0722 * channel(p[2])
}

pub fn contrast(a: [u8; 3], b: [u8; 3]) -> f64 {
    let (x, y) = (luminance(a), luminance(b));
    (x.max(y) + 0.05) / (x.min(y) + 0.05)
}

fn rgb(p: &Rgba8Pixel) -> [u8; 3] {
    [p.r, p.g, p.b]
}

fn snapshot(app: &AppRc) -> SharedPixelBuffer<Rgba8Pixel> {
    app.borrow().ui().window().take_snapshot().expect("a snapshot")
}

fn rect_of(app: &AppRc, id: &str) -> Option<Rect> {
    let a = app.borrow();
    tenfoot_ui::core::walk::focusable_items(a.ui()).into_iter().find(|i| i.id == id).map(|i| i.rect)
}

/// Measures the focus indicator of `id`, which must be focused now.
pub fn measure(app: &AppRc, id: &str) -> Option<Appearance> {
    measure_in(app, id, false)
}

/// As `measure`; `whole` counts the inside of the item too, for one with no
/// edge of its own, whose mark is the logo in its middle and the name that
/// shows under it (half the item's height more).
pub fn measure_in(app: &AppRc, id: &str, whole: bool) -> Option<Appearance> {
    let ui = app.borrow().ui().clone_strong();
    let focus = ui.global::<Focus>();
    let t = ui.global::<Tokens>();
    let focused = snapshot(app);
    let c = t.get_focus_color();
    let ring = [c.red(), c.green(), c.blue()];
    focus.set_focused("".into());
    super::settle();
    let rect = rect_of(app, id);
    let plain = snapshot(app);
    focus.set_focused(id.into());
    super::settle();
    let rect = rect?;

    let rem = t.get_rem();
    let (w, h) = (focused.width() as i32, focused.height() as i32);
    let (out, inset) = (BAND_OUT_REM * rem, BAND_IN_REM * rem);
    let (x0, y0) = (((rect.x - out).floor() as i32).max(0), ((rect.y - out).floor() as i32).max(0));
    let under = if whole { rect.height / 2.0 } else { 0.0 };
    let bottom = rect.y + rect.height + out + under;
    let (x1, y1) = (((rect.x + rect.width + out).ceil() as i32).min(w), (bottom.ceil() as i32).min(h));
    let inside = |x: i32, y: i32| {
        let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
        !whole
            && fx > rect.x + inset
            && fx < rect.x + rect.width - inset
            && fy > rect.y + inset
            && fy < rect.y + rect.height - inset
    };
    let (fp, pp) = (focused.as_slice(), plain.as_slice());
    let mut area = 0.0;
    let mut under_ring = Vec::new();
    for y in y0..y1 {
        for x in x0..x1 {
            if inside(x, y) {
                continue;
            }
            let i = (y * w + x) as usize;
            let (a, b) = (rgb(&fp[i]), rgb(&pp[i]));
            if contrast(a, b) >= MIN_CONTRAST {
                area += 1.0;
            }
            if a != b && a.iter().zip(ring).all(|(p, q)| (i32::from(*p) - i32::from(q)).abs() <= RING_TOLERANCE) {
                under_ring.push(contrast(ring, b));
            }
        }
    }
    under_ring.sort_by(f64::total_cmp);
    let ring_min = under_ring.first().copied().unwrap_or(0.0);
    let ring_median = under_ring.get(under_ring.len() / 2).copied().unwrap_or(0.0);
    let fx = (rect.x + rect.width / 2.0) as i32;
    let fy = (rect.y + (inset / 2.0).max(2.0)) as i32;
    let face = if (0..w).contains(&fx) && (0..h).contains(&fy) { rgb(&pp[(fy * w + fx) as usize]) } else { [0; 3] };
    let needed = MIN_PERIMETER * 2.0 * (rect.width + rect.height);
    Some(Appearance { area, needed, ring_min, ring_median, rect, face })
}
