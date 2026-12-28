//! Tenfoot in a web browser: the exports the page calls, and the connection to
//! the page's daemon (CONTRACT.md in the folder above).

#![cfg(target_arch = "wasm32")]

mod page;
mod themes;

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;

use launcher_core::protocol::{DaemonMessage, UiMessage};
use serde::Deserialize;
use slint::ComponentHandle;
use tenfoot_ui::app::{self, App, AppRc};
use tenfoot_ui::core::pull::Axis;
use tenfoot_ui::link::{DaemonLink, Inbox};
use tenfoot_ui::skin::Display;
use wasm_bindgen::prelude::*;

thread_local! {
    /// The interface, kept for as long as the page is open.
    static APP: RefCell<Option<AppRc>> = const { RefCell::new(None) };
}

/// What the page says about the device.
#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct StartOptions {
    /// The device asks for less movement.
    reduced_motion: bool,
}

/// Messages to the page's daemon. Its answers come through [`receive`].
struct PageLink {
    beating: bool,
}

impl DaemonLink for PageLink {
    fn send(&mut self, message: &UiMessage) {
        match serde_json::to_string(message) {
            Ok(json) => page::send(&json),
            Err(e) => page::log_error(&format!("A message could not be written: {e}")),
        }
    }

    /// Nothing watches the interface here, and both sides share one thread: a
    /// heartbeat would prove nothing, so none is sent.
    fn set_heartbeat(&mut self, on: bool) {
        self.beating = on;
    }

    fn heartbeat(&self) -> bool {
        self.beating
    }
}

/// Makes the window on the page's `<canvas id="canvas">` and returns once it runs.
#[wasm_bindgen]
pub fn start(options_json: &str) -> Result<(), JsValue> {
    std::panic::set_hook(Box::new(|info| page::log_error(&format!("Tenfoot stopped: {info}"))));
    if APP.with_borrow(Option::is_some) {
        return Ok(());
    }
    launcher_core::host::set_page(page::PAGE);
    let start: StartOptions = serde_json::from_str(options_json).unwrap_or_default();
    run(&start).map_err(|e| JsValue::from_str(&e))
}

fn run(start: &StartOptions) -> Result<(), String> {
    let backend =
        i_slint_backend_winit::Backend::builder().with_spawn_event_loop(true).build().map_err(|e| e.to_string())?;
    slint::platform::set_platform(Box::new(backend)).map_err(|e| e.to_string())?;

    let ui = tenfoot_ui::AppWindow::new().map_err(|e| e.to_string())?;
    let options = app::Options {
        manage_window: true,
        display: Display { reduce_motion: start.reduced_motion, ..Display::default() },
        ..app::Options::default()
    };
    let inbox: Inbox = Rc::new(RefCell::new(VecDeque::new()));
    let app = App::new(ui.clone_strong(), options, Box::new(PageLink { beating: false }), inbox);
    ui.show().map_err(|e| e.to_string())?;
    {
        let mut app = app.borrow_mut();
        app.sounds.open();
        app.start();
    }
    APP.set(Some(app));
    slint::run_event_loop_until_quit().map_err(|e| e.to_string())
}

/// One message from the page's daemon. It is handled on the event loop's next
/// turn, never inside the call that sent it. A message this version does not
/// know is skipped, as on a PC.
#[wasm_bindgen]
pub fn receive(json: &str) {
    match serde_json::from_str::<DaemonMessage>(json) {
        Ok(message) => {
            if slint::invoke_from_event_loop(move || app::deliver(message)).is_err() {
                page::log_error("A message came before the interface had started.");
            }
        }
        Err(e) => page::log_error(&format!("A message from the daemon was skipped: {e}")),
    }
}

fn with_app<T: Default>(f: impl FnOnce(&mut App) -> T) -> T {
    let app = APP.with_borrow(Clone::clone);
    let answer = app.and_then(|app| app.try_borrow_mut().ok().map(|mut app| f(&mut app))).unwrap_or_default();
    // Wakes the event loop, which draws what changed.
    let _ = slint::invoke_from_event_loop(|| {});
    answer
}

/// What touches the picture now: a finger, or a mouse.
#[wasm_bindgen]
pub fn touched(finger: bool) {
    with_app(|app| app.touched(finger));
}

/// A finger at `x`, `y` on the canvas (CSS pixels) starts to go along `axis`
/// ("x" or "y"). False when nothing there slides that way.
#[wasm_bindgen]
pub fn pull_start(axis: &str, x: f32, y: f32) -> bool {
    let axis = if axis == "x" { Axis::X } else { Axis::Y };
    with_app(|app| app.pull_start(axis, x, y))
}

/// It goes on by `way` CSS pixels (up and left are more). False at the end.
#[wasm_bindgen]
pub fn pull_by(way: f32) -> bool {
    with_app(|app| app.pull_by(way))
}

#[wasm_bindgen]
pub fn pull_end() {
    with_app(App::pull_end);
}

/// The screen in words for a screen reader, as JSON
/// (`launcher/slint/src/app/pull.rs`, `Told`). Empty when there is nothing yet.
#[wasm_bindgen]
pub fn read_screen() -> String {
    let app = APP.with_borrow(Clone::clone);
    app.and_then(|app| app.try_borrow().ok().and_then(|app| serde_json::to_string(&app.told()).ok()))
        .unwrap_or_default()
}

/// A screen reader presses the item with this id.
#[wasm_bindgen]
pub fn press(id: &str) {
    with_app(|app| app.click(id));
}

/// A font for writing systems the bundled ones lack, by their ISO 15924 codes
/// ("Hani Kana"; "Zsye" for emoji).
#[wasm_bindgen]
pub fn add_letters(font: Vec<u8>, scripts: &str) {
    if tenfoot_ui::fonts::add_letters(font, scripts) {
        with_app(App::draw_text_again);
    }
}

/// A look as a theme code.
#[wasm_bindgen]
pub fn theme_export(skin_json: &str, shell: &str, options_json: &str) -> Result<String, JsValue> {
    themes::export(skin_json, shell, options_json).map_err(|e| JsValue::from_str(&e))
}

/// What a theme code holds, as JSON: `skin`, `options`, `packHint` and `notes`
/// (what Tenfoot corrected, in sentences).
#[wasm_bindgen]
pub fn theme_import(code: &str) -> Result<String, JsValue> {
    themes::import(code).map_err(|e| JsValue::from_str(&e))
}
