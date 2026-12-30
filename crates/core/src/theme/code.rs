//! Theme codes version 1 (docs/contracts.md §2): `TVL1-<base64url(deflate(JSON))>-<crc32>`.
//! Still read; new codes are the shorter `TVL2-` of [`super::share`].
//!
//! The JSON is a [`ThemeCodePayload`]; the checksum is the CRC-32 (IEEE) of the
//! uncompressed JSON as 8 lower-case hex digits. Deflate is raw (RFC 1951, no
//! zlib header) and base64url has no padding. A code carries no images.

use std::io::{Read, Write};

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use flate2::Compression;
use flate2::read::DeflateDecoder;
use flate2::write::DeflateEncoder;

pub use crate::skin::theme_code::{MAX_CODE_CHARS, MAX_JSON_BYTES, PREFIX, ThemeCodeError, ThemeCodePayload};
use crate::skin::{SKIN_VERSION, SkinV1};

use super::shells::{current_skin, replacement, safe_skin, validate_skin};

/// The format version in [`PREFIX`].
const CODE_VERSION: u32 = 1;

/// Turns a skin into a theme code. Fails only if the skin is invalid or the
/// code would be longer than a code may be.
pub fn encode(skin: &SkinV1, pack_hint: Option<&str>) -> Result<String, ThemeCodeError> {
    validate_skin(skin).map_err(ThemeCodeError::InvalidSkin)?;
    if let Some(hint) = pack_hint {
        check_pack_hint(hint).map_err(|p| ThemeCodeError::InvalidSkin(vec![p]))?;
    }
    let payload = ThemeCodePayload { skin: skin.clone(), pack_hint: pack_hint.map(str::to_owned) };
    let json = serde_json::to_vec(&payload).map_err(|e| ThemeCodeError::InvalidSkin(vec![e.to_string()]))?;
    if json.len() > MAX_JSON_BYTES {
        return Err(ThemeCodeError::TooLong);
    }
    let mut deflate = DeflateEncoder::new(Vec::new(), Compression::best());
    // Writing to a Vec cannot fail.
    let compressed = deflate.write_all(&json).and_then(|()| deflate.finish()).map_err(|_| ThemeCodeError::TooLong)?;
    let code = format!("{PREFIX}-{}-{:08x}", URL_SAFE_NO_PAD.encode(compressed), crc32fast::hash(&json));
    if code.len() > MAX_CODE_CHARS {
        return Err(ThemeCodeError::TooLong);
    }
    Ok(code)
}

/// What a good version 1 code holds.
#[derive(Debug, PartialEq)]
pub enum Decoded {
    Payload(Box<ThemeCodePayload>),
    /// A skin for a shell Tenfoot no longer has, as the shell that took its
    /// place shows it (`shells::current_skin`).
    RemovedShell(Box<SkinV1>),
}

/// Reads a pasted theme code. Spaces and line breaks (from wrapped text) are
/// ignored; anything else wrong gives one [`ThemeCodeError`], never a panic.
/// A code for a removed shell is refused here; [`decode_any`] tells it apart.
pub fn decode(text: &str) -> Result<ThemeCodePayload, ThemeCodeError> {
    match decode_any(text)? {
        Decoded::Payload(payload) => Ok(*payload),
        Decoded::RemovedShell(_) => {
            Err(ThemeCodeError::InvalidSkin(vec!["this code is for a look Tenfoot no longer has".into()]))
        }
    }
}

