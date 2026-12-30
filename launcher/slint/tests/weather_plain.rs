//! The weather without its box (owner, 29 December 2026): One row comes with
//! it, Living Room offers it, and its words keep 7:1 even on a white picture,
//! at every text size and in either big slot.
//!
//!   cargo test -p tenfoot-ui --test weather_plain
//!
//! `weather_pictures` (ignored) draws both home screens with it on their own
//! picture and on a white one, into shots/slint/weather/ or `TENFOOT_SHOTS_DIR`.

mod common;

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::rc::Rc;

use i_slint_backend_testing::ElementHandle;
use launcher_core::config::WidgetPlacement;
use launcher_core::protocol::DaemonMessage;
use launcher_core::skin::HexColor;
use slint::{ComponentHandle, Image, Model, Rgba8Pixel, SharedPixelBuffer, VecModel};
use tenfoot_ui::app::AppRc;
use tenfoot_ui::{HomeData, LivingRoomState, OneRowState, Tokens};

const SHELLS: [&str; 2] = ["living-room", "one-row"];

fn set_weather(app: &AppRc, shell: &str, value: &str) {
    let list = BTreeMap::from([("weather".to_string(), value.to_string())]);
    let options = BTreeMap::from([(shell.to_string(), list)]);
    app.borrow_mut().receive(DaemonMessage::ShellSettings { options, skins: BTreeMap::new() });
    common::settle();
}

fn picture(app: &AppRc, gray: impl Fn(u32, u32) -> u8) {
    let mut buf = SharedPixelBuffer::<Rgba8Pixel>::new(320, 180);
    for (i, px) in buf.make_mut_slice().iter_mut().enumerate() {
        let v = gray(i as u32 % 320, i as u32 / 320);
        *px = Rgba8Pixel { r: v, g: v, b: v, a: 255 };
    }
    let ui = app.borrow().ui().clone_strong();
    tenfoot_ui::skin::set_wallpaper(&ui, Some(Image::from_rgba8(buf)));
    common::settle();
}

fn white_picture(app: &AppRc) {
    picture(app, |_, _| 255);
}

/// The weather card on screen: x, y, width, height. None: it is a chip now.
fn card(app: &AppRc) -> Option<[f32; 4]> {
    let ui = app.borrow().ui().clone_strong();
    let label = ui.global::<LivingRoomState>().get_weather_label();
    let found = ElementHandle::find_by_accessible_label(&ui, &label)
        .map(|e| (e.absolute_position(), e.size()))
        .find(|(_, size)| size.width > 0.0 && size.height > 0.0)?;
    Some([found.0.x, found.0.y, found.1.width, found.1.height])
}

/// The brightest point under the card with its words and pictures taken away.
fn brightest(app: &AppRc, [x, y, w, h]: [f32; 4]) -> HexColor {
    let ui = app.borrow().ui().clone_strong();
    let (tokens, home) = (ui.global::<Tokens>(), ui.global::<HomeData>());
    let (text, icon, days) = (tokens.get_skin_color_text(), home.get_now_icon(), home.get_days());
    let bare: Vec<_> = days
        .iter()
        .map(|mut d| {
            d.icon = Image::default();
            d
        })
        .collect();
    tokens.set_skin_color_text(slint::Color::from_argb_u8(0, 0, 0, 0));
    home.set_now_icon(Image::default());
    home.set_days(Rc::new(VecModel::from(bare)).into());
    common::settle();
    let shot = ui.window().take_snapshot().expect("a snapshot");
    tokens.set_skin_color_text(text);
    home.set_now_icon(icon);
    home.set_days(days);
    common::settle();
    let (left, right) = (x.max(0.0) as usize, ((x + w) as usize).min(shot.width() as usize));
    let (top, bottom) = (y.max(0.0) as usize, ((y + h) as usize).min(shot.height() as usize));
    let row = shot.width() as usize;
    (top..bottom)
        .flat_map(|y| &shot.as_slice()[y * row + left..y * row + right])
        .map(|p| HexColor::parse(&format!("#{:02x}{:02x}{:02x}", p.r, p.g, p.b)).expect("a color"))
        .max_by(|a, b| a.luminance().total_cmp(&b.luminance()))
        .expect("pixels under the card")
}

