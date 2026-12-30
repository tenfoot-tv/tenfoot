//! Tenfoot at other screen sizes than 1080p (docs/handoff/screen-sizes.md):
//! draws the home screens and Settings in memory with the software renderer at
//! each size, saves the pictures in `shots/sizes/`, and writes what broke
//! (clipped text, items the arrows never reach, the size of one rem) to
//! `shots/sizes/report.md`. That one reports; it does not fail.
//!
//! `sizes_contract` (always run) holds the shell contract at four sizes far
//! from 1080p, and at 2x text on the smallest and the widest: one focus on
//! screen, every item reachable, Home works, no clipped text, no text past
//! the window's edge, no focusable item over another.
//!
//!   cargo test -p tenfoot-ui --test sizes
//!   cargo test -p tenfoot-ui --test sizes -- --ignored --nocapture

mod common;

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use slint::ComponentHandle;
use tenfoot_ui::Tokens;
use tenfoot_ui::app::Options;

const SIZES: [(u32, u32, &str); 10] = [
    (640, 480, "480p 4:3"),
    (720, 480, "480p wide"),
    (800, 600, "SVGA 4:3"),
    (1024, 768, "XGA 4:3"),
    (1280, 720, "720p"),
    (1366, 768, "laptop 768p"),
    (1920, 1080, "1080p"),
    (2560, 1080, "ultrawide 1080"),
    (2560, 1440, "1440p"),
    (3840, 2160, "4K"),
];

const VIEWS: [(&str, &str); 18] = [
    ("living-room", ""),
    ("dock", ""),
    ("dock", "now-playing-long"),
    ("dock", "weather"),
    ("one-row", ""),
    ("lavender", ""),
    ("guide", ""),
    ("split", ""),
    ("pop-sticker", ""),
    ("rainy-window", ""),
    ("split-horizon", ""),
    ("horizon-minimal", ""),
    ("discover-rail", ""),
    ("crossbar", ""),
    ("nebula", ""),
    ("blue-bar", ""),
    ("estuary", ""),
    ("settings", ""),
];

fn save_png(path: &Path, buf: &slint::SharedPixelBuffer<slint::Rgba8Pixel>) {
    let file = std::fs::File::create(path).expect("the picture file");
    let mut enc = png::Encoder::new(std::io::BufWriter::new(file), buf.width(), buf.height());
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    let mut w = enc.write_header().expect("a PNG header");
    w.write_image_data(buf.as_bytes()).expect("the picture is saved");
}

/// A 480p TV, an old 4:3 monitor, an ultrawide and a 4K TV.
const CONTRACT_SIZES: [(u32, u32); 4] = [(640, 480), (1024, 768), (2560, 1080), (3840, 2160)];

#[test]
fn sizes_contract() {
    common::init();
    let mut failures = Vec::new();
    for (w, h) in CONTRACT_SIZES {
        let app = tenfoot_ui::offline_app(Options::default(), (w, h)).expect("the window");
        common::settle();
        // The smallest and the widest screen at 2x text too (layout review,
        // 18 December): large text is where a layout breaks.
        let scales: &[f64] = if matches!((w, h), (640, 480) | (2560, 1080)) { &[1.0, 2.0] } else { &[1.0] };
        for (screen, view) in VIEWS.into_iter().chain([("setup", "")]) {
            for &scale in scales {
                let name = format!("{} at {w}x{h} {scale}x", common::label(screen, view));
                common::show(&app, screen, view, common::display(false, scale));
                // The pictures to look at: every screen at these sizes.
                let out = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../shots/sizes");
                std::fs::create_dir_all(&out).expect("the folder");
                let buf = app.borrow().ui().window().take_snapshot().expect("a snapshot");
                save_png(&out.join(format!("contract-{w}x{h}-{}-{scale}x.png", common::label(screen, view))), &buf);
                common::checks::texts_inside_window(&app, &name, &mut failures);
                common::checks::focusables_apart(&app, &name, &mut failures);
                common::checks::check_view(&app, &name, screen, view, false, &mut failures);
                let mut clipped = Vec::new();
                common::checks::no_clipped_text(&app, screen, view, scale, &mut clipped);
                failures.extend(clipped.into_iter().map(|f| format!("{f} at {w}x{h}")));
            }
        }
    }
    assert!(failures.is_empty(), "{} failures:\n  {}", failures.len(), failures.join("\n  "));
}

