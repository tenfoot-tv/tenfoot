//! Sharing a look as a short code (owner's request, 7 December 2026: "Custom
//! style import and export"). A code carries one shell's look: the skin values
//! that differ from the shell's own skin, and the shell's settings that differ
//! from their defaults. Never images, file paths, addresses or anything that runs.
//!
//! ## Format, version 2
//!
//! `TVL2-` then Crockford base32 of `[form] [body] [crc32 of the JSON, 4 bytes, big-endian]`,
//! written in groups of five with `-` between them (`TVL2-1C5G2-...`).
//!
//! - `form`: 0 = the body is the JSON as it is; 1 = raw deflate (RFC 1951) of it,
//!   whichever is shorter.
//! - The JSON: `{"s": shell, "d"?: defaults, "p"?: patch, "o"?: options, "h"?: pack file name}`, where
//!   `patch` is a JSON merge patch (RFC 7386) of the skin against the shell's
//!   own skin, without `version` and `shell`, and `options` maps a setting of
//!   the shell's `shell.json` to a value. The patch's field names are
//!   shortened by [`SHORT_NAMES`] (`colors.accent` is `c.ac`); a name not in
//!   that table is refused. A code with no changes is just
//!   `{"s":"lavender"}`. `d` is there only for a shell whose own look has changed
//!   (One row): which one the rest differs from ([`LOOK_DEFAULTS`]; none: the first).
//! - Base32 (no case, no padding; `O` reads as 0, `I` and `L` as 1) so a code
//!   can be typed on the TV's keyboard without Shift. Spaces, line breaks and
//!   dashes after the prefix are ignored.
//!
//! [`read_code`] also reads version 1 codes (`TVL1-`, [`super::code`]).
//!
//! ## Checks on reading
//!
//! Strict: an unknown version, a bad checksum, unknown fields, values out of
//! range, a shell or setting this Tenfoot does not have: refused with one
//! plain sentence. Two things are corrected instead, and the person is told:
//! colours that make text hard to read (raised to 7:1 for text, 4.5:1 for
//! labels) and a picture of the sender's own (`user:`), which is not on this TV.

use std::collections::BTreeMap;
use std::io::{Read, Write};

use flate2::Compression;
use flate2::read::DeflateDecoder;
use flate2::write::DeflateEncoder;
use serde_json::{Map, Value};

use super::code::{self, MAX_CODE_CHARS, MAX_JSON_BYTES, ThemeCodeError, pack_hint_ok, plain_error, split_version};
use super::contrast::raise_contrast;
use super::shells::{ShellInfo, earlier_options, earlier_skin, find_shell, replacement, safe_skin, validate_skin};
use crate::config::LOOK_DEFAULTS;
use crate::skin::{SkinV1, WallpaperRef};

/// The prefix of the codes this module writes.
pub const PREFIX_V2: &str = "TVL2";
const VERSION: u32 = 2;

const RAW: u8 = 0;
const DEFLATE: u8 = 1;

/// Characters between dashes in a written code.
const GROUP: usize = 5;

pub const CONTRAST_NOTE: &str = "This code makes text hard to read; Tenfoot raised the contrast.";
pub const REMOVED_NOTE: &str =
    "This code was made for a look Tenfoot no longer has, so it shows the one that took its place.";
pub const PICTURE_NOTE: &str = "The picture in this code is on the other TV, so Tenfoot shows the look's own picture.";

/// What a code shares: one shell's look.
#[derive(Clone, Debug, PartialEq)]
pub struct SharedLook {
    pub skin: SkinV1,
    /// The shell's settings that differ from their defaults.
    pub options: BTreeMap<String, String>,
    /// A theme pack file that holds the real wallpaper, if any.
    pub pack_hint: Option<String>,
}

/// A code that was read, and what Tenfoot changed to make it safe to use.
#[derive(Clone, Debug, PartialEq)]
pub struct ReadCode {
    pub look: SharedLook,
    /// Plain sentences ([`CONTRAST_NOTE`], [`PICTURE_NOTE`]); empty when nothing changed.
    pub notes: Vec<String>,
}

/// A saved skin's automatic name ("Lavender (my colors)", see the Themes screen).
pub fn my_colours_name(shell_name: &str) -> String {
    format!("{shell_name} (my colors)").chars().take(40).collect()
}

