//! Screenshots of the shell packs next to the built-in Living Room (spike
//! 0.14), 1920x1080 on the software renderer, into
//! spikes/0.14-shell-packs/shots/ (gitignored).
//!
//!   cargo test -p tenfoot-ui --features shell-packs --test pack_shots -- --ignored

#![cfg(feature = "shell-packs")]

mod common;

use std::path::{Path, PathBuf};

use launcher_core::protocol::Action;
use slint::ComponentHandle;
use tenfoot_ui::app::{AppRc, Options};
use tenfoot_ui::packs;

fn save_png(path: &Path, buf: &slint::SharedPixelBuffer<slint::Rgba8Pixel>) {
    let file = std::fs::File::create(path).expect("the picture file");
    let mut enc = png::Encoder::new(std::io::BufWriter::new(file), buf.width(), buf.height());
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    let mut w = enc.write_header().expect("a PNG header");
    w.write_image_data(buf.as_bytes()).expect("the picture is saved");
}

fn shoot(app: &AppRc, screen: &str, out: &Path, name: &str, moves: &[Action]) {
    for (mode, lite, scale) in [("full-1x", false, 1.0), ("lite-1x", true, 1.0), ("full-1.5x", false, 1.5)] {
        {
            let mut a = app.borrow_mut();
            a.set_display(common::display(lite, scale));
            a.show_view(screen, "");
        }
        common::settle();
        app.borrow_mut().refresh_focus(false);
        let buf = app.borrow().ui().window().take_snapshot().expect("a snapshot");
        save_png(&out.join(format!("{name}-{mode}.png")), &buf);
    }
    {
        let mut a = app.borrow_mut();
        a.set_display(common::display(false, 1.0));
        a.show_view(screen, "");
    }
    common::settle();
    for (i, action) in moves.iter().enumerate() {
        app.borrow_mut().action(*action);
        common::settle();
        app.borrow_mut().refresh_focus(false);
        let buf = app.borrow().ui().window().take_snapshot().expect("a snapshot");
        save_png(&out.join(format!("{name}-move{}-{:?}.png", i + 1, action).to_lowercase()), &buf);
    }
}

#[test]
#[ignore = "writes pictures; run with --ignored"]
fn pack_pictures() {
    common::init();
    let spike = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../spikes/0.14-shell-packs");
    let out = spike.join("shots");
    std::fs::create_dir_all(&out).expect("the shots folder");

    for name in ["living-room", "tall-list"] {
        let pack = packs::load(&spike.join("packs").join(name), &Default::default()).expect("the pack loads");
        packs::activate(pack);
        let options = Options { shell: Some(packs::SCREEN.into()), ..Options::default() };
        let app = tenfoot_ui::offline_app(options, common::SIZE).expect("the window");
        common::settle();
        let moves: &[Action] = if name == "tall-list" {
            &[Action::Right, Action::Left, Action::Down, Action::Right]
        } else {
            &[Action::Right, Action::Down]
        };
        shoot(&app, packs::SCREEN, &out, &format!("pack-{name}"), moves);
        packs::deactivate();
    }

    // A pack setting and a widget slot changed from the defaults.
    let mut choices = packs::manifest::Choices::new();
    choices.insert("accent".into(), serde_json::json!("#7fb2ff"));
    choices.insert("corner".into(), serde_json::json!("weather"));
    choices.insert("backdrop-dim".into(), serde_json::json!(10));
    let pack = packs::load(&spike.join("packs/tall-list"), &choices).expect("the pack loads with settings");
    packs::activate(pack);
    let options = Options { shell: Some(packs::SCREEN.into()), ..Options::default() };
    let app = tenfoot_ui::offline_app(options, common::SIZE).expect("the window");
    common::settle();
    app.borrow_mut().action(Action::Down);
    common::settle();
    let buf = app.borrow().ui().window().take_snapshot().expect("a snapshot");
    save_png(&out.join("pack-tall-list-settings-changed.png"), &buf);
    println!("pictures in {}", out.display());
}
