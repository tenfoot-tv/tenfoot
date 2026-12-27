//! Voice to text (owner, 7 December 2026; docs/plan-amendments.md "Voice to text").
//!
//! What both programs share: the settings in config.json (`voice`), the speech
//! model's pinned download, which microphone to use, and what a sentence means
//! outside a text field ([`interpret`]: "open YouTube", "go home", "search
//! cooking shows", "settings"). The daemon owns the microphone and the
//! recognizer (`launcherd/src/voice/`); the UI shows the state and acts on the
//! words.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::config::ConfigPaths;
use crate::protocol::MicrophoneInfo;

/// config.json `voice`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct VoiceSettings {
    /// The voice button and the keyboard's microphone key listen. Nothing is
    /// open or loaded while no one speaks either way.
    pub enabled: bool,
    /// The microphone chosen in Settings (`MicrophoneInfo::id`); `None`: picked
    /// by [`pick_microphone`].
    pub microphone: Option<String>,
}

impl Default for VoiceSettings {
    fn default() -> VoiceSettings {
        VoiceSettings { enabled: true, microphone: None }
    }
}

// ----- The speech model ---------------------------------------------------------

/// A file downloaded from one fixed address and checked against one fixed hash.
/// Nothing downloaded is ever run: the model is data the recognizer reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ModelPin {
    /// The file name in the config folder's `voice/`.
    pub file: &'static str,
    /// A fixed revision, so the bytes behind the address cannot change.
    pub url: &'static str,
    /// Lower-case hex SHA-256 of the file.
    pub sha256: &'static str,
    pub bytes: u64,
}

impl ModelPin {
    /// The size in whole megabytes, for "about N MB".
    pub fn megabytes(&self) -> u64 {
        self.bytes.div_ceil(1_000_000)
    }
}

/// whisper.cpp's English-only base model, quantized to 5 bits (MIT, from the
/// whisper.cpp project's model repository at a fixed commit). Chosen over
/// tiny.en for accuracy on the voice test; see docs/STATUS.md "Voice to text".
pub const MODEL: ModelPin = ModelPin {
    file: "ggml-base.en-q5_1.bin",
    url: "https://huggingface.co/ggerganov/whisper.cpp/resolve/5359861c739e955e79d9a303bcbc70fb988958b1/ggml-base.en-q5_1.bin",
    sha256: "4baf70dd0d7c4247ba2b81fafd9c01005ac77c2f9ef064e00dcf195d0e2fdd2f",
    bytes: 59_721_011,
};

/// `<config>/voice/`: the speech model.
pub fn voice_dir(paths: &ConfigPaths) -> PathBuf {
    paths.root.join("voice")
}

/// Where the model is (or will be) kept.
pub fn model_path(paths: &ConfigPaths, pin: &ModelPin) -> PathBuf {
    voice_dir(paths).join(pin.file)
}

/// The model is there with the right size. (The hash is checked once, when it
/// is downloaded; a later check would read 60 MB on every start.)
pub fn model_present(paths: &ConfigPaths, pin: &ModelPin) -> bool {
    std::fs::metadata(model_path(paths, pin)).is_ok_and(|m| m.is_file() && m.len() == pin.bytes)
}

/// Lower-case hex SHA-256 of everything `reader` gives.
pub fn sha256_hex(reader: &mut dyn Read) -> std::io::Result<String> {
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; 64 * 1024];
    loop {
        let n = reader.read(&mut buffer)?;
        if n == 0 {
            break;
        }
        hasher.update(&buffer[..n]);
    }
    Ok(hex(&hasher.finalize()))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Copies `body` to `dest` through a `.part` file, hashing as it goes, and
/// keeps it only when the size and the hash are the pinned ones. `progress`
/// gets (bytes so far, total); `cancel` stops it. On any failure nothing is
/// left behind.
pub fn save_verified(
    body: &mut dyn Read,
    pin: &ModelPin,
    dest: &Path,
    progress: &mut dyn FnMut(u64, u64),
    cancel: &AtomicBool,
) -> Result<(), String> {
    use std::io::Write;
    let dir = dest.parent().ok_or("the model has no folder")?;
    std::fs::create_dir_all(dir).map_err(|e| format!("the folder {} could not be made ({e})", dir.display()))?;
    let part = dest.with_extension("part");
    let result = (|| {
        let mut file = std::fs::File::create(&part).map_err(|e| format!("the download could not be saved ({e})"))?;
        let mut hasher = Sha256::new();
        let mut buffer = vec![0u8; 64 * 1024];
        let mut got: u64 = 0;
        loop {
            if cancel.load(Ordering::Relaxed) {
                return Err("The download was stopped.".to_string());
            }
            let n = body.read(&mut buffer).map_err(|e| format!("the download broke off ({e})"))?;
            if n == 0 {
                break;
            }
            got += n as u64;
            if got > pin.bytes {
                return Err("The download was larger than the speech model should be.".to_string());
            }
            hasher.update(&buffer[..n]);
            file.write_all(&buffer[..n]).map_err(|e| format!("the download could not be saved ({e})"))?;
            progress(got, pin.bytes);
        }
        file.sync_all().map_err(|e| format!("the download could not be saved ({e})"))?;
        drop(file);
        if got != pin.bytes {
            return Err("The download stopped before the end.".to_string());
        }
        if hex(&hasher.finalize()) != pin.sha256 {
            return Err("The download was not the right file, so it was thrown away.".to_string());
        }
        std::fs::rename(&part, dest).map_err(|e| format!("the model could not be put in place ({e})"))
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&part);
    }
    result
}