/// Writes a look as a `TVL2-` code.
pub fn encode_look(look: &SharedLook) -> Result<String, ThemeCodeError> {
    let skin = &look.skin;
    validate_skin(skin).map_err(ThemeCodeError::InvalidSkin)?;
    let shell = find_shell(&skin.shell).ok_or_else(|| no_such_shell(&skin.shell))?;
    let options = shell.check_options(&look.options).map_err(ThemeCodeError::InvalidSkin)?;
    if let Some(hint) = &look.pack_hint
        && !pack_hint_ok(hint)
    {
        return Err(ThemeCodeError::InvalidSkin(vec![format!("the theme pack name \"{hint}\" is not allowed")]));
    }

    let base = skin_value(&safe_skin(&skin.shell));
    let mut now = skin_value(skin);
    // The automatic names travel as "no name": the receiver's Tenfoot names it.
    if skin.name == shell.name || skin.name == my_colours_name(&shell.name) {
        now["name"] = base["name"].clone();
    }
    let mut payload = Map::new();
    payload.insert("s".into(), Value::String(skin.shell.clone()));
    if look_changed(&skin.shell) {
        payload.insert("d".into(), Value::from(LOOK_DEFAULTS));
    }
    if let Some(patch) = diff(&base, &now) {
        payload.insert("p".into(), shorten(patch));
    }
    if !options.is_empty() {
        payload.insert("o".into(), serde_json::to_value(&options).map_err(|e| invalid(&e))?);
    }
    if let Some(hint) = &look.pack_hint {
        payload.insert("h".into(), Value::String(hint.clone()));
    }
    let json = serde_json::to_vec(&Value::Object(payload)).map_err(|e| invalid(&e))?;
    if json.len() > MAX_JSON_BYTES {
        return Err(ThemeCodeError::TooLong);
    }

    let mut deflate = DeflateEncoder::new(Vec::new(), Compression::best());
    let compressed = deflate.write_all(&json).and_then(|()| deflate.finish()).map_err(|_| ThemeCodeError::TooLong)?;
    let mut bytes = if compressed.len() < json.len() {
        [&[DEFLATE][..], &compressed].concat()
    } else {
        [&[RAW][..], &json].concat()
    };
    bytes.extend_from_slice(&crc32fast::hash(&json).to_be_bytes());

    let body = base32_encode(&bytes);
    let groups: Vec<&str> =
        body.as_bytes().chunks(GROUP).map(|c| std::str::from_utf8(c).expect("base32 is ASCII")).collect();
    let code = format!("{PREFIX_V2}-{}", groups.join("-"));
    if code.len() > MAX_CODE_CHARS {
        return Err(ThemeCodeError::TooLong);
    }
    Ok(code)
}

/// Reads a pasted or typed code, version 1 or 2. Never panics: anything
/// wrong is one [`ThemeCodeError`]. What it carries is checked and, for
/// contrast and pictures, corrected ([`ReadCode::notes`]).
pub fn read_code(text: &str) -> Result<ReadCode, ThemeCodeError> {
    if text.len() > MAX_CODE_CHARS * 2 {
        return Err(ThemeCodeError::TooLong);
    }
    let compact: String = text.chars().filter(|c| !c.is_whitespace()).collect();
    let (version, rest) = split_version(&compact)?;
    let look = match version {
        1 => match code::decode_any(&compact)? {
            code::Decoded::Payload(payload) => {
                SharedLook { skin: payload.skin, options: BTreeMap::new(), pack_hint: payload.pack_hint }
            }
            code::Decoded::RemovedShell(skin) => return Ok(removed_shell_look(*skin)),
        },
        VERSION => match read_v2(rest)? {
            (look, false) => look,
            (look, true) => return Ok(removed_shell_look(look.skin)),
        },
        v => return Err(ThemeCodeError::NewerVersion(v)),
    };
    Ok(make_safe(look))
}

/// A code made for a shell Tenfoot no longer has: `skin` is what the shell
/// that took its place makes of it, and a note says so.
fn removed_shell_look(skin: SkinV1) -> ReadCode {
    let mut read = make_safe(SharedLook { skin, options: BTreeMap::new(), pack_hint: None });
    read.notes.insert(0, REMOVED_NOTE.to_string());
    read
}

/// The shell's own look is another one than when codes began.
fn look_changed(shell: &str) -> bool {
    !earlier_options(shell).is_empty() || earlier_skin(shell) != safe_skin(shell)
}

