//! The themes screen driven from inside the program (Slint's testing backend,
//! offline mode): the colour editor changes only the preview until Save, theme
//! codes go out and come back, and pictures of each part of the page go to
//! `shots/slint/themes-part-*.png`. Ignored by default (it sets the platform
//! for its thread):
//!
//!   cargo test -p tenfoot-ui --lib themes -- --ignored

use std::path::{Path, PathBuf};
use std::time::Duration;

use i_slint_backend_testing::{TestingBackend, TestingBackendOptions, mock_elapsed_time};
use launcher_core::protocol::Action;
use slint::{ComponentHandle, Model};

use crate::ThemesState;
use crate::app::{AppRc, Options};
use crate::skin::Display;

fn settle() {
    for _ in 0..4 {
        mock_elapsed_time(Duration::from_millis(150));
        slint::platform::update_timers_and_animations();
    }
}

fn save_png(path: &Path, buf: &slint::SharedPixelBuffer<slint::Rgba8Pixel>) {
    let file = std::fs::File::create(path).expect("the picture file");
    let mut enc = png::Encoder::new(std::io::BufWriter::new(file), buf.width(), buf.height());
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header().and_then(|mut w| w.write_image_data(buf.as_bytes())).expect("the picture is saved");
}

/// Moves the focus to an item. Only items at least partly in the window can
/// take the focus (the core's walk skips clipped items), so this scrolls the
/// page a step at a time until the item shows, as a pointer wheel would.
fn reach(app: &AppRc, id: &str) {
    for step in 0..40 {
        if app.borrow().focused().as_deref() == Some(id) || app.borrow_mut().focus(id) {
            settle();
            return;
        }
        let ui = app.borrow().ui().clone_strong();
        ui.global::<crate::Focus>().set_scroll_y(step as f32 * 200.0);
        settle();
        app.borrow_mut().refresh_focus(false);
    }
    let ids: Vec<String> = app.borrow().items().into_iter().map(|i| i.id).collect();
    panic!("no item {id} in {ids:?}");
}

fn choose(app: &AppRc, id: &str) {
    reach(app, id);
    app.borrow_mut().action(Action::Ok);
    settle();
}

fn shot(app: &AppRc, out: &Path, name: &str) {
    settle();
    let buf = app.borrow().ui().window().take_snapshot().expect("a snapshot");
    save_png(&out.join(format!("themes-part-{name}.png")), &buf);
}

#[test]
#[ignore = "sets the platform and writes pictures; run with --ignored"]
fn themes_screen() {
    slint::platform::set_platform(Box::new(TestingBackend::new(TestingBackendOptions {
        mock_time: true,
        threading: false,
        renderer_name: Some("software".into()),
    })))
    .expect("the testing backend");
    let out = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../shots/slint");
    std::fs::create_dir_all(&out).expect("shots/slint");
    let app = crate::offline_app(Options::default(), (1920, 1080)).expect("the window");
    settle();

    for (label, scale) in [("1x", 1.0), ("1.5x", 1.5)] {
        app.borrow_mut().set_display(Display { text_scale: scale, reduce_motion: false, lite: false });
        app.borrow_mut().show_view("themes", "");
        settle();

        // The other look, highlighted, plays in the preview.
        reach(&app, "themes-shell-lavender");
        shot(&app, &out, &format!("look-other-{label}"));
        assert!(app.borrow().ui().global::<ThemesState>().get_caption().contains("Lavender"));

        // A colour change is used at once (offline: the offline link answers
        // as the daemon), with warnings in words and Undo.
        choose(&app, "themes-role-text");
        choose(&app, "themes-swatch-8");
        let ui = app.borrow().ui().clone_strong();
        let state = ui.global::<ThemesState>();
        assert!(state.get_can_undo());
        assert_eq!(state.get_status(), "Colors changed. Undo puts them back.");
        assert!(state.get_warnings().iter().any(|w| w.starts_with("Text on ") && w.contains(" is hard to read")));
        shot(&app, &out, &format!("colours-{label}"));
        reach(&app, "themes-lighter");
        shot(&app, &out, &format!("warnings-{label}"));

        // Undo brings the colours Themes opened with back.
        choose(&app, "themes-undo");
        assert!(!app.borrow().ui().global::<ThemesState>().get_can_undo());
        assert_eq!(app.borrow().ui().global::<ThemesState>().get_status(), "Your colors are back to how they were.");

        // Theme codes: show mine, then use one, then a damaged one.
        choose(&app, "themes-export");
        let code = app.borrow().ui().global::<ThemesState>().get_code().to_string();
        assert!(code.starts_with("TVL2-"), "{code}");
        app.borrow().ui().global::<ThemesState>().set_pasted(code.as_str().into());
        choose(&app, "themes-import");
        let said = app.borrow().ui().global::<ThemesState>().get_share_status().to_string();
        assert!(said.starts_with("The theme \"") && said.ends_with("is now in use."), "{said}");
        shot(&app, &out, &format!("share-{label}"));
        app.borrow().ui().global::<ThemesState>().set_pasted("TVL1-nonsense-00000000".into());
        choose(&app, "themes-import");
        assert!(app.borrow().ui().global::<ThemesState>().get_share_warning());
        shot(&app, &out, &format!("share-error-{label}"));

        // Back leaves the screen.
        choose(&app, "themes-back");
        assert_ne!(app.borrow().current_screen(), "themes");
    }
}