/// Downloads the pinned model into the config folder (a blocking call: run it
/// as a background job).
#[cfg(not(target_arch = "wasm32"))]
pub fn download_model(
    paths: &ConfigPaths,
    pin: &ModelPin,
    progress: &mut dyn FnMut(u64, u64),
    cancel: &AtomicBool,
) -> Result<PathBuf, String> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_connect(Some(std::time::Duration::from_secs(20)))
        .timeout_recv_body(Some(std::time::Duration::from_secs(60)))
        .tls_config(crate::weather::tls())
        .user_agent("tenfoot-launcher")
        .build()
        .into();
    let response = agent.get(pin.url).call().map_err(|e| format!("The speech model could not be downloaded ({e})."))?;
    let mut body = response.into_body().into_with_config().limit(pin.bytes + 1).reader();
    let dest = model_path(paths, pin);
    save_verified(&mut body, pin, &dest, progress, cancel)?;
    Ok(dest)
}

// ----- The microphone -------------------------------------------------------------

/// Which microphone listens: the one chosen in Settings when it is there, else
/// a USB microphone (a voice remote's receiver, a USB or webcam microphone),
/// else the system's default input, else the first one.
pub fn pick_microphone<'a>(
    chosen: Option<&str>,
    mics: &'a [MicrophoneInfo],
    default: Option<&str>,
) -> Option<&'a MicrophoneInfo> {
    chosen
        .and_then(|id| mics.iter().find(|m| m.id == id))
        .or_else(|| mics.iter().find(|m| m.usb))
        .or_else(|| default.and_then(|id| mics.iter().find(|m| m.id == id)))
        .or_else(|| mics.first())
}

/// A device name that sounds like a USB microphone.
pub fn sounds_usb(name: &str) -> bool {
    let lower = name.to_lowercase();
    ["usb", "webcam", "receiver", "remote", "2.4g"].iter().any(|w| lower.contains(w))
}

// ----- What the words mean --------------------------------------------------------

/// What a sentence heard outside a text field asks for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum VoiceCommand {
    /// Open the tile with this id.
    Open(String),
    /// "open <name>" with no tile like it: the name as heard.
    NoSuchApp(String),
    Home,
    Settings,
    /// The app library's search with these words (maybe none).
    Search(String),
    /// Not a command.
    Unknown,
}

/// How close a name must be to a tile's for "open <name>" (0–1).
pub const OPEN_THRESHOLD: f32 = 0.7;
/// How close a name said on its own ("YouTube") must be.
const NAME_ONLY_THRESHOLD: f32 = 0.85;
/// The score of the first part of a longer name ("Disney" for Disney+).
const PREFIX_SCORE: f32 = 0.85;
/// How close search words must be to a tile's name to be searched as that
/// name ("search streamio" looks for Stremio). Above [`PREFIX_SCORE`], so the
/// first part of a name ("search cartoon" with a Cartoon Network tile) stays
/// as it was said.
const SEARCH_NAME_THRESHOLD: f32 = 0.86;

const FILLER_START: &[&[&str]] = &[
    &["please"],
    &["can", "you"],
    &["could", "you"],
    &["would", "you"],
    &["will", "you"],
    &["hey"],
    &["ok"],
    &["okay"],
    &["now"],
    &["tenfoot"],
    &["i", "want", "to"],
    &["i", "would", "like", "to"],
    &["id", "like", "to"],
    &["lets"],
    &["let", "us"],
];
const FILLER_END: &[&[&str]] = &[&["please"], &["now"], &["for", "me"], &["thanks"], &["thank", "you"]];
const OPEN_VERBS: &[&[&str]] = &[
    &["open", "up"],
    &["open"],
    &["start", "up"],
    &["start"],
    &["launch"],
    &["play"],
    &["run"],
    &["watch"],
    &["go", "to"],
    &["switch", "to"],
    &["put", "on"],
];
const SEARCH_VERBS: &[&[&str]] = &[&["search"], &["find"], &["look", "for"], &["look", "up"]];
const HOME_WORDS: &[&str] =
    &["go", "back", "to", "the", "home", "screen", "take", "me", "page", "main", "return", "open", "show", "start"];
const SETTINGS_WORDS: &[&str] = &["open", "show", "go", "to", "the", "me", "my", "settings", "setting", "menu", "page"];
const NAME_FILLERS: &[&str] = &["the", "app", "application", "my", "a"];
const SEARCH_FILLERS: &[&str] = &["for", "the", "a", "an", "some"];

