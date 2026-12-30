//! App Grid (the owner's picks of 29 December 2026): every row of apps under
//! its name as cards in the apps' own colours, over several lines where a row
//! is long. Everything it does is the Dock's (`dock`), but for Up and Down,
//! which go line by line, and how far the page moves. Drawn by
//! ui/screens/app-grid/.

use slint::{ComponentHandle, Model, ModelRc};

use super::Screen;
use super::dock::{self, Icons, Kind, SETTINGS, SONG};
use crate::core::widgets::{ShellSlots, Size, Slot};
use crate::{AppGridState, AppWindow, GridShape};

pub const ID: &str = "app-grid";

pub static SLOTS: ShellSlots = ShellSlots {
    slots: &[
        Slot { id: "left", name: "Top right, first", size: Size::Small },
        Slot { id: "middle", name: "Top right, second", size: Size::Small },
        Slot { id: "right", name: "Top right, last", size: Size::Small },
    ],
    defaults: &[("weather", "left"), ("clock", "right")],
};

static KIND: Kind = Kind {
    id: ID,
    slots: &SLOTS,
    order: &[SONG, "left", "middle", SETTINGS, "right"],
    icons: Icons::Cards,
    across: Some(|ctx| usize::try_from(ctx.ui.global::<AppGridState>().get_across()).unwrap_or(1)),
};

pub fn make() -> Box<dyn Screen> {
    dock::make_kind(&KIND)
}

/// Gives the page its two sums (`AppGridState`).
pub fn wire(ui: &AppWindow) {
    let state = ui.global::<AppGridState>();
    let counts = |model: ModelRc<i32>| model.iter().map(whole).collect::<Vec<_>>();
    state.on_row_top(move |rows, row, shape| row_top(&counts(rows), whole(row), &shape));
    state.on_scroll(move |rows, from, row, col, shape| scroll(&counts(rows), from, (whole(row), whole(col)), &shape));
}

fn whole(n: i32) -> usize {
    usize::try_from(n).unwrap_or(0)
}

fn lines(count: usize, shape: &GridShape) -> usize {
    count.div_ceil(whole(shape.across).max(1)).max(1)
}

/// Where the row `row` starts on the page.
fn row_top(counts: &[usize], row: usize, shape: &GridShape) -> f32 {
    let height = |count: &usize| shape.title + lines(*count, shape) as f32 * shape.line - (shape.line - shape.card);
    counts.iter().take(row).map(|c| height(c) + shape.row_gap).sum()
}

/// How far the page is moved up, so that the app at `at` shows with as little
/// movement from `from` as possible, always to where a line starts (a row's
/// first line starts at its name).
fn scroll(counts: &[usize], from: f32, at: (usize, usize), shape: &GridShape) -> f32 {
    // Each line: where it starts, and where its cards end.
    let all: Vec<(f32, f32)> = counts
        .iter()
        .enumerate()
        .flat_map(|(r, count)| {
            let first = row_top(counts, r, shape) + shape.title;
            (0..lines(*count, shape)).map(move |l| {
                let card = first + l as f32 * shape.line;
                (if l == 0 { first - shape.title } else { card }, card + shape.card)
            })
        })
        .collect();
    let before: usize = counts.iter().take(at.0).map(|c| lines(*c, shape)).sum();
    let Some(&(top, bottom)) = all.get(before + at.1 / whole(shape.across).max(1)) else { return 0.0 };
    // The first line to start with so that everything down to `end` shows.
    let start_for = |end: f32| all.iter().map(|(t, _)| *t).find(|t| end - t <= shape.view + 0.5).unwrap_or(top);
    let least = start_for(bottom).min(top);
    let most = all.last().map_or(0.0, |(_, end)| start_for(*end));
    let from = all.iter().map(|(t, _)| *t).find(|t| *t >= from - 0.5).unwrap_or(top);
    from.min(most.max(least)).clamp(least, top)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Lines of 100 with cards of 90, names of 50, 40 between rows.
    fn shape(view: f32) -> GridShape {
        GridShape { across: 6, view, card: 90.0, line: 100.0, title: 50.0, row_gap: 40.0 }
    }

    #[test]
    fn rows_start_under_the_lines_before_them() {
        let s = shape(500.0);
        assert_eq!(row_top(&[3, 14, 2], 0, &s), 0.0);
        assert_eq!(row_top(&[3, 14, 2], 1, &s), 50.0 + 90.0 + 40.0);
        assert_eq!(row_top(&[3, 14, 2], 2, &s), 180.0 + 50.0 + 290.0 + 40.0);
    }

    #[test]
    fn a_page_that_fits_never_moves() {
        let s = shape(600.0);
        assert!((0..14).all(|c| scroll(&[3, 14], 0.0, (1, c), &s) == 0.0));
        assert_eq!(scroll(&[3, 14], 180.0, (0, 0), &s), 0.0, "and goes back when it fits again");
    }

    #[test]
    fn it_moves_by_whole_lines_and_only_as_far_as_needed() {
        let s = shape(400.0);
        let counts = [3, 14, 2];
        // Rows at 0 and 180, whose lines end at 320, 420 and 520.
        assert_eq!(scroll(&counts, 0.0, (1, 0), &s), 0.0);
        assert_eq!(scroll(&counts, 0.0, (1, 6), &s), 180.0, "to the next name, not 20");
        assert_eq!(scroll(&counts, 180.0, (1, 0), &s), 180.0, "back up: it still shows");
        assert_eq!(scroll(&counts, 180.0, (0, 0), &s), 0.0);
    }

    #[test]
    fn the_app_always_shows() {
        let counts = [3, 14, 2, 40, 1];
        for view in [150.0, 260.0, 400.0, 900.0] {
            let s = shape(view);
            let mut from = 0.0;
            for (r, count) in counts.iter().enumerate() {
                for c in 0..*count {
                    from = scroll(&counts, from, (r, c), &s);
                    let card = row_top(&counts, r, &s) + s.title + (c / 6) as f32 * s.line;
                    assert!(card >= from && card + s.card - from <= view + 0.5, "{view}: {r}-{c} at {from}");
                }
            }
        }
    }
}
