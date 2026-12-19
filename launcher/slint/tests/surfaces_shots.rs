//! Scratch: pictures of the screens the surfaces fixes touched, dark and light.
mod common;

use std::path::PathBuf;

fn save(path: &std::path::Path, buf: &slint::SharedPixelBuffer<slint::Rgba8Pixel>) {
    let file = std::fs::File::create(path).expect("file");
    let mut enc = png::Encoder::new(std::io::BufWriter::new(file), buf.width(), buf.height());
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header().unwrap().write_image_data(buf.as_bytes()).unwrap();
}

#[test]
fn surfaces_pictures() {
    common::init();
    let app = common::app();
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../shots/slint/surfaces");
    std::fs::create_dir_all(&dir).unwrap();
    let cases: &[(&str, &str, &str)] = &[
        ("living-room", "", ""),
        ("living-room", "", "add"),
        ("nebula", "", ""),
        ("split-horizon", "", ""),
        ("rainy-window", "", ""),
        ("discover-rail", "", ""),
        ("blue-bar", "", ""),
        ("guide", "now-playing", "guide-play"),
        ("player", "", ""),
        ("music", "", ""),
        ("visualiser", "", ""),
        ("add-app", "website", ""),
        ("icons", "row", ""),
        ("network", "password", ""),
        ("settings", "general", ""),
        ("lavender", "", ""),
        ("split", "", ""),
    ];
    for light in [false, true] {
        for (screen, view, want) in cases {
            if tenfoot_ui::screens::find(screen).is_none() {
                continue;
            }
            common::show(&app, screen, view, common::display(false, 1.0));
            if light {
                common::daylight(&app);
                common::settle();
            }
            if !want.is_empty() {
                let items = app.borrow().items();
                if let Some(i) = items.iter().find(|i| i.id.contains(want)) {
                    let id = i.id.clone();
                    common::focus(&app, &id);
                }
            }
            common::settle();
            let buf = app.borrow().ui().window().take_snapshot().expect("snapshot");
            let name = format!("{screen}{}{}-{}.png", if view.is_empty() { "" } else { "-" }, view, if light { "light" } else { "dark" });
            let name = if want.is_empty() { name } else { name.replace(".png", &format!("-{want}.png")) };
            save(&dir.join(name), &buf);
        }
    }
}