/// Lower case words without punctuation; "+" is "plus" and "&" is "and"
/// ("Disney+" and "Disney plus" are the same name).
pub fn words(text: &str) -> Vec<String> {
    let mut clean = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '+' => clean.push_str(" plus "),
            '&' => clean.push_str(" and "),
            '\'' | '\u{2019}' => {}
            c if c.is_alphanumeric() => clean.extend(c.to_lowercase()),
            _ => clean.push(' '),
        }
    }
    clean.split_whitespace().map(str::to_owned).collect()
}

fn starts_with(words: &[String], prefix: &[&str]) -> bool {
    words.len() >= prefix.len() && words.iter().zip(prefix).all(|(w, p)| w == p)
}

fn ends_with(words: &[String], suffix: &[&str]) -> bool {
    words.len() >= suffix.len() && words[words.len() - suffix.len()..].iter().zip(suffix).all(|(w, p)| w == p)
}

/// Drops polite and filler words at both ends ("please", "can you", "now").
fn trim_fillers(mut w: &[String]) -> &[String] {
    loop {
        let before = w.len();
        if let Some(p) = FILLER_START.iter().find(|p| starts_with(w, p)) {
            w = &w[p.len()..];
        }
        if let Some(s) = FILLER_END.iter().find(|s| ends_with(w, s)) {
            w = &w[..w.len() - s.len()];
        }
        if w.len() == before {
            return w;
        }
    }
}

fn strip_leading<'a>(mut w: &'a [String], fillers: &[&str]) -> &'a [String] {
    while let Some(first) = w.first()
        && fillers.contains(&first.as_str())
    {
        w = &w[1..];
    }
    w
}

fn strip_trailing<'a>(mut w: &'a [String], fillers: &[&str]) -> &'a [String] {
    while let Some(last) = w.last()
        && fillers.contains(&last.as_str())
    {
        w = &w[..w.len() - 1];
    }
    w
}

fn levenshtein(a: &[char], b: &[char]) -> usize {
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.iter().enumerate() {
        let mut diagonal = row[0];
        row[0] = i + 1;
        for (j, cb) in b.iter().enumerate() {
            let above = row[j + 1];
            row[j + 1] = if ca == cb { diagonal } else { 1 + diagonal.min(above).min(row[j]) };
            diagonal = above;
        }
    }
    row[b.len()]
}

fn similarity(a: &str, b: &str) -> f32 {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let longest = a.len().max(b.len());
    if longest == 0 {
        return 0.0;
    }
    1.0 - levenshtein(&a, &b) as f32 / longest as f32
}

/// Latin letters without their accents ("Pokémon" -> "Pokemon", "Straße" ->
/// "Strasse"): an English recognizer writes a name it hears without them.
/// Other scripts are left as they are.
pub fn fold_accents(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        let plain = match c {
            'À'..='Å' | 'Ā' | 'Ă' | 'Ą' => "A",
            'à'..='å' | 'ā' | 'ă' | 'ą' => "a",
            'Æ' => "AE",
            'æ' => "ae",
            'Ç' | 'Ć' | 'Ĉ' | 'Ċ' | 'Č' => "C",
            'ç' | 'ć' | 'ĉ' | 'ċ' | 'č' => "c",
            'Ð' | 'Ď' | 'Đ' => "D",
            'ð' | 'ď' | 'đ' => "d",
            'È'..='Ë' | 'Ē' | 'Ĕ' | 'Ė' | 'Ę' | 'Ě' => "E",
            'è'..='ë' | 'ē' | 'ĕ' | 'ė' | 'ę' | 'ě' => "e",
            'Ĝ' | 'Ğ' | 'Ġ' | 'Ģ' => "G",
            'ĝ' | 'ğ' | 'ġ' | 'ģ' => "g",
            'Ì'..='Ï' | 'Ĩ' | 'Ī' | 'Ĭ' | 'Į' | 'İ' => "I",
            'ì'..='ï' | 'ĩ' | 'ī' | 'ĭ' | 'į' | 'ı' => "i",
            'Ł' | 'Ĺ' | 'Ļ' | 'Ľ' => "L",
            'ł' | 'ĺ' | 'ļ' | 'ľ' => "l",
            'Ñ' | 'Ń' | 'Ņ' | 'Ň' => "N",
            'ñ' | 'ń' | 'ņ' | 'ň' => "n",
            'Ò'..='Ö' | 'Ø' | 'Ō' | 'Ŏ' | 'Ő' => "O",
            'ò'..='ö' | 'ø' | 'ō' | 'ŏ' | 'ő' => "o",
            'Œ' => "OE",
            'œ' => "oe",
            'Ŕ' | 'Ř' => "R",
            'ŕ' | 'ř' => "r",
            'Ś' | 'Ŝ' | 'Ş' | 'Š' => "S",
            'ś' | 'ŝ' | 'ş' | 'š' => "s",
            'ß' => "ss",
            'Ţ' | 'Ť' => "T",
            'ţ' | 'ť' => "t",
            'Þ' => "TH",
            'þ' => "th",
            'Ù'..='Ü' | 'Ũ' | 'Ū' | 'Ŭ' | 'Ů' | 'Ű' | 'Ų' => "U",
            'ù'..='ü' | 'ũ' | 'ū' | 'ŭ' | 'ů' | 'ű' | 'ų' => "u",
            'Ý' | 'Ÿ' => "Y",
            'ý' | 'ÿ' => "y",
            'Ź' | 'Ż' | 'Ž' => "Z",
            'ź' | 'ż' | 'ž' => "z",
            _ => {
                out.push(c);
                continue;
            }
        };
        out.push_str(plain);
    }
    out
}