/// `true`: the code is for a shell Tenfoot no longer has.
fn read_v2(rest: &str) -> Result<(SharedLook, bool), ThemeCodeError> {
    if rest.len() > MAX_CODE_CHARS {
        return Err(ThemeCodeError::TooLong);
    }
    let bytes = base32_decode(rest).ok_or(ThemeCodeError::Damaged)?;
    if bytes.len() < 6 {
        return Err(ThemeCodeError::Damaged);
    }
    let (data, sum) = bytes.split_at(bytes.len() - 4);
    let expected = u32::from_be_bytes([sum[0], sum[1], sum[2], sum[3]]);
    let json = match data[0] {
        RAW => data[1..].to_vec(),
        DEFLATE => {
            let mut json = Vec::new();
            DeflateDecoder::new(&data[1..])
                .take(MAX_JSON_BYTES as u64 + 1)
                .read_to_end(&mut json)
                .map_err(|_| ThemeCodeError::Damaged)?;
            json
        }
        _ => return Err(ThemeCodeError::Damaged),
    };
    if json.len() > MAX_JSON_BYTES {
        return Err(ThemeCodeError::TooLong);
    }
    if crc32fast::hash(&json) != expected {
        return Err(ThemeCodeError::Damaged);
    }
    let Ok(Value::Object(payload)) = serde_json::from_slice::<Value>(&json) else {
        return Err(ThemeCodeError::Damaged);
    };
    if payload.keys().any(|k| !matches!(k.as_str(), "s" | "d" | "p" | "o" | "h")) {
        return Err(unknown_parts());
    }
    let shell_id = payload.get("s").and_then(Value::as_str).ok_or(ThemeCodeError::Damaged)?;
    if let Some((now, keeps_colors)) = replacement(shell_id) {
        let own = payload.get("p").filter(|_| keeps_colors).and_then(|patch| removed_shell_skin(now, patch));
        let skin = own.unwrap_or_else(|| safe_skin(now));
        return Ok((SharedLook { skin, options: BTreeMap::new(), pack_hint: None }, true));
    }
    let shell = find_shell(shell_id).ok_or_else(|| no_such_shell(shell_id))?;

    // A code holds only what differs from the shell's own look, so one written
    // before that look changed (no `d`) is read against the look of then.
    let earlier = match payload.get("d") {
        None => true,
        Some(d) if look_changed(&shell.id) && d.as_u64() == Some(LOOK_DEFAULTS.into()) => false,
        Some(_) => return Err(unknown_parts()),
    };
    let mut skin_json = skin_value(&if earlier { earlier_skin(&shell.id) } else { safe_skin(&shell.id) });
    match payload.get("p") {
        None => {}
        Some(patch @ Value::Object(_)) => {
            let patch = lengthen(patch).ok_or_else(unknown_parts)?;
            merge(&mut skin_json, &patch);
        }
        Some(_) => return Err(unknown_parts()),
    }
    let base = safe_skin(&shell.id);
    skin_json["version"] = Value::from(base.version);
    skin_json["shell"] = Value::String(base.shell);
    let skin: SkinV1 =
        serde_json::from_value(skin_json.clone()).map_err(|e| ThemeCodeError::InvalidSkin(vec![plain_error(&e)]))?;
    // An unknown field (serde skips it) makes the fields differ.
    if !same_fields(&skin_value(&skin), &strip(skin_json)) {
        return Err(unknown_parts());
    }
    validate_skin(&skin).map_err(ThemeCodeError::InvalidSkin)?;

    let mut options: BTreeMap<String, String> = match payload.get("o") {
        None => BTreeMap::new(),
        Some(value) => serde_json::from_value(value.clone()).map_err(|_| unknown_parts())?,
    };
    if earlier {
        for (id, value) in earlier_options(&shell.id) {
            options.entry((*id).into()).or_insert_with(|| (*value).into());
        }
    }
    let options = shell.check_options(&options).map_err(ThemeCodeError::InvalidSkin)?;
    let pack_hint = match payload.get("h") {
        None => None,
        Some(Value::String(hint)) if pack_hint_ok(hint) => Some(hint.clone()),
        Some(_) => {
            return Err(ThemeCodeError::InvalidSkin(vec!["the theme pack name in this code is not allowed".into()]));
        }
    };
    Ok((SharedLook { skin: named_for(skin, &shell), options, pack_hint }, false))
}

/// The name, colours and picture of a removed shell's code, laid over the
/// shell `now` that took its place. `None` when they don't make a good skin.
fn removed_shell_skin(now: &str, patch: &Value) -> Option<SkinV1> {
    let mut patch = lengthen(patch)?;
    patch.as_object_mut()?.retain(|field, _| matches!(field.as_str(), "name" | "colors" | "wallpaper"));
    let base = safe_skin(now);
    let mut json = serde_json::to_value(&base).ok()?;
    merge(&mut json, &patch);
    let skin: SkinV1 = serde_json::from_value(json).ok()?;
    validate_skin(&skin).ok()?;
    Some(named_for(skin, &find_shell(now)?))
}

/// A shared look without a name of its own gets "<Shell> (shared)".
fn named_for(mut skin: SkinV1, shell: &ShellInfo) -> SkinV1 {
    if skin.name == shell.name {
        skin.name = format!("{} (shared)", shell.name).chars().take(40).collect();
    }
    skin
}

/// The corrections every code gets, whatever its version.
fn make_safe(mut look: SharedLook) -> ReadCode {
    let mut notes = Vec::new();
    if matches!(look.skin.wallpaper.parse_ref(), Some(WallpaperRef::User(_))) {
        look.skin.wallpaper = safe_skin(&look.skin.shell).wallpaper;
        notes.push(PICTURE_NOTE.to_string());
    }
    if raise_contrast(&mut look.skin.colors) {
        notes.push(CONTRAST_NOTE.to_string());
    }
    ReadCode { look, notes }
}

fn no_such_shell(shell: &str) -> ThemeCodeError {
    let shown: String = shell.chars().filter(|c| !c.is_control()).take(24).collect();
    ThemeCodeError::InvalidSkin(vec![format!("this Tenfoot has no look called \"{shown}\"")])
}

fn unknown_parts() -> ThemeCodeError {
    ThemeCodeError::InvalidSkin(vec!["it has settings this Tenfoot does not know".into()])
}

fn invalid(e: &serde_json::Error) -> ThemeCodeError {
    ThemeCodeError::InvalidSkin(vec![plain_error(e)])
}

/// A skin as JSON without `version` and `shell` (the code carries those elsewhere).
fn skin_value(skin: &SkinV1) -> Value {
    strip(serde_json::to_value(skin).unwrap_or(Value::Null))
}

fn strip(mut value: Value) -> Value {
    if let Value::Object(map) = &mut value {
        map.remove("version");
        map.remove("shell");
    }
    value
}

