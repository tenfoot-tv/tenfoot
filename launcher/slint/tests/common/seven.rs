use super::settle;
use launcher_core::protocol::Action;
use slint::ComponentHandle;
use tenfoot_ui::app::AppRc;

pub fn choose(app: &AppRc, id: &str) {
    assert!(super::focus(app, id), "{id} on {}", app.borrow().home_screen());
    app.borrow_mut().action(Action::Ok);
    settle();
}

pub fn save(app: &AppRc, name: &str) {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../shots/slint/seven");
    std::fs::create_dir_all(&dir).unwrap();
    let buf = app.borrow().ui().window().take_snapshot().unwrap();
    let file = std::fs::File::create(dir.join(format!("{name}.png"))).unwrap();
    let mut enc = png::Encoder::new(std::io::BufWriter::new(file), buf.width(), buf.height());
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header().unwrap().write_image_data(buf.as_bytes()).unwrap();
}
