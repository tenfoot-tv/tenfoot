//! The focus-style prototypes side by side (owner, 7 December 2026: "something
//! more subtle"): each style on the screens that matter, at 1× and 1.5× text
//! and in Lite, saved in `shots/slint/focus/` with `cases.json` (where the
//! focused item is, for the comparison sheets of
//! `scripts/focus_sheets.py`) and `contrast.md` (WCAG 2.2 Focus Appearance,
//! measured on the pixels).
//!
//!   cargo test -p tenfoot-ui --test focus_shots -- --ignored
//!   python scripts/focus_sheets.py

mod common;

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use slint::ComponentHandle;
use tenfoot_ui::app::AppRc;
use tenfoot_ui::core::focus::Item;

use common::appearance::{self, Appearance};

/// One picture to take: a view, the item to focus, the skin.
struct Case {
    name: &'static str,
    screen: &'static str,
    view: &'static str,
    pick: fn(&[Item]) -> Option<String>,
    light: bool,
    /// What the table calls the item.
    what: &'static str,
}

fn by_id(want: &'static str) -> impl Fn(&[Item]) -> Option<String> {
    move |items| items.iter().find(|i| i.id == want).map(|i| i.id.clone())
}

fn first(items: &[Item]) -> Option<String> {
    items.first().map(|i| i.id.clone())
}

/// The widest item in the upper half (a list row).
fn row(items: &[Item]) -> Option<String> {
    let max = items.iter().map(|i| i.rect.width).fold(0.0, f32::max);
    items.iter().find(|i| i.rect.width >= max * 0.9 && i.rect.y < 700.0).map(|i| i.id.clone())
}

/// The middle of the items of the most common size (a key of a pad, a swatch).
fn key(items: &[Item]) -> Option<String> {
    let size = |i: &Item| (i.rect.width.round() as i32, i.rect.height.round() as i32);
    let mut counts = std::collections::HashMap::new();
    for i in items {
        *counts.entry(size(i)).or_insert(0) += 1;
    }
    let common = counts.into_iter().max_by_key(|(_, n)| *n)?.0;
    let same: Vec<&Item> = items.iter().filter(|i| size(i) == common).collect();
    same.get(same.len() / 2).map(|i| i.id.clone())
}

fn cases() -> Vec<Case> {
    vec![
        Case {
            name: "one-row-youtube",
            screen: "one-row",
            view: "",
            pick: |i| by_id("tile-0-2")(i),
            light: false,
            what: "white tile (YouTube)",
        },
        Case {
            name: "one-row-purple",
            screen: "one-row",
            view: "",
            pick: |i| by_id("tile-0-1")(i),
            light: false,
            what: "purple tile",
        },
        Case {
            name: "one-row-dark",
            screen: "one-row",
            view: "",
            pick: |i| by_id("tile-0-0")(i),
            light: false,
            what: "dark tile",
        },
        Case {
            name: "one-row-light-youtube",
            screen: "one-row",
            view: "",
            pick: |i| by_id("tile-0-2")(i),
            light: true,
            what: "white tile, light skin",
        },
        Case {
            name: "one-row-light-dark",
            screen: "one-row",
            view: "",
            pick: |i| by_id("tile-0-0")(i),
            light: true,
            what: "dark tile, light skin",
        },
        Case {
            name: "lavender",
            screen: "lavender",
            view: "",
            pick: |i| by_id("tile-0-0")(i),
            light: false,
            what: "Lavender app",
        },
        Case { name: "settings-list", screen: "settings", view: "list", pick: row, light: false, what: "settings row" },
        Case { name: "settings-code", screen: "settings", view: "code", pick: key, light: false, what: "code pad key" },
        Case {
            name: "themes-swatches",
            screen: "themes",
            view: "colours",
            pick: key,
            light: false,
            what: "color swatch",
        },
        Case {
            name: "setup-buttons",
            screen: "setup",
            view: "system",
            pick: first,
            light: false,
            what: "setup button",
        },
    ]
}