/// [`decode`], with a code for a removed shell as [`Decoded::RemovedShell`].
pub fn decode_any(text: &str) -> Result<Decoded, ThemeCodeError> {
    // Fail fast on a pasted novel before doing any work on it. Letters are
    // counted, as the on-screen keyboard counts them (a letter is at most 4
    // bytes, so the byte check first only skips counting a huge paste).
    if text.len() > MAX_CODE_CHARS * 2 * 4 || text.chars().count() > MAX_CODE_CHARS * 2 {
        return Err(ThemeCodeError::TooLong);
    }
    let code: String = text.chars().filter(|c| !c.is_whitespace()).collect();
    let rest = strip_prefix(&code)?;
    if code.chars().count() > MAX_CODE_CHARS {
        return Err(ThemeCodeError::TooLong);
    }
    // base64url uses '-' itself, so the checksum is whatever follows the last '-'.
    let (body, checksum) = rest.rsplit_once('-').ok_or(ThemeCodeError::Damaged)?;
    if checksum.len() != 8 || !checksum.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(ThemeCodeError::Damaged);
    }
    let expected = u32::from_str_radix(checksum, 16).map_err(|_| ThemeCodeError::Damaged)?;
    let compressed = URL_SAFE_NO_PAD.decode(body).map_err(|_| ThemeCodeError::Damaged)?;

    let mut json = Vec::new();
    let limit = MAX_JSON_BYTES as u64 + 1;
    DeflateDecoder::new(compressed.as_slice())
        .take(limit)
        .read_to_end(&mut json)
        .map_err(|_| ThemeCodeError::Damaged)?;
    if json.len() > MAX_JSON_BYTES {
        return Err(ThemeCodeError::TooLong);
    }
    if crc32fast::hash(&json) != expected {
        return Err(ThemeCodeError::Damaged);
    }

    // A skin from a newer launcher is reported as such, before its fields are checked.
    let value: serde_json::Value = serde_json::from_slice(&json).map_err(|_| ThemeCodeError::Damaged)?;
    if let Some(v) = value.pointer("/skin/version").and_then(serde_json::Value::as_u64)
        && v > u64::from(SKIN_VERSION)
    {
        return Err(ThemeCodeError::NewerVersion(u32::try_from(v).unwrap_or(u32::MAX)));
    }
    if let Some((now, keeps_colors)) =
        value.pointer("/skin/shell").and_then(serde_json::Value::as_str).and_then(replacement)
    {
        // Its own colours only when they are good ones: never an error.
        let own = serde_json::from_value::<ThemeCodePayload>(value)
            .ok()
            .filter(|_| keeps_colors)
            .map(|p| current_skin(p.skin))
            .filter(|s| validate_skin(s).is_ok());
        return Ok(Decoded::RemovedShell(Box::new(own.unwrap_or_else(|| safe_skin(now)))));
    }
    let payload: ThemeCodePayload =
        serde_json::from_value(value).map_err(|e| ThemeCodeError::InvalidSkin(vec![plain_serde(&e)]))?;
    validate_skin(&payload.skin).map_err(ThemeCodeError::InvalidSkin)?;
    if let Some(hint) = &payload.pack_hint {
        check_pack_hint(hint).map_err(|p| ThemeCodeError::InvalidSkin(vec![p]))?;
    }
    Ok(Decoded::Payload(Box::new(payload)))
}

/// `TVL<n>-` with `n` the format version 1; returns what follows it.
fn strip_prefix(code: &str) -> Result<&str, ThemeCodeError> {
    match split_version(code)? {
        (CODE_VERSION, rest) => Ok(rest),
        (v, _) if v > CODE_VERSION => Err(ThemeCodeError::NewerVersion(v)),
        _ => Err(ThemeCodeError::NotACode),
    }
}

/// `TVL<n>-...`: the format version `n` and what follows the dash.
pub(crate) fn split_version(code: &str) -> Result<(u32, &str), ThemeCodeError> {
    let tvl = code.get(..3).filter(|p| p.eq_ignore_ascii_case("TVL")).ok_or(ThemeCodeError::NotACode)?;
    let after = &code[tvl.len()..];
    let digits = after.bytes().take_while(u8::is_ascii_digit).count();
    if digits == 0 || digits > 6 || after.as_bytes().get(digits) != Some(&b'-') {
        return Err(ThemeCodeError::NotACode);
    }
    let version: u32 = after[..digits].parse().map_err(|_| ThemeCodeError::NotACode)?;
    if version == 0 {
        return Err(ThemeCodeError::NotACode);
    }
    Ok((version, &after[digits + 1..]))
}