/// The skin's field names and the short names a code uses for them. Every
/// field of `SkinV1` but `version` and `shell` (which a patch may not change);
/// the names inside `shellTokens` are the shell's own and stay as they are.
const SHORT_NAMES: [(&str, &str); 34] = [
    ("name", "n"),
    ("colors", "c"),
    ("fonts", "f"),
    ("textScale", "t"),
    ("radii", "r"),
    ("wallpaper", "w"),
    ("sounds", "z"),
    ("motion", "m"),
    ("shellTokens", "k"),
    ("background", "bg"),
    ("surface", "sf"),
    ("surfaceStrong", "ss"),
    ("text", "tx"),
    ("textMuted", "tm"),
    ("accent", "ac"),
    ("onAccent", "oa"),
    ("focus", "fo"),
    ("focusInner", "fi"),
    ("scrim", "sc"),
    ("warning", "wa"),
    ("selected", "se"),
    ("onSelected", "os"),
    ("body", "b"),
    ("display", "d"),
    ("tile", "ti"),
    ("card", "ca"),
    ("dock", "do"),
    ("ref", "rf"),
    ("enabled", "en"),
    ("pack", "pk"),
    ("focusMs", "fm"),
    ("screenMs", "sm"),
    ("focusScale", "fs"),
    ("shadows", "sh"),
];

/// A patch with the short names. Every patch the encoder makes is of a
/// `SkinV1`, so every name has a short one.
fn shorten(value: Value) -> Value {
    rename(value, true).unwrap_or(Value::Null)
}

/// A patch with the skin's own names; `None` if it uses a name a code may not.
fn lengthen(value: &Value) -> Option<Value> {
    rename(value.clone(), false)
}

fn rename(value: Value, to_short: bool) -> Option<Value> {
    let Value::Object(map) = value else { return Some(value) };
    let mut out = Map::new();
    for (key, inner) in map {
        let (long, short) = SHORT_NAMES.iter().find(|(l, s)| key == if to_short { *l } else { *s })?;
        // The names inside shellTokens are the shell's own.
        let inner = if *long == "shellTokens" { inner } else { rename(inner, to_short)? };
        out.insert(if to_short { short } else { long }.to_string(), inner);
    }
    Some(Value::Object(out))
}

/// Whether two JSON values have the same object keys at every level.
fn same_fields(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Object(a), Value::Object(b)) => {
            a.len() == b.len() && a.iter().all(|(k, v)| b.get(k).is_some_and(|w| same_fields(v, w)))
        }
        (Value::Object(_), _) | (_, Value::Object(_)) => false,
        _ => true,
    }
}

/// The JSON merge patch (RFC 7386) that turns `base` into `now`; `None` if they are the same.
fn diff(base: &Value, now: &Value) -> Option<Value> {
    match (base, now) {
        (Value::Object(a), Value::Object(b)) => {
            let mut out = Map::new();
            for (key, value) in b {
                match a.get(key) {
                    Some(old) => {
                        if let Some(d) = diff(old, value) {
                            out.insert(key.clone(), d);
                        }
                    }
                    None => {
                        out.insert(key.clone(), value.clone());
                    }
                }
            }
            for key in a.keys().filter(|k| !b.contains_key(*k)) {
                out.insert(key.clone(), Value::Null);
            }
            (!out.is_empty()).then_some(Value::Object(out))
        }
        _ => (base != now).then(|| now.clone()),
    }
}

/// Applies a JSON merge patch (RFC 7386).
fn merge(target: &mut Value, patch: &Value) {
    let Value::Object(patch) = patch else {
        *target = patch.clone();
        return;
    };
    if !target.is_object() {
        *target = Value::Object(Map::new());
    }
    let Value::Object(map) = target else { return };
    for (key, value) in patch {
        if value.is_null() {
            map.remove(key);
        } else {
            merge(map.entry(key.clone()).or_insert(Value::Null), value);
        }
    }
}

/// Crockford's base32 alphabet: no I, L, O or U.
const ALPHABET: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";

fn base32_encode(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 8 / 5 + 1);
    let (mut buffer, mut bits) = (0u32, 0u32);
    for &b in bytes {
        buffer = (buffer << 8) | u32::from(b);
        bits += 8;
        while bits >= 5 {
            bits -= 5;
            out.push(ALPHABET[((buffer >> bits) & 31) as usize] as char);
        }
        buffer &= (1 << bits) - 1;
    }
    if bits > 0 {
        out.push(ALPHABET[((buffer << (5 - bits)) & 31) as usize] as char);
    }
    out
}

/// Reads base32, any case, skipping dashes. `None` on any other character or
/// on left-over bits that are not zero.
fn base32_decode(text: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(text.len() * 5 / 8);
    let (mut buffer, mut bits) = (0u32, 0u32);
    for c in text.bytes().filter(|&c| c != b'-') {
        let value = match c.to_ascii_uppercase() {
            b'O' => 0,
            b'I' | b'L' => 1,
            c => ALPHABET.iter().position(|&a| a == c)? as u32,
        };
        buffer = (buffer << 5) | value;
        bits += 5;
        if bits >= 8 {
            bits -= 8;
            out.push((buffer >> bits) as u8);
            buffer &= (1 << bits) - 1;
        }
    }
    (bits < 5 && buffer == 0).then_some(out)
}

