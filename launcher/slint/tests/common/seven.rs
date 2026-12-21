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
    let ui = app.borrow().ui().clone_strong();
    let original = ui.window().size();
    let focused = app.borrow().focused().expect("one item has focus");
    let mut failures = Vec::new();
    let clipped = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let sink = clipped.clone();
    let diagnostics = ui.global::<tenfoot_ui::Diagnostics>();
    diagnostics.on_clipped(move |text| sink.borrow_mut().push(text.to_string()));
    for (w, h, scale, folder) in
        [(1920, 1080, 1.0, ""), (1920, 1080, 2.0, "2x"), (640, 480, 1.0, "640x480"), (640, 480, 2.0, "640x480-2x")]
    {
        ui.window().set_size(slint::PhysicalSize::new(w, h));
        settle();
        app.borrow_mut().set_display(super::display(false, scale));
        settle();
        app.borrow_mut().refresh_focus(false);
        settle();
        let label = format!("{name} {folder}");
        super::checks::one_focus(app, &label, "after resizing", &mut failures);
        if app.borrow().focused().as_deref() != Some(&focused) {
            failures.push(format!("{label} lost focus on {focused}"));
        }
        if name.starts_with("phone-") {
            phone_bounds(app, &label, &mut failures);
        }
        diagnostics.set_check_text(true);
        settle();
        picture(app, folder, name);
        diagnostics.set_check_text(false);
        settle();
        for text in clipped.borrow_mut().drain(..) {
            failures.push(format!("{label} clipped {text:?}"));
        }
    }
    ui.window().set_size(original);
    settle();
    app.borrow_mut().set_display(super::display(false, 1.0));
    settle();
    app.borrow_mut().refresh_focus(false);
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

fn picture(app: &AppRc, folder: &str, name: &str) {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../shots/slint/seven").join(folder);
    std::fs::create_dir_all(&dir).unwrap();
    let buf = app.borrow().ui().window().take_snapshot().unwrap();
    let file = std::fs::File::create(dir.join(format!("{name}.png"))).unwrap();
    let mut enc = png::Encoder::new(std::io::BufWriter::new(file), buf.width(), buf.height());
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header().unwrap().write_image_data(buf.as_bytes()).unwrap();
}

pub fn phone_bounds(app: &AppRc, label: &str, failures: &mut Vec<String>) {
    let a = app.borrow();
    let ui = a.ui();
    let inset = ui.global::<tenfoot_ui::Tokens>().get_screen_inset();
    let slint::PhysicalSize { width: w, height: h } = ui.window().size();
    let card = i_slint_backend_testing::ElementHandle::find_by_element_id(ui, "TaskFrame::task-card")
        .next()
        .expect("the phone card is on screen");
    let origin = card.absolute_position();
    let size = card.size();
    if origin.y < inset - 1.0
        || origin.y + size.height > h as f32 - inset + 1.0
        || origin.x < inset - 1.0
        || origin.x + size.width > w as f32 - inset + 1.0
    {
        failures.push(format!("{label} card outside the window at {} + {}", origin.y, size.height));
    }
    for id in ["phone-switch", "phone-back"] {
        let items = a.items();
        let r = &items.iter().find(|i| i.id == id).expect("both buttons").rect;
        if r.x < origin.x
            || r.y < origin.y
            || r.x + r.width > origin.x + size.width
            || r.y + r.height > origin.y + size.height
        {
            failures.push(format!("{label} cuts off {id}"));
        }
    }
}