/// A pack hint is a file name, never a path or an address.
pub(crate) fn pack_hint_ok(hint: &str) -> bool {
    check_pack_hint(hint).is_ok()
}

/// serde's message, for the TV.
pub(crate) fn plain_error(e: &serde_json::Error) -> String {
    plain_serde(e)
}

/// A pack hint is a file name, never a path or an address.
fn check_pack_hint(hint: &str) -> Result<(), String> {
    let ok = (1..=80).contains(&hint.len())
        && hint.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | ' '))
        && !hint.starts_with('.')
        && !hint.contains("..");
    if ok { Ok(()) } else { Err(format!("the theme pack name \"{hint}\" is not allowed")) }
}

/// serde's message without the line and column, which mean nothing on a TV.
fn plain_serde(e: &serde_json::Error) -> String {
    let text = e.to_string();
    match text.find(" at line ") {
        Some(i) => text[..i].to_string(),
        None => text,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::skin::HexColor;
    use crate::theme::shells::safe_skin;

    fn skin() -> SkinV1 {
        let mut s = safe_skin("one-row");
        s.name = "Grandma's blue".into();
        s.colors.accent = HexColor::parse("#7fb2ff").unwrap();
        s.shell_tokens.insert("weatherWidth".into(), "10rem".into());
        s
    }

    /// Builds a code from raw JSON, so tests can make codes the encoder refuses.
    fn raw_code(prefix: &str, json: &[u8]) -> String {
        let mut e = DeflateEncoder::new(Vec::new(), Compression::default());
        e.write_all(json).unwrap();
        format!("{prefix}-{}-{:08x}", URL_SAFE_NO_PAD.encode(e.finish().unwrap()), crc32fast::hash(json))
    }

    #[test]
    fn round_trip() {
        let code = encode(&skin(), Some("blue-hills.zip")).unwrap();
        assert!(code.starts_with("TVL1-"), "{code}");
        assert!(code.len() < 1_200, "codes stay short enough to paste: {}", code.len());
        let back = decode(&code).unwrap();
        assert_eq!(back.skin, skin());
        assert_eq!(back.pack_hint.as_deref(), Some("blue-hills.zip"));
        // Every built-in shell's default skin round-trips too.
        for shell in crate::theme::shells::shells() {
            let s = safe_skin(&shell.id);
            assert_eq!(decode(&encode(&s, None).unwrap()).unwrap().skin, s);
        }
    }

    #[test]
    fn checksum_is_crc32_of_the_json() {
        let code = encode(&skin(), None).unwrap();
        let json = serde_json::to_vec(&ThemeCodePayload { skin: skin(), pack_hint: None }).unwrap();
        assert!(code.ends_with(&format!("-{:08x}", crc32fast::hash(&json))));
    }

    #[test]
    fn whitespace_and_line_breaks_are_ignored() {
        let code = encode(&skin(), None).unwrap();
        let wrapped: String = code
            .chars()
            .enumerate()
            .flat_map(|(i, c)| if i % 40 == 39 { vec![c, '\n', ' '] } else { vec![c] })
            .collect();
        assert_eq!(decode(&format!("  {wrapped}\r\n")).unwrap().skin, skin());
        assert_eq!(decode(&code.replacen("TVL1", "tvl1", 1)).unwrap().skin, skin());
    }

    #[test]
    fn not_a_code() {
        // A version of more than six digits is not a version.
        for text in [
            "",
            "hello",
            "TVL",
            "TVL-abc-12345678",
            "TVLx-abc",
            "TVL0-abc-12345678",
            "XYZ1-abc-00000000",
            "TVL1234567-abc-00000000",
            "TVL1abc-00000000",
        ] {
            assert_eq!(decode(text), Err(ThemeCodeError::NotACode), "{text:?}");
        }
        // Six digits are still a version.
        assert_eq!(decode("TVL123456-abc-00000000"), Err(ThemeCodeError::NewerVersion(123_456)));
    }

    #[test]
    fn pack_hints_are_plain_file_names() {
        for good in ["blue-hills.zip", "My pack_2.zip", "x", &"x".repeat(80)] {
            assert!(pack_hint_ok(good), "{good:?}");
        }
        for bad in ["", &"x".repeat(81), "a/b", "C:x", ".hidden", "a..b", "../../evil.zip", "http://x"] {
            assert!(!pack_hint_ok(bad), "{bad:?}");
        }
    }

    #[test]
    fn serde_messages_lose_their_line_numbers() {
        let e = serde_json::from_str::<u32>("x").unwrap_err();
        assert!(e.to_string().contains(" at line "), "{e}");
        assert_eq!(plain_error(&e), "expected value");
        let e = serde_json::from_value::<u32>(serde_json::json!("x")).unwrap_err();
        assert_eq!(plain_error(&e), e.to_string());
        assert!(!plain_error(&e).is_empty());
    }

    #[test]
    fn newer_versions_fail_cleanly() {
        assert_eq!(decode("TVL2-abcdef-12345678"), Err(ThemeCodeError::NewerVersion(2)));
        assert_eq!(decode("TVL17-x"), Err(ThemeCodeError::NewerVersion(17)));
        // The prefix is current but the skin inside is newer.
        let mut value = serde_json::to_value(ThemeCodePayload { skin: skin(), pack_hint: None }).unwrap();
        value["skin"]["version"] = 3.into();
        value["skin"]["sparkles"] = true.into();
        let code = raw_code("TVL1", &serde_json::to_vec(&value).unwrap());
        assert_eq!(decode(&code), Err(ThemeCodeError::NewerVersion(3)));
        assert!(ThemeCodeError::NewerVersion(3).message().contains("Update the launcher"));
    }

    #[test]
    fn too_long() {
        assert_eq!(decode(&"A".repeat(MAX_CODE_CHARS * 3)), Err(ThemeCodeError::TooLong));
        assert_eq!(decode(&format!("TVL1-{}-00000000", "A".repeat(MAX_CODE_CHARS))), Err(ThemeCodeError::TooLong));
        // A small code that inflates past the JSON limit (zip-bomb guard).
        let bomb = raw_code("TVL1", &vec![b' '; MAX_JSON_BYTES * 4]);
        assert!(bomb.len() < 1_000);
        assert_eq!(decode(&bomb), Err(ThemeCodeError::TooLong));
        // Mutation testing (docs/testing/mutants.md): a code wrapped in spaces
        // up to exactly the pasted-text limit still reads.
        let code = encode(&skin(), None).unwrap();
        let padded = format!("{code:<width$}", width = MAX_CODE_CHARS * 2);
        assert_eq!(padded.len(), MAX_CODE_CHARS * 2);
        assert_eq!(decode(&padded).unwrap().skin, skin());
        assert_eq!(decode(&format!("{padded} ")), Err(ThemeCodeError::TooLong));
        // A code of exactly the longest length is read (and here found damaged).
        let longest = format!("TVL1-{}-00000000", "A".repeat(MAX_CODE_CHARS - 14));
        assert_eq!(longest.len(), MAX_CODE_CHARS);
        assert_eq!(decode(&longest), Err(ThemeCodeError::Damaged));
        // JSON of exactly the largest size is read (and here is not JSON).
        assert_eq!(decode(&raw_code("TVL1", &vec![b' '; MAX_JSON_BYTES])), Err(ThemeCodeError::Damaged));
        // Letters are counted, not bytes, as the on-screen keyboard counts
        // them (review of 12 December, fixes #9): text that is not a code is
        // not called too long just for having accented letters.
        assert_eq!(decode(&"é".repeat(MAX_CODE_CHARS / 2 + 10)), Err(ThemeCodeError::NotACode));
        assert_eq!(decode(&"é".repeat(MAX_CODE_CHARS * 2)), Err(ThemeCodeError::NotACode));
        assert_eq!(decode(&"é".repeat(MAX_CODE_CHARS * 2 + 1)), Err(ThemeCodeError::TooLong));
        // A checksum must be exactly eight hex digits, even when a ninth keeps its value.
        let (body, sum) = code.rsplit_once('-').unwrap();
        assert_eq!(decode(&format!("{body}-0{sum}")), Err(ThemeCodeError::Damaged));
    }

    #[test]
    fn damaged_codes() {
        let code = encode(&skin(), None).unwrap();
        // Cut short, a character changed, checksum missing or wrong.
        assert_eq!(decode(&code[..code.len() / 2]), Err(ThemeCodeError::Damaged));
        assert_eq!(decode(&code[..code.len() - 9]), Err(ThemeCodeError::Damaged));
        assert_eq!(decode("TVL1-"), Err(ThemeCodeError::Damaged));
        assert_eq!(decode("TVL1-abc"), Err(ThemeCodeError::Damaged));
        let mut wrong_sum = code.clone();
        wrong_sum.replace_range(code.len() - 1.., if code.ends_with('0') { "1" } else { "0" });
        assert_eq!(decode(&wrong_sum), Err(ThemeCodeError::Damaged));
        assert_eq!(decode("TVL1-!!!!-00000000"), Err(ThemeCodeError::Damaged));
        // Valid deflate, valid checksum, but not JSON.
        assert_eq!(decode(&raw_code("TVL1", b"not json")), Err(ThemeCodeError::Damaged));
    }

    #[test]
    fn invalid_skins_are_explained() {
        let mut bad = skin();
        bad.motion.focus_ms = 900;
        bad.shell_tokens.insert("evil".into(), "url(http://x)".into());
        let value = serde_json::to_value(ThemeCodePayload { skin: bad, pack_hint: None }).unwrap();
        let err = decode(&raw_code("TVL1", &serde_json::to_vec(&value).unwrap())).unwrap_err();
        let ThemeCodeError::InvalidSkin(problems) = &err else { panic!("{err:?}") };
        assert_eq!(problems.len(), 2, "{problems:?}");
        assert!(err.message().starts_with("This theme cannot be used"));
        // Wrong shape: no line numbers in the message.
        let err = decode(&raw_code("TVL1", br#"{"skin":{"version":1}}"#)).unwrap_err();
        assert!(matches!(&err, ThemeCodeError::InvalidSkin(p) if !p[0].contains("line")), "{err:?}");
        // An unsafe pack hint.
        let value = serde_json::json!({ "skin": skin(), "packHint": "../../evil.zip" });
        assert!(matches!(decode(&raw_code("TVL1", value.to_string().as_bytes())), Err(ThemeCodeError::InvalidSkin(_))));
        // The encoder refuses the same things.
        let mut bad = skin();
        bad.text_scale = 9.0;
        assert!(matches!(encode(&bad, None), Err(ThemeCodeError::InvalidSkin(_))));
    }

    /// Fuzz-ish: random edits of a good code never panic and never decode to a
    /// different skin (the checksum catches them).
    #[test]
    fn random_damage_never_panics() {
        let code = encode(&skin(), None).unwrap();
        let alphabet = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
        let mut seed = 0x2545_f491_u64;
        let mut next = move || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };
        for _ in 0..3_000 {
            let mut bytes = code.clone().into_bytes();
            let edits = 1 + next() % 4;
            for _ in 0..edits {
                let at = (next() as usize) % bytes.len();
                match next() % 3 {
                    0 => bytes[at] = alphabet[(next() as usize) % alphabet.len()],
                    1 => {
                        bytes.remove(at);
                    }
                    _ => bytes.insert(at, alphabet[(next() as usize) % alphabet.len()]),
                }
            }
            let text = String::from_utf8(bytes).unwrap();
            if let Ok(payload) = decode(&text) {
                assert_eq!(payload.skin, skin(), "a damaged code decoded to another skin: {text}");
            }
        }
        // Random garbage after a valid prefix.
        for len in 0..200 {
            let body: String = (0..len).map(|_| alphabet[(next() as usize) % alphabet.len()] as char).collect();
            let _ = decode(&format!("TVL1-{body}"));
        }
    }
}