/// The left and right header groups never meet: a long date at 2x text on
/// the Living Room, and the Guide's widgets against its wordmark (layout
/// review, 18 December).
#[test]
fn header_groups_keep_apart() {
    use i_slint_backend_testing::ElementHandle;
    common::init();
    let boxes = |app: &tenfoot_ui::app::AppRc, id: &str| {
        let a = app.borrow();
        let e = ElementHandle::find_by_element_id(a.ui(), id).next().unwrap_or_else(|| panic!("{id} is drawn"));
        let (p, s) = (e.absolute_position(), e.size());
        (p.x, p.x + s.width)
    };
    let mut failures = Vec::new();
    for (w, h) in [(1920, 1080), (1280, 720), (640, 480)] {
        let app = tenfoot_ui::offline_app(Options::default(), (w, h)).expect("the window");
        common::settle();
        let gap = app.borrow().ui().global::<Tokens>().get_space_xl() - 0.5;
        for text in [1.0, 1.5, 2.0] {
            for (screen, left, right) in [
                ("living-room", "LivingRoomScreen::clock-col", "LivingRoomScreen::right-col"),
                ("guide", "GuideScreen::wordmark", "GuideScreen::top"),
            ] {
                common::show(&app, screen, "", common::display(false, text));
                {
                    let a = app.borrow();
                    let home = a.ui().global::<tenfoot_ui::HomeData>();
                    home.set_date("Wednesday, September 30".into());
                    home.set_condition("Thunderstorm with slight hail".into());
                }
                common::settle();
                if text > 1.9 {
                    let out = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../shots/sizes");
                    std::fs::create_dir_all(&out).expect("the folder");
                    let buf = app.borrow().ui().window().take_snapshot().expect("a snapshot");
                    save_png(&out.join(format!("header-{w}x{h}-{screen}-2x.png")), &buf);
                }
                let (_, l) = boxes(&app, left);
                let (r, _) = boxes(&app, right);
                if r - l < gap {
                    failures.push(format!("{screen} at {w}x{h} {text}x: {:.0} px between the header groups", r - l));
                }
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
#[ignore = "pictures at many screen sizes; run on request"]
fn sizes() {
    common::init();
    let out = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../shots/sizes");
    std::fs::create_dir_all(&out).expect("the folder");
    let mut report = String::from("# Screen sizes\n\n");
    for (w, h, what) in SIZES {
        let app = tenfoot_ui::offline_app(Options::default(), (w, h)).expect("the window");
        common::settle();
        let rem = app.borrow().ui().global::<Tokens>().get_rem();
        let _ = writeln!(report, "## {w}x{h} ({what}): 1 rem = {rem:.1} px\n");
        for (screen, view) in VIEWS {
            let mut failures = Vec::new();
            common::checks::no_clipped_text(&app, screen, view, 1.0, &mut failures);
            common::show(&app, screen, view, common::display(false, 1.0));
            if screen == "living-room" || screen == "settings" {
                common::checks::reachable(&app, screen, screen, view, &mut failures);
                common::show(&app, screen, view, common::display(false, 1.0));
            }
            let buf = app.borrow().ui().window().take_snapshot().expect("a snapshot");
            save_png(&out.join(format!("{w}x{h}-{}.png", common::label(screen, view))), &buf);
            if failures.is_empty() {
                let _ = writeln!(report, "- {screen}: ok");
            } else {
                for f in failures {
                    let _ = writeln!(report, "- {screen}: {f}");
                }
            }
        }
        report.push('\n');
        // Saved after every size, so a crash loses little.
        std::fs::write(out.join("report.md"), &report).expect("the report");
    }
    println!("{report}");
}