fn save_png(path: &Path, buf: &slint::SharedPixelBuffer<slint::Rgba8Pixel>) {
    let file = std::fs::File::create(path).expect("the picture file");
    let mut enc = png::Encoder::new(std::io::BufWriter::new(file), buf.width(), buf.height());
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    let mut w = enc.write_header().expect("a PNG header");
    w.write_image_data(buf.as_bytes()).expect("the picture is saved");
}

/// Shows the case and focuses its item; returns the item's id.
fn show(app: &AppRc, case: &Case, lite: bool, text: f64) -> Option<String> {
    common::show(app, case.screen, case.view, common::display(lite, text));
    if case.light {
        common::daylight(app);
    }
    let items = app.borrow().items();
    let id = (case.pick)(&items)?;
    common::focus(app, &id).then_some(id)
}

fn hex(c: [u8; 3]) -> String {
    format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2])
}

#[test]
#[ignore = "writes pictures; run with --ignored"]
fn focus_styles() {
    common::init();
    let out = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../shots/slint/focus");
    std::fs::create_dir_all(&out).expect("shots/slint/focus");
    let app = common::app();
    let mut json = String::from("[\n");
    let mut table = String::from(
        "# Focus styles: WCAG 2.2 Focus Appearance, measured\n\n\
         Measured on the rendered pixels at 1920×1080, 1× text (tests/common/appearance.rs).\n\
         **Area** = pixels around the item that change by at least 3:1 between focused and unfocused, as a\n\
         multiple of a 2 px perimeter of the unfocused item (≥ 1.00 passes). **Ring vs around** = the ring\n\
         colour against the unfocused pixels it covers (its adjacent colours), lowest and median.\n\
         **Ring vs face** = the ring colour against the item's own face.\n\n\
         | Style | Item | Face | Area | Ring vs around (min / median) | Ring vs face | Pass |\n\
         |---|---|---|---|---|---|---|\n",
    );
    let mut written = 0;
    for (style_name, style) in common::FOCUS_STYLES {
        common::set_focus_style(&app, style);
        for case in cases() {
            for (suffix, lite, text) in [("1x", false, 1.0), ("1.5x", false, 1.5), ("1x-lite", true, 1.0)] {
                let Some(id) = show(&app, &case, lite, text) else {
                    println!("{}: nothing to focus", case.name);
                    continue;
                };
                let buf = app.borrow().ui().window().take_snapshot().expect("a snapshot");
                let file = format!("{}-{style_name}-{suffix}.png", case.name);
                save_png(&out.join(&file), &buf);
                written += 1;
                let r = app.borrow().items().into_iter().find(|i| i.id == id).map(|i| i.rect);
                if let Some(r) = r {
                    let _ = writeln!(
                        json,
                        "  {{\"case\": \"{}\", \"style\": \"{style_name}\", \"scale\": \"{suffix}\", \"file\": \"{file}\", \"item\": \"{id}\", \"x\": {}, \"y\": {}, \"w\": {}, \"h\": {}}},",
                        case.name, r.x, r.y, r.width, r.height
                    );
                }
                let measure = suffix != "1.5x";
                if measure && let Some(m) = appearance::measure(&app, &id) {
                    table_row(&mut table, &app, style_name, &case, lite, &m);
                }
            }
        }
    }
    common::set_focus_style(&app, tenfoot_ui::FocusStyle::Bold);
    let json = json.trim_end().trim_end_matches(',').to_string() + "\n]\n";
    std::fs::write(out.join("cases.json"), json).expect("cases.json");
    std::fs::write(out.join("contrast.md"), table).expect("contrast.md");
    println!("{written} pictures in {}", out.display());
    assert!(written > 0);
}

fn table_row(table: &mut String, app: &AppRc, style: &str, case: &Case, lite: bool, m: &Appearance) {
    let c = app.borrow().ui().global::<tenfoot_ui::Tokens>().get_focus_color();
    let ring = [c.red(), c.green(), c.blue()];
    let what = if lite { format!("{} (Lite)", case.what) } else { case.what.to_string() };
    let _ = writeln!(
        table,
        "| {style} | {what} | {} | {:.2} | {:.1} / {:.1} | {:.1} | {} |",
        hex(m.face),
        m.ratio(),
        m.ring_min,
        m.ring_median,
        appearance::contrast(ring, m.face),
        if m.passes() { "yes" } else { "**no**" }
    );
}
