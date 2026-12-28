//! The system fonts behind the skin's (Latin-only) fonts: names in every
//! script draw real letters (`add_script_fallbacks`), and emoji in names and
//! titles are drawn in the text's colour (`prefer_monochrome_symbols`).
//!
//! Why: the software renderer draws a colour emoji (a `COLR` or bitmap glyph,
//! Segoe UI Emoji on Windows) in the glyph's own colours whatever the text's
//! colour is, so a row titled "🎵" read 1.35:1 on a Living Room dock. Every
//! Slint text asks for its own family, then the system UI family, then
//! sans-serif; an emoji adds the emoji family at the end. Adding a monochrome
//! symbol font to the end of the system UI family puts it before the colour
//! emoji font, so an emoji it has is drawn from it, in the text's colour.
//! Letters still come from the skin's fonts and the system UI font first.
//! An emoji the symbol font lacks (newer ones) still draws in colour.

use slint::fontique_012::fontique::{Blob, FallbackKey, FamilyId, GenericFamily, Script};

use crate::platform::ScriptFonts;

/// Puts the platform's symbol font after the system UI font. Call it once the
/// platform is set (after the first window is made); calling again changes
/// nothing. False when the system has none of the symbol fonts.
pub fn prefer_monochrome_symbols() -> bool {
    let names = crate::platform::symbol_fonts();
    if names.is_empty() {
        return true;
    }
    let mut collection = slint::fontique_012::shared_collection();
    let symbols: Vec<_> = names.iter().filter_map(|n| collection.family_id(n)).collect();
    if symbols.is_empty() {
        return false;
    }
    let mut chain: Vec<_> = collection.generic_families(GenericFamily::SystemUi).collect();
    if symbols.iter().all(|s| chain.contains(s)) {
        return true;
    }
    chain.extend(symbols.into_iter().filter(|s| !chain.contains(s)).collect::<Vec<_>>());
    collection.set_generic_families(GenericFamily::SystemUi, chain.into_iter());
    true
}

/// Gives each non-Latin script the platform's fonts for it
/// (`platform::script_fonts`) after the one the system picks.
///
/// Why: the skin's fonts are Latin only, so every other letter comes from the
/// system UI family or the font the system picks for the letter's script; a
/// letter none of them has draws as the first font's missing glyph (a gap).
/// The system's pick for Han, asked without a language (Slint gives none), can
/// be a Japanese font, which lacks simplified Chinese characters such as 爱
/// and 电: half of a Chinese name drew as gaps. Each letter now takes the
/// first font in the list that has it.
///
/// Only names are looked up here: a font file is read when a letter first
/// needs it, so Latin-only names load none of them. Call it once the platform
/// is set; calling again changes nothing. Returns the languages none of whose
/// listed fonts is installed (the `MISSING:` line in main.rs): their names
/// may show gaps, unless the system's own pick has every letter.
pub fn add_script_fallbacks() -> Vec<&'static str> {
    add_fallbacks(crate::platform::script_fonts())
}

/// `add_script_fallbacks` with its own list (a test gives fonts no system has).
pub fn add_fallbacks(entries: &[ScriptFonts]) -> Vec<&'static str> {
    let mut collection = slint::fontique_012::shared_collection();
    let mut missing = Vec::new();
    for entry in entries {
        let key = FallbackKey::new(Script::from_bytes(entry.script), None);
        // The system's own pick first (setting the key replaces it), then
        // what an earlier entry for the same script added.
        let mut chain: Vec<FamilyId> = collection.fallback_families(key).collect();
        let mut found = false;
        for name in entry.families {
            if let Some(id) = collection.family_id(name) {
                found = true;
                if !chain.contains(&id) {
                    chain.push(id);
                }
            }
        }
        if !found && !missing.contains(&entry.name) {
            missing.push(entry.name);
        }
        if collection.fallback_families(key).ne(chain.iter().copied()) {
            collection.set_fallbacks(key, chain.into_iter());
        }
    }
    missing
}

/// Takes in a font for these writing systems (ISO 15924 codes with spaces
/// between them; "Zsye" is emoji). The browser version has no system fonts: its
/// page fetches one when a name needs it. False when it is no font.
pub fn add_letters(font: Vec<u8>, scripts: &str) -> bool {
    let mut collection = slint::fontique_012::shared_collection();
    let families: Vec<_> = collection
        .register_fonts(Blob::new(std::sync::Arc::new(font)), None)
        .into_iter()
        .map(|(family, _)| family)
        .collect();
    for script in scripts.split(' ').filter_map(|s| <[u8; 4]>::try_from(s.as_bytes()).ok()) {
        if script == *b"Zsye" {
            collection.append_generic_families(GenericFamily::Emoji, families.iter().copied());
            // Signs that are no emoji by themselves, such as a star.
            collection.append_generic_families(GenericFamily::SystemUi, families.iter().copied());
        } else {
            collection.append_fallbacks(FallbackKey::new(Script::from_bytes(script), None), families.iter().copied());
        }
    }
    !families.is_empty()
}