/// A word as it sounds, roughly: an English final "e" after a consonant is
/// silent ("code it" sounds like Kodi, "Prime" like "prim").
fn drop_silent_e(word: &str) -> &str {
    let b = word.as_bytes();
    let silent = b.len() >= 3 && b[b.len() - 1] == b'e' && !b"aeiouy".contains(&b[b.len() - 2]);
    if silent { &word[..word.len() - 1] } else { word }
}

/// A rough sound-alike spelling, so a recognizer's "netflicks" or "jelly fan"
/// still finds Netflix or Jellyfin.
fn sound_fold(s: &str) -> String {
    let s = s.replace("ph", "f").replace("ck", "k").replace('x', "ks").replace(['c', 'q'], "k").replace('z', "s");
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        let c = if c == 'y' { 'i' } else { c };
        if !out.ends_with(c) {
            out.push(c);
        }
    }
    out
}

/// How much a name heard sounds like a tile's name (0–1).
pub fn name_score(heard: &[String], tile: &[String]) -> f32 {
    let (h, t) = (heard.concat(), tile.concat());
    if h.is_empty() || t.is_empty() {
        return 0.0;
    }
    if h == t {
        return 1.0;
    }
    // Without accents: nearly the same letters ("pokemon" for "Pokémon").
    let (h, t) = (fold_accents(&h), fold_accents(&t));
    if h == t {
        return 0.98;
    }
    // A sound-alike is never as good as the same letters.
    let sounds =
        |w: &[String]| sound_fold(&w.iter().map(|x| drop_silent_e(&fold_accents(x)).to_owned()).collect::<String>());
    let mut score = similarity(&h, &t).max(similarity(&sounds(heard), &sounds(tile)).min(0.95));
    // The first part of a longer name ("Disney" for Disney+, "Prime" for Prime Video).
    let (hc, tc) = (h.chars().count(), t.chars().count());
    if hc >= 4 && hc * 2 >= tc && t.starts_with(&h) {
        score = score.max(PREFIX_SCORE);
    }
    score
}

/// The tile whose name sounds most like `heard` (first in `tiles` on a tie),
/// with its score.
fn best_tile<'a>(heard: &[String], tiles: &'a [(String, String)]) -> Option<(&'a (String, String), f32)> {
    let mut best: Option<(&(String, String), f32)> = None;
    for tile in tiles {
        let score = name_score(heard, &words(&tile.1));
        if best.is_none_or(|(_, b)| score > b) {
            best = Some((tile, score));
        }
    }
    best
}

/// What a sentence heard outside a text field asks for. `tiles` are the home
/// screen's tiles as (id, name). Case, punctuation and polite words do not
/// matter.
pub fn interpret(heard: &str, tiles: &[(String, String)]) -> VoiceCommand {
    let all = words(heard);
    let w = trim_fillers(&all);
    if w.is_empty() {
        return VoiceCommand::Unknown;
    }
    let only = |allowed: &[&str]| w.iter().all(|x| allowed.contains(&x.as_str()));
    if w.iter().any(|x| x == "home") && only(HOME_WORDS) {
        return VoiceCommand::Home;
    }
    if w.iter().any(|x| x == "settings" || x == "setting") && only(SETTINGS_WORDS) {
        return VoiceCommand::Settings;
    }
    if let Some(verb) = SEARCH_VERBS.iter().find(|v| starts_with(w, v)) {
        let rest = strip_leading(&w[verb.len()..], SEARCH_FILLERS);
        // A tile's name misheard is searched as it is spelt.
        if let Some(((_, name), score)) = best_tile(rest, tiles)
            && score >= SEARCH_NAME_THRESHOLD
        {
            return VoiceCommand::Search(name.clone());
        }
        return VoiceCommand::Search(rest.join(" "));
    }
    if let Some(verb) = OPEN_VERBS.iter().find(|v| starts_with(w, v)) {
        let name = strip_trailing(strip_leading(&w[verb.len()..], NAME_FILLERS), NAME_FILLERS);
        if name.is_empty() {
            return VoiceCommand::Unknown;
        }
        return match best_tile(name, tiles) {
            Some(((id, _), score)) if score >= OPEN_THRESHOLD => VoiceCommand::Open(id.clone()),
            _ => VoiceCommand::NoSuchApp(name.join(" ")),
        };
    }
    // A name on its own ("YouTube"), said clearly.
    let name = strip_leading(w, NAME_FILLERS);
    if !name.is_empty()
        && name.len() <= 4
        && let Some(((id, _), score)) = best_tile(name, tiles)
        && score >= NAME_ONLY_THRESHOLD
    {
        return VoiceCommand::Open(id.clone());
    }
    VoiceCommand::Unknown
}

