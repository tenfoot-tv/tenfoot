//! Pictures of the home shells for the visual redesign (steps 3 and 4):
//! each shell on its first tile and on an app, with the sample rows
//! at 0.75×, 1×, 1.25× and 2× text in full and Lite mode, then the worst-case
//! rows (no apps at all, forty apps, long names, every awkward name at once)
//! at 1× and 2×, and Add app and Icons with every awkward name.
//! Ignored by default; pictures go to shots/slint/redesign-4/, or to
//! `TENFOOT_SHOTS_DIR`. Driven from inside the program: nothing is sent to
//! the desktop.
//!
//!   cargo test -p tenfoot-ui --test shell_shots -- --ignored
//!   TENFOOT_SHOTS_ONLY=lavender cargo test -p tenfoot-ui --test shell_shots -- --ignored

mod common;
mod random;

use std::path::{Path, PathBuf};

use launcher_core::protocol::Action;
use slint::ComponentHandle;
use tenfoot_ui::app::{AppRc, Options};

const SHELLS: [&str; 5] = ["dock", "no-dock", "app-grid", "one-row", "lavender"];

fn out_dir() -> PathBuf {
    let dir = std::env::var_os("TENFOOT_SHOTS_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../shots/slint/redesign-4"));
    std::fs::create_dir_all(&dir).expect("the pictures folder");
    dir
}

fn save(app: &AppRc, out: &Path, name: &str) {
    let buf = app.borrow().ui().window().take_snapshot().expect("a snapshot");
    let file = std::fs::File::create(out.join(format!("{name}.png"))).expect("the picture file");
    let mut enc = png::Encoder::new(std::io::BufWriter::new(file), buf.width(), buf.height());
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header().and_then(|mut w| w.write_image_data(buf.as_bytes())).expect("the picture is written");
}

fn act(app: &AppRc, action: Action) {
    app.borrow_mut().action(action);
    common::settle();
    app.borrow_mut().refresh_focus(false);
}

/// From Home to "an app": the second tile.
fn to_an_app(app: &AppRc) {
    act(app, Action::Right);
}

fn wanted(shell: &str) -> bool {
    std::env::var("TENFOOT_SHOTS_ONLY").map_or(true, |o| shell.contains(o.as_str()))
}

#[test]
#[ignore = "writes pictures; run with --ignored"]
fn shell_pictures() {
    common::init();
    let out = out_dir();
    let app = common::app();
    let sample: [(&str, f64, bool); 8] = [
        ("0.75x", 0.75, false),
        ("1x", 1.0, false),
        ("1.25x", 1.25, false),
        ("2x", 2.0, false),
        ("0.75x-lite", 0.75, true),
        ("1x-lite", 1.0, true),
        ("1.25x-lite", 1.25, true),
        ("2x-lite", 2.0, true),
    ];
    for shell in SHELLS.into_iter().filter(|s| wanted(s)) {
        for (scale, text, lite) in sample {
            common::show(&app, shell, "", common::display(lite, text));
            save(&app, &out, &format!("{shell}-sample-{scale}-menu"));
            to_an_app(&app);
            save(&app, &out, &format!("{shell}-sample-{scale}-app"));
            // The last app of the second row: a dock slid to its end.
            if common::focus(&app, "tile-1-3") {
                save(&app, &out, &format!("{shell}-sample-{scale}-last"));
            }
        }
    }
    // The worst cases (tests/random): no apps, forty apps, long names, and
    // every awkward name and row title at once.
    for (set, name) in [(1, "no-apps"), (2, "forty"), (3, "long-names"), (random::WORST_NAMES, "awkward")] {
        let rig = random::Rig::new(set, Options::default());
        for shell in SHELLS.into_iter().filter(|s| wanted(s)) {
            for (scale, text) in [("1x", 1.0), ("2x", 2.0)] {
                {
                    let mut a = rig.app.borrow_mut();
                    a.set_display(common::display(false, text));
                    a.set_home(shell);
                }
                common::settle();
                rig.app.borrow_mut().refresh_focus(false);
                act(&rig.app, Action::Home);
                save(&rig.app, &out, &format!("{shell}-{name}-{scale}-menu"));
                if set != 1 {
                    to_an_app(&rig.app);
                    // Deep into a long row: the far end and its "Add an app" tile.
                    if set == 2 {
                        for _ in 0..12 {
                            act(&rig.app, Action::Right);
                        }
                    }
                    save(&rig.app, &out, &format!("{shell}-{name}-{scale}-app"));
                }
            }
        }
    }
    // The system screens that show those names: Add app's row choices and
    // the Icons tile grid, with every awkward name and row title.
    let rig = random::Rig::new(random::WORST_NAMES, Options::default());
    for (screen, view) in common::views().into_iter().filter(|(s, _)| *s == "add-app" || *s == "icons") {
        if !wanted(screen) {
            continue;
        }
        for (scale, text) in [("1x", 1.0), ("2x", 2.0)] {
            common::show(&rig.app, screen, view, common::display(false, text));
            save(&rig.app, &out, &format!("{}-awkward-{scale}", common::label(screen, view)));
        }
    }
}