/// A `TVL2-` code of any JSON, checksum and all (tests only).
#[cfg(test)]
pub(crate) fn test_code(json: &[u8]) -> String {
    let mut bytes = vec![RAW];
    bytes.extend_from_slice(json);
    bytes.extend_from_slice(&crc32fast::hash(json).to_be_bytes());
    format!("TVL2-{}", base32_encode(&bytes))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::skin::HexColor;
    use crate::theme::contrast::meets_floor;
    use crate::theme::shells::{default_skin, shells};
    use proptest::prelude::*;

    fn look(shell: &str) -> SharedLook {
        SharedLook { skin: safe_skin(shell), options: BTreeMap::new(), pack_hint: None }
    }

    fn json_code(json: &[u8]) -> String {
        test_code(json)
    }

    #[test]
    fn a_shell_as_it_comes_is_a_short_code() {
        for shell in shells() {
            let code = encode_look(&look(&shell.id)).unwrap();
            assert!(code.starts_with("TVL2-"), "{code}");
            assert!(code.len() < 60, "{}: {code} ({} characters)", shell.id, code.len());
            let read = read_code(&code).unwrap();
            assert_eq!(read.look.skin.shell, shell.id);
            assert!(read.notes.is_empty());
        }
    }

    #[test]
    fn a_code_from_before_a_look_changed_still_shows_that_look() {
        let old = read_code(&json_code(br#"{"s":"one-row"}"#)).unwrap().look;
        assert_eq!(old.skin.wallpaper.reference, "bundled:dusk");
        assert_eq!(old.options["weather"], "box");
        let now = read_code(&encode_look(&look("one-row")).unwrap()).unwrap().look;
        assert_eq!(now.skin.wallpaper.reference, "bundled:cat");
        assert!(now.options.is_empty());
        // And that look shares again as it is.
        let again = read_code(&encode_look(&old).unwrap()).unwrap().look;
        assert_eq!((again.skin.wallpaper, again.options), (old.skin.wallpaper, old.options));
        // Defaults from a newer Tenfoot, or for a look that never changed.
        for code in [r#"{"s":"one-row","d":2}"#, r#"{"s":"one-row","d":"1"}"#, r#"{"s":"lavender","d":1}"#] {
            assert_eq!(read_code(&json_code(code.as_bytes())), Err(unknown_parts()), "{code}");
        }
    }

    #[test]
    fn length_limits_are_exact() {
        // A pasted code wrapped in spaces up to exactly the limit still reads.
        let code = encode_look(&look("lavender")).unwrap();
        let padded = format!("{code:<width$}", width = MAX_CODE_CHARS * 2);
        assert_eq!(read_code(&padded).unwrap().look.skin.shell, "lavender");
        assert_eq!(read_code(&format!("{padded} ")), Err(ThemeCodeError::TooLong));
        // The part after the prefix: exactly the limit is read (and is damaged here), one more is too long.
        let longest = format!("TVL2-{}", "Z".repeat(MAX_CODE_CHARS));
        assert_eq!(read_code(&longest), Err(ThemeCodeError::Damaged));
        assert_eq!(read_code(&format!("{longest}Z")), Err(ThemeCodeError::TooLong));
        // Deflated JSON of exactly the largest size is read (and here is not an object).
        let deflated = |json: &[u8]| {
            let mut e = DeflateEncoder::new(Vec::new(), Compression::best());
            e.write_all(json).unwrap();
            let mut bytes = vec![DEFLATE];
            bytes.extend_from_slice(&e.finish().unwrap());
            bytes.extend_from_slice(&crc32fast::hash(json).to_be_bytes());
            format!("TVL2-{}", base32_encode(&bytes))
        };
        assert_eq!(read_code(&deflated(&vec![b' '; MAX_JSON_BYTES])), Err(ThemeCodeError::Damaged));
        assert_eq!(read_code(&deflated(&vec![b' '; MAX_JSON_BYTES + 1])), Err(ThemeCodeError::TooLong));
    }

    #[test]
    fn base32_refuses_left_over_bits() {
        assert_eq!(base32_decode("00"), Some(vec![0]));
        assert_eq!(base32_decode("0"), None);
        assert_eq!(base32_decode("01"), None);
        assert_eq!(base32_decode("000"), None);
    }

    #[test]
    fn same_fields_compares_keys_at_every_level() {
        use serde_json::json;
        assert!(same_fields(&json!({"a": 1, "b": {"c": 2}}), &json!({"a": 5, "b": {"c": "x"}})));
        assert!(!same_fields(&json!({"a": 1}), &json!({"b": 1})));
        assert!(!same_fields(&json!({"a": 1}), &json!({"a": 1, "b": 2})));
        assert!(!same_fields(&json!({"a": {"b": 1}}), &json!({"a": 1})));
        assert!(!same_fields(&json!({"a": 1}), &json!({"a": {"b": 1}})));
    }

    #[test]
    fn an_unknown_shell_is_named_without_control_characters() {
        let ThemeCodeError::InvalidSkin(p) = no_such_shell("space\n\u{7}age") else { panic!() };
        assert_eq!(p, vec!["this Tenfoot has no look called \"spaceage\"".to_string()]);
    }

    #[test]
    fn my_colours_names_fit_the_name_limit() {
        assert_eq!(my_colours_name("Lavender"), "Lavender (my colors)");
        let long = my_colours_name(&"x".repeat(40));
        assert_eq!(long.chars().count(), 40);
        assert!(long.chars().all(|c| c == 'x'));
    }

    #[test]
    fn one_colour_and_one_setting_stay_short() {
        let mut l = look("lavender");
        l.skin.colors.accent = HexColor::parse("#ff8800").unwrap();
        l.skin.name = my_colours_name("Lavender");
        l.options.insert("name".into(), "on".into());
        let code = encode_look(&l).unwrap();
        assert!(code.len() < 130, "{code} ({} characters)", code.len());
        let read = read_code(&code).unwrap();
        assert_eq!(read.look.skin.colors.accent, l.skin.colors.accent);
        assert_eq!(read.look.options, l.options);
        assert_eq!(read.look.skin.name, "Lavender (shared)");
    }

    #[test]
    fn typing_is_forgiving() {
        let mut l = look("one-row");
        l.skin.name = "Grandma's blue".into();
        l.skin.colors.accent = HexColor::parse("#9cc4ff").unwrap();
        let code = encode_look(&l).unwrap();
        let read = |text: &str| read_code(text).map(|r| r.look);
        assert_eq!(read(&code.to_lowercase()), Ok(l.clone()));
        assert_eq!(read(&code.replace('-', " ").replacen(' ', "-", 1)), Ok(l.clone()));
        let body = code.strip_prefix("TVL2-").unwrap().replace('-', "");
        assert_eq!(read(&format!("tvl2-{}", body.replace('0', "o").replace('1', "l"))), Ok(l.clone()));
        assert_eq!(read(&format!("  TVL2-\n{body}\r\n")), Ok(l));
    }

    #[test]
    fn version_one_codes_still_work() {
        let mut skin = safe_skin("dock");
        skin.name = "Old code".into();
        let v1 = code::encode(&skin, None).unwrap();
        let read = read_code(&v1).unwrap();
        assert_eq!(read.look.skin, skin);
        assert!(read.look.options.is_empty());
    }

    #[test]
    fn newer_and_unknown_versions_are_refused() {
        assert_eq!(read_code("TVL3-ABCD"), Err(ThemeCodeError::NewerVersion(3)));
        assert_eq!(read_code("TVL0-ABCD"), Err(ThemeCodeError::NotACode));
        assert_eq!(read_code("hello"), Err(ThemeCodeError::NotACode));
        assert!(ThemeCodeError::NotACode.message().contains("TVL"));
    }

    #[test]
    fn damage_is_caught() {
        let mut l = look("lavender");
        l.skin.colors.accent = HexColor::parse("#33cc99").unwrap();
        let code = encode_look(&l).unwrap();
        assert_eq!(read_code(&code[..code.len() - 3]), Err(ThemeCodeError::Damaged));
        assert_eq!(read_code("TVL2-"), Err(ThemeCodeError::Damaged));
        assert_eq!(read_code("TVL2-UUUU"), Err(ThemeCodeError::Damaged));
        assert_eq!(read_code("TVL2-!!"), Err(ThemeCodeError::Damaged));
        // Not an object, or valid JSON with a wrong checksum.
        assert_eq!(read_code(&json_code(b"[1,2]")), Err(ThemeCodeError::Damaged));
        let mut bytes = vec![RAW];
        bytes.extend_from_slice(br#"{"s":"lavender"}"#);
        bytes.extend_from_slice(&[0, 0, 0, 0]);
        assert_eq!(read_code(&format!("TVL2-{}", base32_encode(&bytes))), Err(ThemeCodeError::Damaged));
    }

    #[test]
    fn strangers_are_refused() {
        let refused =
            |json: &str| matches!(read_code(&json_code(json.as_bytes())), Err(ThemeCodeError::InvalidSkin(_)));
        assert!(refused(r#"{"s":"space-age"}"#));
        assert!(refused(r#"{"s":"lavender","x":1}"#));
        assert!(refused(r#"{"s":"lavender","p":{"sparkles":true}}"#));
        assert!(refused(r##"{"s":"lavender","p":{"c":{"gl":"#ffffff"}}}"##));
        assert!(refused(r#"{"s":"lavender","p":{"shell":"one-row"}}"#));
        assert!(refused(r#"{"s":"lavender","p":{"version":2}}"#));
        assert!(refused(r#"{"s":"lavender","p":[1]}"#));
        assert!(refused(r#"{"s":"lavender","o":{"name":"purple"}}"#));
        assert!(refused(r#"{"s":"lavender","o":{"warp":"on"}}"#));
        assert!(refused(r#"{"s":"lavender","o":["on"]}"#));
        // Out of range.
        assert!(refused(r#"{"s":"lavender","p":{"t":9}}"#));
        assert!(refused(r#"{"s":"lavender","p":{"m":{"fm":900}}}"#));
        assert!(refused(r#"{"s":"lavender","p":{"c":{"tx":"red"}}}"#));
        // Paths and addresses.
        assert!(refused(r#"{"s":"lavender","p":{"w":{"rf":"user:../../secret.jpg"}}}"#));
        assert!(refused(r#"{"s":"lavender","p":{"w":{"rf":"https://example.com/a.jpg"}}}"#));
        assert!(refused(r#"{"s":"lavender","h":"../evil.zip"}"#));
        assert!(refused(r#"{"s":"lavender","p":{"f":{"b":"url(http://x)"}}}"#));
        // The message is plain.
        let err = read_code(&json_code(br#"{"s":"lavender","p":{"t":9}}"#)).unwrap_err();
        assert!(err.message().starts_with("This theme cannot be used"), "{}", err.message());
    }

    #[test]
    fn hard_to_read_colours_are_raised() {
        let code = json_code(br##"{"s":"lavender","p":{"c":{"tx":"#0a200f"}}}"##);
        let read = read_code(&code).unwrap();
        assert_eq!(read.notes, vec![CONTRAST_NOTE.to_string()]);
        assert!(meets_floor(&read.look.skin.colors));
        assert_ne!(read.look.skin.colors.text.as_str(), "#0a200f");
    }

    /// Big & Clear, Reactor, Meadow and Marquee were removed (9 December
    /// 2026): a code made for one of them, version 1 or 2, still reads, as
    /// the Dock's own look, and says so. Never an error.
    #[test]
    fn a_code_for_a_removed_look_reads_as_the_dock() {
        let v2: [&[u8]; 4] = [
            br#"{"s":"reactor"}"#,
            br#"{"s":"reactor","o":{"glow":"off"}}"#,
            br##"{"s":"meadow","p":{"c":{"ac":"#5b2a86"}}}"##,
            br#"{"s":"big-clear","p":{"t":1.5}}"#,
        ];
        let mut codes: Vec<String> = v2.iter().map(|json| json_code(json)).collect();
        // Version 1: the whole skin, made for Reactor.
        let mut skin = safe_skin("dock");
        skin.shell = "reactor".into();
        skin.name = "Old reactor".into();
        skin.shell_tokens.clear();
        let json = serde_json::to_vec(&code::ThemeCodePayload { skin, pack_hint: None }).unwrap();
        let mut e = DeflateEncoder::new(Vec::new(), Compression::best());
        e.write_all(&json).unwrap();
        codes.push(format!(
            "TVL1-{}-{:08x}",
            base64::Engine::encode(&base64::engine::general_purpose::URL_SAFE_NO_PAD, e.finish().unwrap()),
            crc32fast::hash(&json)
        ));
        for code in codes {
            let read = read_code(&code).unwrap_or_else(|e| panic!("{code}: {e:?}"));
            assert_eq!(read.look.skin, safe_skin("dock"), "{code}");
            assert!(read.look.options.is_empty() && read.look.pack_hint.is_none());
            assert_eq!(read.notes, vec![REMOVED_NOTE.to_string()]);
        }
    }

    /// Codes shared from the Living Room are the most common ones: the colours
    /// in them show on the Dock.
    #[test]
    fn a_living_room_code_brings_its_colors_to_the_dock() {
        let code = json_code(
            br##"{"s":"living-room","p":{"n":"Sea","c":{"ac":"#7fb2ff"},"k":{"tileWidth":"20rem"}},"o":{"row-names":"hide"}}"##,
        );
        let read = read_code(&code).unwrap();
        assert_eq!((read.look.skin.shell.as_str(), read.look.skin.name.as_str()), ("dock", "Sea"));
        assert_eq!(read.look.skin.colors.accent.to_string(), "#7fb2ff");
        assert_eq!(read.look.skin.radii, safe_skin("dock").radii);
        assert!(read.look.options.is_empty());
        assert_eq!(read.notes, vec![REMOVED_NOTE.to_string()]);
        // Broken colours: the Dock's own look, never an error.
        let bad = read_code(&json_code(br##"{"s":"living-room","p":{"c":{"ac":"red"}}}"##)).unwrap();
        assert_eq!(bad.look.skin, safe_skin("dock"));
    }

    #[test]
    fn someone_elses_picture_falls_back() {
        let code = json_code(br#"{"s":"dock","p":{"w":{"rf":"user:holiday.jpg"}}}"#);
        let read = read_code(&code).unwrap();
        assert_eq!(read.notes, vec![PICTURE_NOTE.to_string()]);
        assert_eq!(read.look.skin.wallpaper, safe_skin("dock").wallpaper);
    }

    #[test]
    fn a_small_code_cannot_inflate_into_a_huge_one() {
        let json = vec![b' '; MAX_JSON_BYTES * 4];
        let mut e = DeflateEncoder::new(Vec::new(), Compression::best());
        e.write_all(&json).unwrap();
        let mut bytes = vec![DEFLATE];
        bytes.extend(e.finish().unwrap());
        bytes.extend_from_slice(&crc32fast::hash(&json).to_be_bytes());
        let code = format!("TVL2-{}", base32_encode(&bytes));
        assert!(code.len() < 1_000);
        assert_eq!(read_code(&code), Err(ThemeCodeError::TooLong));
    }

    #[test]
    fn merge_patch_round_trips() {
        let a = serde_json::json!({"a": 1, "b": {"c": 2, "d": 3}, "e": 4});
        let b = serde_json::json!({"a": 1, "b": {"c": 5}, "f": [1]});
        let patch = diff(&a, &b).unwrap();
        let mut c = a.clone();
        merge(&mut c, &patch);
        assert_eq!(c, b);
        assert_eq!(diff(&a, &a), None);
    }

    fn colour() -> impl Strategy<Value = HexColor> {
        any::<(u8, u8, u8)>().prop_map(|(r, g, b)| HexColor::parse(&format!("#{r:02x}{g:02x}{b:02x}")).unwrap())
    }

    fn any_look() -> impl Strategy<Value = SharedLook> {
        let ids: Vec<String> = shells().into_iter().map(|s| s.id).collect();
        (
            proptest::sample::select(ids),
            proptest::collection::vec(proptest::option::of(colour()), 13),
            proptest::sample::select(vec![1.0, 1.25, 1.5, 1.75, 2.0]),
            0.0..=4.0f64,
            "[A-Za-z0-9' ]{1,30}",
            any::<u32>(),
            proptest::option::of("[a-z0-9-]{1,20}\\.zip"),
        )
            .prop_map(|(shell, colours, scale, radius, name, pick, hint)| {
                let info = find_shell(&shell).unwrap();
                let mut skin = safe_skin(&shell);
                let roles = &mut skin.colors;
                let slots = [
                    &mut roles.background,
                    &mut roles.surface,
                    &mut roles.surface_strong,
                    &mut roles.text,
                    &mut roles.text_muted,
                    &mut roles.accent,
                    &mut roles.on_accent,
                    &mut roles.focus,
                    &mut roles.focus_inner,
                    &mut roles.scrim,
                    &mut roles.warning,
                    &mut roles.selected,
                    &mut roles.on_selected,
                ];
                for (slot, c) in slots.into_iter().zip(colours) {
                    if let Some(c) = c {
                        *slot = c;
                    }
                }
                skin.text_scale = scale;
                skin.radii.card = (radius * 10.0).round() / 10.0;
                if !name.trim().is_empty() {
                    skin.name = name;
                }
                let options = info
                    .options
                    .iter()
                    .map(|o| (o.id.clone(), o.choices[pick as usize % o.choices.len()].0.clone()))
                    .collect();
                SharedLook { skin, options, pack_hint: hint }
            })
    }

    proptest! {
        /// Encode then read gives the same look back, with the contrast
        /// raised exactly as `raise_contrast` would.
        #[test]
        fn round_trip(l in any_look()) {
            let code = encode_look(&l).unwrap();
            prop_assert!(code.len() <= MAX_CODE_CHARS);
            let read = read_code(&code).unwrap();
            let mut want = l.clone();
            let raised = raise_contrast(&mut want.skin.colors);
            want.options.retain(|k, v| find_shell(&want.skin.shell).unwrap().option(k).unwrap().default_value() != v);
            if want.skin.name == find_shell(&want.skin.shell).unwrap().name {
                want.skin.name = format!("{} (shared)", want.skin.name);
            }
            prop_assert_eq!(read.notes.contains(&CONTRAST_NOTE.to_string()), raised);
            prop_assert!(meets_floor(&read.look.skin.colors));
            prop_assert_eq!(read.look, want);
        }

        /// Any text at all: an error or a look, never a panic.
        #[test]
        fn any_text_never_panics(text in "\\PC{0,300}") {
            let _ = read_code(&text);
        }

        /// Anything after the prefix, in the code's own alphabet.
        #[test]
        fn any_body_never_panics(body in "[0-9A-Za-z-]{0,400}") {
            let _ = read_code(&format!("TVL2-{body}"));
            let _ = read_code(&format!("TVL1-{body}"));
        }

        /// Any bytes with a good checksum: still an error or a valid, safe look.
        #[test]
        fn any_json_never_panics(json in proptest::collection::vec(any::<u8>(), 0..300), deflated in any::<bool>()) {
            let form = if deflated { DEFLATE } else { RAW };
            let mut bytes = vec![form];
            bytes.extend_from_slice(&json);
            bytes.extend_from_slice(&crc32fast::hash(&json).to_be_bytes());
            if let Ok(read) = read_code(&format!("TVL2-{}", base32_encode(&bytes))) {
                prop_assert!(validate_skin(&read.look.skin).is_ok());
                prop_assert!(meets_floor(&read.look.skin.colors));
            }
        }

        /// Damage to a good code is caught, or reads as the same look.
        #[test]
        fn damage_never_changes_the_look(l in any_look(), at in any::<usize>(), c in proptest::sample::select(ALPHABET.to_vec())) {
            let code = encode_look(&l).unwrap();
            let good = read_code(&code).unwrap().look;
            let mut bytes = code.into_bytes();
            let i = 5 + at % (bytes.len() - 5);
            bytes[i] = c;
            if let Ok(read) = read_code(&String::from_utf8(bytes).unwrap()) {
                prop_assert_eq!(read.look, good);
            }
        }

        #[test]
        fn base32_round_trips(bytes in proptest::collection::vec(any::<u8>(), 0..100)) {
            prop_assert_eq!(base32_decode(&base32_encode(&bytes)), Some(bytes));
        }
    }

    #[test]
    fn default_skins_exist_for_every_shell() {
        for shell in shells() {
            assert!(default_skin(&shell.id).is_some());
        }
    }
}
