//! Pictures of the browser version's screens, drawn without a browser: the home screens and system screens at a
//! phone's, a foldable's and a TV's size, with the rows and icons of a config folder.
//!
//!   TENFOOT_SHOTS_CONFIG=<folder> TENFOOT_SHOTS_DIR=<folder> cargo test -p tenfoot-ui --test browser_shots -- --ignored
//!
//! `TENFOOT_SHOTS_SIZES` ("390x844,1920x1080") and `TENFOOT_SHOTS_ONLY` narrow it; `TENFOOT_SHOTS_SCALE` ("3") draws
//! them as sharp as a phone does.

mod common;

use std::path::PathBuf;

use launcher_core::config::ConfigPaths;
use slint::ComponentHandle;
use tenfoot_ui::app::Options;

#[test]
#[ignore = "writes pictures; run with --ignored"]
fn browser_screens() {
    common::init();
    let var = |name: &str| std::env::var(name).ok();
    let out = PathBuf::from(var("TENFOOT_SHOTS_DIR").expect("TENFOOT_SHOTS_DIR"));
    std::fs::create_dir_all(&out).expect("the pictures folder");
    let sizes = var("TENFOOT_SHOTS_SIZES").unwrap_or_else(|| "390x844,690x829,844x390,1920x1080".into());
    let scale = var("TENFOOT_SHOTS_SCALE");
    let only = var("TENFOOT_SHOTS_ONLY");
    let rows = var("TENFOOT_SHOTS_CONFIG")
        .map(|dir| tenfoot_ui::data::config_rows(&ConfigPaths::new(PathBuf::from(dir))).expect("the rows").rows);
    for size in sizes.split(',') {
        let (w, h) = size.split_once('x').expect("WIDTHxHEIGHT");
        let size_px = (w.parse().expect("a width"), h.parse().expect("a height"));
        let app =
            tenfoot_ui::offline_app(Options { own_row: true, ..Options::default() }, size_px).expect("the window");
        // The same page on a sharper screen, as a phone's is.
        if let Some(scale) = &scale {
            let factor: f32 = scale.parse().expect("a number");
            let of = |px: u32| (px as f32 * factor).round() as u32;
            let app = app.borrow();
            let window = app.ui().window();
            window.dispatch_event(slint::platform::WindowEvent::ScaleFactorChanged { scale_factor: factor });
            window.set_size(slint::PhysicalSize::new(of(size_px.0), of(size_px.1)));
            // The testing window takes a size as if one point were one pixel.
            window.dispatch_event(slint::platform::WindowEvent::Resized {
                size: slint::LogicalSize::new(size_px.0 as f32, size_px.1 as f32),
            });
        }
        common::settle();
        for (screen, view) in common::views() {
            let name = format!("{}-{size}", common::label(screen, view));
            if only.as_ref().is_some_and(|o| !o.split(',').any(|part| name.contains(part))) {
                continue;
            }
            if let Some(rows) = &rows {
                app.borrow_mut().set_rows_for_test(rows.clone());
            }
            common::show(&app, screen, view, common::display(false, 1.0));
            let buf = app.borrow().ui().window().take_snapshot().expect("a snapshot");
            let file = std::fs::File::create(out.join(format!("{name}.png"))).expect("the picture file");
            let mut enc = png::Encoder::new(std::io::BufWriter::new(file), buf.width(), buf.height());
            enc.set_color(png::ColorType::Rgba);
            enc.set_depth(png::BitDepth::Eight);
            enc.write_header().and_then(|mut w| w.write_image_data(buf.as_bytes())).expect("the picture is written");
        }
    }
}
