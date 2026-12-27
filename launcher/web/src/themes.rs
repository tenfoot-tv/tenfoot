//! Theme codes for the page's daemon: the same reading, checking and writing
//! as on a PC (`launcher_core::theme::share`).

use std::collections::BTreeMap;

use launcher_core::skin::SkinV1;
use launcher_core::theme::share::{SharedLook, encode_look, read_code};
use launcher_core::theme::{find_shell, safe_skin};
use serde::Serialize;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Imported<'a> {
    skin: &'a SkinV1,
    options: &'a BTreeMap<String, String>,
    pack_hint: Option<&'a str>,
    notes: &'a [String],
}

/// `null` as the skin is the shell's own look.
pub fn export(skin_json: &str, shell: &str, options_json: &str) -> Result<String, String> {
    let skin: Option<SkinV1> =
        serde_json::from_str(skin_json).map_err(|e| format!("This look could not be read ({e})."))?;
    let chosen: Option<BTreeMap<String, String>> =
        serde_json::from_str(options_json).map_err(|e| format!("The look's settings could not be read ({e})."))?;
    // Only what differs from the look's own settings goes in the code.
    let options = find_shell(shell).map_or_else(BTreeMap::new, |info| {
        info.check_options(&info.resolve_options(chosen.as_ref())).unwrap_or_default()
    });
    let look = SharedLook { skin: skin.unwrap_or_else(|| safe_skin(shell)), options, pack_hint: None };
    encode_look(&look).map_err(|e| e.message())
}

pub fn import(code: &str) -> Result<String, String> {
    let read = read_code(code).map_err(|e| e.message())?;
    let imported = Imported {
        skin: &read.look.skin,
        options: &read.look.options,
        pack_hint: read.look.pack_hint.as_deref(),
        notes: &read.notes,
    };
    serde_json::to_string(&imported).map_err(|e| format!("The look could not be read ({e})."))
}