/// The words heard, cleaned for a text field: the recognizer's sentence
/// without the full stop it adds at the end ("Cooking shows." -> "Cooking shows").
pub fn for_text_field(heard: &str) -> String {
    heard.trim().trim_end_matches(['.', '!', '?']).trim().to_string()
}

/// A small recognizer (whisper tiny) sometimes says one phrase over and over
/// until its token limit ("Open YouTube. Open YouTube. Open YouTube. Open").
/// This keeps the phrase once: the sentence said at least twice in a row,
/// or, without full stops, the run of words that repeats to the end, more than
/// twice (four times for one word, so "no, no" and "New York, New York"
/// stay). Anything else is left alone.
pub fn collapse_repeats(heard: &str) -> String {
    let heard = heard.trim();
    let sentences: Vec<&str> =
        heard.split_inclusive(['.', '!', '?']).map(str::trim).filter(|s| !words(s).is_empty()).collect();
    if let Some(pair) = sentences.windows(2).find(|p| words(p[0]) == words(p[1])) {
        return pair[1].to_string();
    }
    let tokens: Vec<&str> = heard.split_whitespace().collect();
    let plain: Vec<Vec<String>> = tokens.iter().map(|t| words(t)).collect();
    let n = tokens.len();
    for start in 0..n {
        for period in 1..=(n - start) / 2 {
            // Two whole times and more ("New York, New York" stays); one
            // word four times.
            let enough = if period == 1 { n - start >= 4 } else { n - start > 2 * period };
            if !enough {
                continue;
            }
            // The last word may be cut off ("Open BBC iPlayer, Open BBC iPla").
            let repeats = |i: usize| {
                plain[i] == plain[i - period]
                    || (i == n - 1 && plain[i - period].concat().starts_with(&plain[i].concat()))
            };
            if (start + period..n).all(repeats) {
                let kept = tokens[start..start + period].join(" ");
                return kept.trim_end_matches([',', ';', ':']).to_string();
            }
        }
    }
    heard.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    fn tiles() -> Vec<(String, String)> {
        [
            ("youtube", "YouTube"),
            ("netflix", "Netflix"),
            ("jellyfin", "Jellyfin"),
            ("disney-plus", "Disney+"),
            ("prime-video", "Prime Video"),
            ("bbc-iplayer", "BBC iPlayer"),
            ("weather", "Weather"),
            ("radio", "Radio"),
        ]
        .iter()
        .map(|(a, b)| (a.to_string(), b.to_string()))
        .collect()
    }

    fn open(id: &str) -> VoiceCommand {
        VoiceCommand::Open(id.into())
    }

    #[test]
    fn the_commands() {
        let t = tiles();
        let cases = [
            ("Open YouTube.", open("youtube")),
            ("open netflicks", open("netflix")),
            ("Open jelly fin", open("jellyfin")),
            ("open Jelly fan", open("jellyfin")),
            ("open Disney plus", open("disney-plus")),
            ("open Disney", open("disney-plus")),
            ("Open BBC i player", open("bbc-iplayer")),
            ("please open the radio", open("radio")),
            ("Can you open Netflix?", open("netflix")),
            ("launch prime video now", open("prime-video")),
            ("YouTube", open("youtube")),
            ("open Spreadsheets", VoiceCommand::NoSuchApp("spreadsheets".into())),
            ("Go home.", VoiceCommand::Home),
            ("take me home", VoiceCommand::Home),
            ("Home screen", VoiceCommand::Home),
            ("Settings", VoiceCommand::Settings),
            ("open settings", VoiceCommand::Settings),
            ("Show the settings.", VoiceCommand::Settings),
            ("Search for cooking shows.", VoiceCommand::Search("cooking shows".into())),
            ("search the news", VoiceCommand::Search("news".into())),
            ("find a film", VoiceCommand::Search("film".into())),
            ("search", VoiceCommand::Search(String::new())),
            ("What is the weather today?", VoiceCommand::Unknown),
            ("cooking shows", VoiceCommand::Unknown),
            ("", VoiceCommand::Unknown),
            ("...", VoiceCommand::Unknown),
            ("open", VoiceCommand::Unknown),
            ("please", VoiceCommand::Unknown),
        ];
        for (said, want) in cases {
            assert_eq!(interpret(said, &t), want, "{said:?}");
        }
    }

    /// A user's own tiles, some not in English.
    fn more_tiles() -> Vec<(String, String)> {
        [
            ("kodi", "Kodi"),
            ("plex", "Plex"),
            ("stremio", "Stremio"),
            ("twitch", "Twitch"),
            ("jellyfin", "Jellyfin"),
            ("pokemon", "Pokémon TV"),
            ("musica", "Música"),
            ("zdf", "ZDFmediathek"),
            ("strasse", "Straßenfeger"),
        ]
        .iter()
        .map(|(a, b)| (a.to_string(), b.to_string()))
        .collect()
    }

    #[test]
    fn misheard_names_still_open_the_right_tile() {
        let t = more_tiles();
        let cases = [
            // A silent final "e": "code it" sounds like Kodi.
            ("Open code it.", open("kodi")),
            ("open streamio", open("stremio")),
            ("Open Stream io", open("stremio")),
            ("open jelly fish", open("jellyfin")),
            ("open switch", open("twitch")),
            ("open flex", open("plex")),
            // Accents and letters a recognizer leaves out.
            ("open Pokemon TV", open("pokemon")),
            ("open pokemon", open("pokemon")),
            ("open musica", open("musica")),
            ("Musica", open("musica")),
            ("open ZDF Mediathek", open("zdf")),
            ("open strassenfeger", open("strasse")),
            // Still not a match for something else.
            ("open the code editor", VoiceCommand::NoSuchApp("code editor".into())),
        ];
        for (said, want) in cases {
            assert_eq!(interpret(said, &t), want, "{said:?}");
        }
    }

    #[test]
    fn search_words_that_name_a_tile_take_its_spelling() {
        let t = more_tiles();
        assert_eq!(interpret("search streamio", &t), VoiceCommand::Search("Stremio".into()));
        assert_eq!(interpret("Search for Jelly fin.", &t), VoiceCommand::Search("Jellyfin".into()));
        assert_eq!(interpret("search musica", &t), VoiceCommand::Search("Música".into()));
        // Words that are not a name stay as they were.
        assert_eq!(interpret("search cooking shows", &t), VoiceCommand::Search("cooking shows".into()));
        assert_eq!(interpret("search the news", &t), VoiceCommand::Search("news".into()));
    }

    #[test]
    fn accents_fold_to_plain_letters() {
        assert_eq!(fold_accents("Pokémon Música Ærø Straße"), "Pokemon Musica AEro Strasse");
        assert_eq!(fold_accents("テレビ"), "テレビ");
    }

    /// Replays transcripts a recognizer really gives (`tests/voice/misheard.txt`)
    /// through the matcher: the share that does the right thing must not fall.
    #[test]
    fn replayed_mishearings_do_the_right_thing() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/voice/misheard.txt");
        let text = std::fs::read_to_string(&path).expect("tests/voice/misheard.txt");
        let mut tiles = Vec::new();
        let mut cases = Vec::new();
        for line in text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')) {
            let (left, right) = line.split_once('|').expect("a | in every line");
            match left.trim().strip_prefix("tile ") {
                Some(id) => tiles.push((id.trim().to_string(), right.trim().to_string())),
                None => cases.push((left.trim().to_string(), right.trim().to_string())),
            }
        }
        let action = |c: VoiceCommand| match c {
            VoiceCommand::Open(id) => format!("open {id}"),
            VoiceCommand::Home => "home".into(),
            VoiceCommand::Settings => "settings".into(),
            VoiceCommand::Search(w) => format!("search {}", words(&w).join(" ")).trim_end().to_string(),
            VoiceCommand::NoSuchApp(_) | VoiceCommand::Unknown => "unknown".into(),
        };
        let mut wrong = Vec::new();
        for (heard, want) in &cases {
            let got = action(interpret(heard, &tiles));
            if &got != want {
                wrong.push(format!("{heard:?} -> {got} (wanted {want})"));
            }
        }
        let right = cases.len() - wrong.len();
        println!("misheard.txt: {right} of {} right; wrong: {wrong:#?}", cases.len());
        assert!(cases.len() >= 40, "the replay has {} cases", cases.len());
        assert!(right * 100 >= cases.len() * 95, "only {right} of {} right: {wrong:#?}", cases.len());
    }

    #[test]
    fn text_for_a_field_loses_the_full_stop_only() {
        assert_eq!(for_text_field(" Cooking shows. "), "Cooking shows");
        assert_eq!(for_text_field("Home-5G"), "Home-5G");
        assert_eq!(for_text_field("What?!"), "What");
    }

    #[test]
    fn the_microphone_chosen_wins_then_usb_then_default() {
        let mic = |id: &str, usb| MicrophoneInfo { id: id.into(), name: id.into(), usb };
        let mics = vec![mic("Laptop", false), mic("Webcam", false), mic("USB receiver", true)];
        assert_eq!(pick_microphone(Some("Webcam"), &mics, Some("Laptop")).unwrap().id, "Webcam");
        assert_eq!(pick_microphone(Some("Gone"), &mics, Some("Laptop")).unwrap().id, "USB receiver");
        assert_eq!(pick_microphone(None, &mics[..2], Some("Webcam")).unwrap().id, "Webcam");
        assert_eq!(pick_microphone(None, &mics[..2], None).unwrap().id, "Laptop");
        assert!(pick_microphone(None, &[], Some("Laptop")).is_none());
        assert!(sounds_usb("Microphone (USB Audio Device)") && !sounds_usb("Microphone Array (Realtek)"));
    }

    #[test]
    fn settings_read_from_older_files() {
        let s: VoiceSettings = serde_json::from_str("{}").unwrap();
        assert_eq!(s, VoiceSettings::default());
        assert!(s.enabled);
        let config: crate::config::Config = serde_json::from_str("{}").unwrap();
        assert_eq!(config.voice, VoiceSettings::default());
        let s: VoiceSettings = serde_json::from_str(r#"{"enabled":false,"microphone":"USB"}"#).unwrap();
        assert_eq!(serde_json::to_string(&s).unwrap(), r#"{"enabled":false,"microphone":"USB"}"#);
    }

    fn pin_for(data: &[u8]) -> ModelPin {
        let sha = sha256_hex(&mut &data[..]).unwrap();
        ModelPin { file: "m.bin", url: "", sha256: Box::leak(sha.into_boxed_str()), bytes: data.len() as u64 }
    }

    #[test]
    fn a_download_is_kept_only_with_the_pinned_size_and_hash() {
        let dir = std::env::temp_dir().join(format!("tenfoot-voice-model-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let dest = dir.join("m.bin");
        let data = vec![7u8; 200_000];
        let pin = pin_for(&data);
        let no = AtomicBool::new(false);
        let mut seen = Vec::new();
        save_verified(&mut &data[..], &pin, &dest, &mut |got, total| seen.push((got, total)), &no).unwrap();
        assert_eq!(std::fs::read(&dest).unwrap(), data);
        assert_eq!(seen.last(), Some(&(200_000, 200_000)));
        std::fs::remove_file(&dest).unwrap();

        // Wrong bytes, too few, too many, or stopped: nothing is left behind.
        let mut other = data.clone();
        other[5] = 8;
        let cases: Vec<(Vec<u8>, bool)> =
            vec![(other, false), (data[..1000].to_vec(), false), ([&data[..], &[1]].concat(), false), (data, true)];
        for (bytes, stop) in cases {
            let cancel = AtomicBool::new(stop);
            assert!(save_verified(&mut &bytes[..], &pin, &dest, &mut |_, _| {}, &cancel).is_err());
            assert!(!dest.exists() && !dest.with_extension("part").exists());
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_pin_is_a_fixed_revision_over_https() {
        assert!(
            MODEL.url.starts_with("https://") && MODEL.url.contains("/resolve/") && MODEL.url.ends_with(MODEL.file)
        );
        assert_eq!(MODEL.sha256.len(), 64);
        assert!(MODEL.sha256.bytes().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase()));
        assert_eq!(MODEL.megabytes(), 60);
    }

    // ----- properties -----

    /// Tile names of two or three letter-words, all different once spaces go.
    fn tile_set() -> impl Strategy<Value = Vec<(String, String)>> {
        prop::collection::btree_set("[a-z]{4,9}( [a-z]{3,7})?", 1..8).prop_map(|names| {
            let mut seen = std::collections::BTreeSet::new();
            names
                .into_iter()
                .filter(|n| seen.insert(n.replace(' ', "")))
                .filter(|n| {
                    let w = words(n);
                    // Names that are command words would be commands, not apps.
                    !w.iter().any(|x| {
                        HOME_WORDS.contains(&x.as_str())
                            || SETTINGS_WORDS.contains(&x.as_str())
                            || NAME_FILLERS.contains(&x.as_str())
                            || FILLER_END.iter().any(|f| f.contains(&x.as_str()))
                    })
                })
                .enumerate()
                .map(|(i, n)| (format!("tile-{i}"), n))
                .collect()
        })
    }

    #[test]
    fn repeats_collapse_to_one_phrase() {
        let cases = [
            ("Open YouTube. Open YouTube. Open YouTube. Open YouTube. Open YouTube. Open YouTube", "Open YouTube."),
            ("the news. Search the news. Search the news. Search the news. Search the news", "Search the news."),
            ("Open Steam Open Steam Open Steam Open Steam Open", "Open Steam"),
            ("Open up, Spotify Open up, Spotify Open up, Spotify Open up,", "Open up, Spotify"),
            ("Open BBC iPlayer, Open BBC iPlayer, Open BBC iPla", "Open BBC iPlayer"),
            ("Search cooking shows. Search cooking shows. Search cooking", "Search cooking shows."),
            ("Open Netflix.", "Open Netflix."),
            ("No, no.", "No, no."),
            ("bye bye", "bye bye"),
            ("New York, New York", "New York, New York"),
            ("", ""),
        ];
        for (heard, kept) in cases {
            assert_eq!(collapse_repeats(heard), kept, "{heard}");
        }
    }

    proptest! {
        #![proptest_config(ProptestConfig { cases: 256, ..ProptestConfig::default() })]

        /// A phrase said again and again, cut anywhere, comes back once.
        #[test]
        fn a_repeated_phrase_comes_back_once(
            phrase in prop::collection::vec("[a-z]{2,8}", 2..5),
            times in 3usize..8,
            cut in 0usize..4,
            stop in any::<bool>(),
        ) {
            let distinct: std::collections::HashSet<&String> = phrase.iter().collect();
            prop_assume!(distinct.len() == phrase.len());
            let one = phrase.join(" ");
            let sep = if stop { ". " } else { " " };
            let mut said = vec![one.clone(); times].join(sep);
            let extra: Vec<&str> = phrase.iter().take(cut.min(phrase.len() - 1)).map(String::as_str).collect();
            if !extra.is_empty() {
                said = format!("{said}{sep}{}", extra.join(" "));
            }
            prop_assert_eq!(words(&collapse_repeats(&said)), phrase);
        }

        /// Collapsing never makes words up and never grows the text; doing it
        /// twice changes nothing more.
        #[test]
        fn collapsing_only_removes(heard in "([a-c]{1,3}[ .,]{1,2}){0,12}") {
            let once = collapse_repeats(&heard);
            prop_assert!(words(&once).len() <= words(&heard).len());
            let all = words(&heard);
            prop_assert!(words(&once).iter().all(|w| all.contains(w)));
            prop_assert_eq!(collapse_repeats(&once), once.clone());
        }

        /// Whatever is heard, the matcher answers and never panics.
        #[test]
        fn never_panics(heard in "\\PC{0,80}", t in tile_set()) {
            let _ = interpret(&heard, &t);
        }

        /// "open" and a tile's exact name opens that tile, however it is
        /// written and whatever polite words are around it.
        #[test]
        fn open_and_an_exact_name_opens_it(
            t in tile_set().prop_filter("some tiles", |t| !t.is_empty()),
            pick in any::<prop::sample::Index>(),
            upper in any::<bool>(),
            polite in prop::sample::select(vec!["", "please ", "can you ", "ok "]),
            end in prop::sample::select(vec!["", ".", " please", "!", " now"]),
        ) {
            let (id, name) = &t[pick.index(t.len())];
            let name = if upper { name.to_uppercase() } else { name.clone() };
            let heard = format!("{polite}open {name}{end}");
            prop_assert_eq!(interpret(&heard, &t), VoiceCommand::Open(id.clone()));
        }

        /// Case and punctuation never change what a sentence means.
        #[test]
        fn case_and_punctuation_do_not_matter(heard in "[a-zA-Z ]{0,40}", t in tile_set()) {
            let plain = interpret(&heard, &t);
            prop_assert_eq!(interpret(&heard.to_uppercase(), &t), plain.clone());
            prop_assert_eq!(interpret(&format!("{heard}."), &t), plain.clone());
            prop_assert_eq!(interpret(&heard.replace(' ', ", "), &t), plain);
        }

        /// "search" and any words searches for exactly those words (without a
        /// leading "for").
        #[test]
        fn search_keeps_the_words(w in prop::collection::vec("[b-z][a-z]{2,8}", 1..5), t in tile_set()) {
            prop_assume!(!SEARCH_FILLERS.contains(&w[0].as_str()));
            prop_assume!(!w.iter().any(|x| FILLER_END.iter().any(|f| f.contains(&x.as_str()))));
            // Words that sound like a tile's name are searched as that name.
            prop_assume!(t.iter().all(|(_, n)| name_score(&w, &words(n)) < SEARCH_NAME_THRESHOLD));
            let said = w.join(" ");
            prop_assert_eq!(interpret(&format!("Search for {said}."), &t), VoiceCommand::Search(said.clone()));
            prop_assert_eq!(interpret(&format!("search {said}"), &t), VoiceCommand::Search(said));
        }

        /// "search" and a tile's name, spaced and cased anyhow, searches for
        /// that name as the tile spells it.
        #[test]
        fn search_for_a_tile_name_uses_its_spelling(
            t in tile_set().prop_filter("some tiles", |t| !t.is_empty()),
            pick in any::<prop::sample::Index>(),
            upper in any::<bool>(),
        ) {
            let (_, name) = &t[pick.index(t.len())];
            let said = if upper { name.replace(' ', "").to_uppercase() } else { name.clone() };
            prop_assert_eq!(interpret(&format!("search {said}"), &t), VoiceCommand::Search(name.clone()));
        }

        /// An open command picks the tile whose name scores best, and only
        /// one that clears the threshold.
        #[test]
        fn an_open_never_picks_a_poor_match(name in "[a-z]{3,10}", t in tile_set()) {
            if let VoiceCommand::Open(id) = interpret(&format!("open {name}"), &t) {
                let heard = words(&name);
                let (_, tile) = t.iter().find(|(i, _)| *i == id).unwrap();
                let score = name_score(&heard, &words(tile));
                prop_assert!(score >= OPEN_THRESHOLD);
                prop_assert!(t.iter().all(|(_, n)| name_score(&heard, &words(n)) <= score));
            }
        }

        /// The score is symmetric in spelling and 1 only for the same letters.
        #[test]
        fn the_score_is_one_only_for_the_same_name(a in "[a-z]{1,12}", b in "[a-z]{1,12}") {
            let (wa, wb) = (vec![a.clone()], vec![b.clone()]);
            let s = name_score(&wa, &wb);
            prop_assert!((0.0..=1.0).contains(&s));
            prop_assert_eq!(s == 1.0, a == b);
            prop_assert_eq!(name_score(&wa, &wa), 1.0);
        }
    }
}
