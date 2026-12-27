//! What the page (`window.tenfoot`) and the browser do for the interface.

use std::cell::RefCell;
use std::collections::HashMap;

use launcher_core::host::{Copied, Page, Pasted};
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::{JsFuture, spawn_local};
use web_sys::{Blob, BlobPropertyBag, HtmlAudioElement, Url};

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(catch, js_namespace = ["window", "tenfoot"], js_name = send)]
    fn page_send(json: &str) -> Result<(), JsValue>;
    #[wasm_bindgen(catch, js_namespace = ["window", "tenfoot"], js_name = readFile)]
    fn page_read_file(path: &str) -> Result<Option<Vec<u8>>, JsValue>;
    /// Optional: a page without it makes the call fail, which is fine.
    #[wasm_bindgen(catch, js_namespace = ["window", "tenfoot"], js_name = atHome)]
    fn page_at_home(home: bool) -> Result<(), JsValue>;
    // Not web-sys's: a browser without a clipboard has no `navigator.clipboard`
    // at all, and asking it must be an answer and not an exception.
    #[wasm_bindgen(catch, js_namespace = ["navigator", "clipboard"], js_name = writeText)]
    fn write_text(text: &str) -> Result<js_sys::Promise, JsValue>;
    #[wasm_bindgen(catch, js_namespace = ["navigator", "clipboard"], js_name = readText)]
    fn read_text() -> Result<js_sys::Promise, JsValue>;
}

pub const PAGE: Page = Page { read_file, play_wav, at_home, copy_text, paste_text };

pub fn log_error(text: &str) {
    web_sys::console::error_1(&JsValue::from_str(text));
}

pub fn send(json: &str) {
    if let Err(e) = page_send(json) {
        web_sys::console::error_1(&e);
    }
}

fn read_file(path: &str) -> Option<Vec<u8>> {
    page_read_file(path).unwrap_or_else(|e| {
        web_sys::console::error_1(&e);
        None
    })
}

fn at_home(home: bool) {
    let _ = page_at_home(home);
}

/// The browser is asked at once, inside the key press; only its answer waits.
fn copy_text(text: &str, copied: Copied) {
    let asked = write_text(text);
    spawn_local(async move {
        copied(match asked {
            Ok(answer) => JsFuture::from(answer).await.is_ok(),
            Err(_) => false,
        });
    });
}

fn paste_text(pasted: Pasted) {
    let asked = read_text();
    spawn_local(async move {
        pasted(match asked {
            Ok(answer) => JsFuture::from(answer).await.ok().and_then(|text| text.as_string()),
            Err(_) => None,
        });
    });
}

/// Plays from the start again when it still plays. Browsers stay silent until
/// the first key press or click.
fn play_wav(wav: &'static [u8]) -> bool {
    thread_local! {
        /// One player for each sound, by where the sound is in memory.
        static PLAYERS: RefCell<HashMap<usize, HtmlAudioElement>> = RefCell::default();
        /// Swallows a refused start: a sound that may not play yet is no error.
        static REFUSED: Closure<dyn FnMut(JsValue)> = Closure::new(|_| {});
    }
    let key = wav.as_ptr() as usize;
    let known = PLAYERS.with_borrow(|players| players.get(&key).cloned());
    let Some(player) = known.or_else(|| player_of(wav)) else { return false };
    PLAYERS.with_borrow_mut(|players| players.insert(key, player.clone()));
    player.set_current_time(0.0);
    let Ok(started) = player.play() else { return false };
    REFUSED.with(|refused| {
        let _ = started.catch(refused);
    });
    true
}

fn player_of(wav: &[u8]) -> Option<HtmlAudioElement> {
    let parts = js_sys::Array::of1(&js_sys::Uint8Array::from(wav));
    let kind = BlobPropertyBag::new();
    kind.set_type("audio/wav");
    let blob = Blob::new_with_u8_array_sequence_and_options(&parts, &kind).ok()?;
    let address = Url::create_object_url_with_blob(&blob).ok()?;
    HtmlAudioElement::new_with_src(&address).ok()
}
