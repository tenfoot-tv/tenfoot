//! A row or an app named with an emoji stays readable (CONTRIBUTING.md rule 8: text
//! at least 7:1). The software renderer draws a colour emoji (a `COLR` glyph,
//! Segoe UI Emoji on Windows) in the glyph's own colours, whatever the text's
//! colour is: a dark emoji such as 🎵 measured 1.35:1 on a dock. The app now
//! puts the system's monochrome symbol font before the colour emoji font
//! (`tenfoot_ui::fonts`), so the glyph is drawn in the text colour.
//!
//! This renders a row titled "🎵" (the worst-case rows of tests/random) in
//! every home shell that shows row titles, crops the title's own rectangle and
//! measures the glyph's solid pixels against the surface behind them.
//!
//!   cargo test -p tenfoot-ui --test emoji

mod common;
mod random;

use i_slint_backend_testing::{ElementHandle, ElementQuery};
use slint::ComponentHandle;
use tenfoot_ui::app::Options;

use common::appearance::contrast;

const SHELLS: [&str; 6] = ["living-room", "dock", "one-row", "lavender", "guide", "split"];
const TITLE: &str = "🎵";
/// Text against its background (CONTRIBUTING.md rule 8).
const TEXT_CONTRAST: f64 = 7.0;

/// The glyph's solid core: of the pixels that differ from the background, the
/// one at this rank (anti-aliased edges are the lower part).
const CORE_RANK: f64 = 0.9;

fn titles(ui: &tenfoot_ui::AppWindow) -> Vec<ElementHandle> {
    ElementQuery::from_root(ui)
        .match_descendants()
        .match_predicate(|e| {
            e.accessible_role() == Some(i_slint_backend_testing::AccessibleRole::Text)
                && e.accessible_label().is_some_and(|l| l == TITLE)
                && e.computed_opacity() > 0.0
        })
        .find_all()
}

/// (contrast of the glyph's solid core with the background, pixels measured)
fn glyph_contrast(px: &[[u8; 3]]) -> (f64, usize) {
    // The background: the most common colour in the title's rectangle.
    let mut counts = std::collections::HashMap::new();
    for p in px {
        *counts.entry(*p).or_insert(0usize) += 1;
    }
    let background = counts.into_iter().max_by_key(|(_, n)| *n).map(|(p, _)| p).unwrap_or([0; 3]);
    let mut ink: Vec<f64> = px.iter().map(|p| contrast(*p, background)).filter(|c| *c > 1.2).collect();
    ink.sort_by(f64::total_cmp);
    let core = ink.get(((ink.len() as f64) * CORE_RANK) as usize).copied().unwrap_or(1.0);
    (core, ink.len())
}

#[test]
fn an_emoji_title_reads_at_seven_to_one() {
    common::init();
    // Row set 2 (forty apps): its one row is titled "🎵", and an app "🎬 Films".
    let rig = random::Rig::new(2, Options::default());
    let mut measured = 0;
    let mut failures = Vec::new();
    // One Text can match more than once (a label on its wrapper too).
    let mut seen = std::collections::HashSet::new();
    for shell in SHELLS {
        rig.app.borrow_mut().set_home(shell);
        common::settle();
        rig.app.borrow_mut().refresh_focus(false);
        common::settle();
        let ui = rig.app.borrow().ui().clone_strong();
        let shot = ui.window().take_snapshot().expect("a snapshot");
        let (w, h) = (shot.width() as i32, shot.height() as i32);
        let scale = ui.window().scale_factor();
        for title in titles(&ui) {
            let (pos, size) = (title.absolute_position(), title.size());
            let x0 = ((pos.x * scale).floor() as i32).clamp(0, w);
            let y0 = ((pos.y * scale).floor() as i32).clamp(0, h);
            let x1 = (((pos.x + size.width) * scale).ceil() as i32).clamp(0, w);
            let y1 = (((pos.y + size.height) * scale).ceil() as i32).clamp(0, h);
            if x1 <= x0 || y1 <= y0 || !seen.insert((shell, x0, y0, x1, y1)) {
                continue;
            }
            let px: Vec<[u8; 3]> = (y0..y1)
                .flat_map(|y| (x0..x1).map(move |x| (y * w + x) as usize))
                .map(|i| {
                    let p = shot.as_slice()[i];
                    [p.r, p.g, p.b]
                })
                .collect();
            let (core, n) = glyph_contrast(&px);
            if n == 0 {
                continue;
            }
            measured += 1;
            if core < TEXT_CONTRAST {
                failures.push(format!("{shell}: the title {TITLE:?} draws at {core:.2}:1 ({n} pixels)"));
            }
        }
    }
    assert!(measured > 0, "no shell showed the row title {TITLE:?}");
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