fn plain(app: &AppRc, shell: &str) -> bool {
    let ui = app.borrow().ui().clone_strong();
    match shell {
        "one-row" => ui.global::<OneRowState>().get_weather_plain(),
        _ => ui.global::<LivingRoomState>().get_weather_plain(),
    }
}

#[test]
fn weather_without_its_box() {
    common::init();
    let app = common::app();
    let white = HexColor::parse("#ffffff").expect("a color");

    // How each home screen comes.
    for (shell, expected) in [("living-room", false), ("one-row", true)] {
        common::show(&app, shell, "", common::display(false, 1.0));
        assert_eq!(plain(&app, shell), expected, "{shell}");
    }
    // One row's own picture is dark there already: no shade to see.
    let shade = app.borrow().ui().global::<Tokens>().get_weather_shade_right();
    assert!(shade < 0.2, "the cat picture's shade: {shade}");

    for shell in SHELLS {
        let mut seen = 0;
        for (slot, clock) in [("side", "main"), ("main", "side")] {
            for scale in [1.0, 1.15, 1.25, 1.5, 2.0] {
                common::show(&app, shell, "", common::display(false, scale));
                set_weather(&app, shell, "plain");
                assert!(plain(&app, shell));
                set_widgets(&app, shell, slot, clock);
                let Some(at) = card(&app) else { continue };
                seen += 1;
                // White, mid grays, and dark with one white block in the middle.
                for level in [255u8, 160, 110, 80, 0] {
                    picture(&app, |x, _| if level == 0 && (150..170).contains(&x) { 255 } else { level });
                    let under = brightest(&app, at);
                    let ratio = white.contrast(&under);
                    println!("{shell} {slot} {scale}x on {level}: {ratio:.2}:1");
                    assert!(ratio >= 7.0, "{shell}, {slot}, {scale}x on {level}: {ratio:.2}:1 on {}", under.as_str());
                }
            }
        }
        assert!(seen >= 6, "{shell}: the card was measured {seen} times");
        set_widgets(&app, shell, "side", "main");
        app.borrow_mut().receive(DaemonMessage::ShellSettings { options: BTreeMap::new(), skins: BTreeMap::new() });
    }
}

/// The weather and the clock in these slots; the rest as the shell comes.
fn set_widgets(app: &AppRc, shell: &str, weather: &str, clock: &str) {
    let place = |widget: &str, slot: &str| WidgetPlacement { widget: widget.into(), slot: slot.into(), on: true };
    let list = vec![place("weather", weather), place("clock", clock)];
    app.borrow_mut().receive(DaemonMessage::UiSettings {
        on_screen_keyboard: Default::default(),
        home_widgets: BTreeMap::from([(shell.to_string(), list)]),
        code_asks: Default::default(),
        show_now_playing: false,
        ui_sounds: false,
        screen_mode: Some(launcher_core::config::ScreenMode::SharedPc),
    });
    common::settle();
}

#[test]
#[ignore = "writes pictures; run with --ignored"]
fn weather_pictures() {
    common::init();
    let out = std::env::var_os("TENFOOT_SHOTS_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../shots/slint/weather"));
    std::fs::create_dir_all(&out).expect("the pictures folder");
    let app = common::app();
    let save = |name: String| {
        let buf = app.borrow().ui().window().take_snapshot().expect("a snapshot");
        let file = std::fs::File::create(out.join(format!("{name}.png"))).expect("the picture file");
        let mut enc = png::Encoder::new(std::io::BufWriter::new(file), buf.width(), buf.height());
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        enc.write_header().and_then(|mut w| w.write_image_data(buf.as_bytes())).expect("the picture is written");
    };
    for shell in SHELLS {
        for scale in [1.0, 1.5] {
            common::show(&app, shell, "", common::display(false, scale));
            set_weather(&app, shell, "plain");
            save(format!("{shell}-{scale}x"));
            white_picture(&app);
            save(format!("{shell}-white-{scale}x"));
            common::set_home_default(&app, shell);
        }
    }
}
