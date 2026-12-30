//! The phone page in the colours and corners of the home screen on the TV
//! (owner, 27 December 2026). The skin gives the colours; every text is then
//! raised to 7:1 on what it is drawn on, whatever colours the person chose.
use launcher_core::skin::{HexColor, SkinV1};
use launcher_core::theme::{DEFAULT_SHELL, safe_skin, system::over};
use std::fmt::Write;

const TEXT: f64 = 7.0;
/// Lines, dots and the big buttons against what is around them.
const SHAPE: f64 = 3.0;
/// The page's own corners in pixels (`phone.html`, `:root`), drawn for a tile
/// radius of [`TILE`] rem: rounder and squarer home screens scale them.
const CORNERS: [(&str, f64); 4] = [("r-in", 6.0), ("r-s", 12.0), ("r-m", 16.0), ("r-l", 24.0)];
const TILE: f64 = 1.2;

fn colour(text: &str) -> HexColor {
    HexColor::parse(text).expect("a literal color")
}

/// The colour without its alpha.
fn solid(c: &HexColor) -> HexColor {
    let (r, g, b) = c.rgb();
    colour(&format!("#{r:02x}{g:02x}{b:02x}"))
}

/// `part` of the way from one colour to another.
fn mix(from: &HexColor, to: &HexColor, part: f64) -> HexColor {
    let ((r1, g1, b1), (r2, g2, b2)) = (from.rgb(), to.rgb());
    let mix = |x: u8, y: u8| (f64::from(x) + (f64::from(y) - f64::from(x)) * part).round() as u8;
    colour(&format!("#{:02x}{:02x}{:02x}", mix(r1, r2), mix(g1, g2), mix(b1, b2)))
}

/// The ink moved as little as needed towards white or black to reach `least`
/// on every ground. Where neither can (grounds far apart), the better of the two.
fn readable(ink: &HexColor, grounds: &[&HexColor], least: f64) -> HexColor {
    let worst = |c: &HexColor| grounds.iter().map(|g| c.contrast(g)).fold(f64::MAX, f64::min);
    let (white, black) = (colour("#ffffff"), colour("#000000"));
    let step = (0..=64).map(|i| f64::from(i) / 64.0);
    step.flat_map(|part| [mix(ink, &white, part), mix(ink, &black, part)])
        .find(|c| worst(c) >= least)
        .unwrap_or_else(|| if worst(&white) >= worst(&black) { white } else { black })
}

/// The ground moved towards `end` until `ink` reads on it.
fn calm(ground: HexColor, end: &HexColor, ink: &HexColor) -> HexColor {
    (0..=16)
        .map(|i| mix(&ground, end, f64::from(i) / 16.0))
        .find(|g| g.contrast(ink) >= TEXT)
        .unwrap_or_else(|| end.clone())
}

/// What the page's `<html>` wears: its own colour and corner names with the
/// home screen's values. Empty for the default home screens, whose look the
/// page has built in.
pub(super) fn look(skin: &SkinV1) -> String {
    let same_family = [DEFAULT_SHELL, "one-row", "no-dock", "app-grid"].contains(&skin.shell.as_str());
    // Its picture and its name are not on the page: colors and corners are.
    let own = safe_skin(&skin.shell);
    if same_family && skin.colors == own.colors && skin.radii == own.radii {
        return String::new();
    }
    let c = &skin.colors;
    let (white, black) = (colour("#ffffff"), colour("#000000"));
    let bg = solid(&c.background);
    let panel = over(&c.surface_strong, &bg);
    // Dark or light follows the text the person sees on the TV.
    let light = bg.contrast(&black) > bg.contrast(&white);
    let ink = if light { &black } else { &white };
    // Every ground stays one that a readable ink exists for.
    let bg = calm(bg, if light { &white } else { &black }, ink);
    let ground = |g: HexColor| calm(g, &bg, ink);
    let raised = ground(if light { panel.clone() } else { mix(&panel, &c.text, 0.07) });
    let pressed = ground(mix(&panel, &c.text, 0.18));
    let field = ground(over(&c.surface, &bg));
    // A panel that nearly matches the background would hide the pad's edge.
    let pad = if panel.contrast(&bg) < 1.15 { mix(&bg, &black, 0.3) } else { panel.clone() };
    let pad = ground(pad);
    let text = readable(&solid(&c.text), &[&bg, &pad, &raised, &pressed, &field], TEXT);
    let muted = readable(&solid(&c.text_muted), &[&bg, &pad, &raised], TEXT);
    let quiet = readable(&mix(&text, &muted, 0.5), &[&bg, &pad, &raised], TEXT);
    let rail = readable(&mix(&muted, &bg, 0.4), &[&bg, &pad, &field], SHAPE);
    let accent = readable(&solid(&c.accent), &[&bg, &pad], SHAPE);
    let on_accent = readable(&solid(&c.on_accent), &[&accent], TEXT);
    let dark_ink = on_accent.luminance() < 0.18;
    let lit = mix(&accent, &white, if dark_ink { 0.3 } else { 0.15 });
    let accent_low = calm(lit, &accent, &on_accent);
    let accent_2 = calm(mix(&accent, &pad, 0.3), &accent, &on_accent);
    let letter = calm(mix(&pad, &accent, 0.22), &pad, &text);
    let bad = readable(&solid(&c.warning), &[&bg, &pad, &raised], TEXT);

    let line = if light { "40" } else { "1f" };
    let mut css = format!(
        "--bg:{bg};--sheet:{pad};--field:{field};--raised:{raised};--pressed:{pressed};--line:{text}{line};--rail:{rail};\
         --text:{text};--text-2:{quiet};--muted:{muted};--accent:{accent};--accent-low:{accent_low};\
         --accent-2:{accent_2};--indigo:{letter};--ink:{on_accent};--bad:{bad};"
    );
    for (name, pixels) in CORNERS {
        let _ = write!(css, "--{name}:{}px;", (pixels * skin.radii.tile / TILE).round().clamp(0.0, 32.0));
    }
    if light {
        // On a light home screen buttons are paper with an ink edge, as on Pop
        // Sticker, and the yellow logo gets an edge too.
        let _ = write!(
            css,
            "color-scheme:light;--logo-edge:{text};--keys-gap:10px;--stick:0 0 0 2px {text},3px 4px 0 2px {text};"
        );
    }
    css
}

#[cfg(test)]
mod tests {
    use super::*;
    use launcher_core::theme::shells;
    use proptest::prelude::*;
    use std::collections::BTreeMap;

    fn worn(css: &str) -> BTreeMap<&str, HexColor> {
        css.split(';')
            .filter_map(|p| p.strip_prefix("--")?.split_once(':'))
            .filter_map(|(k, v)| Some((k, HexColor::parse(v)?)))
            .collect()
    }

    /// Every pair the page draws, with the least contrast it needs.
    fn low(css: &str) -> Vec<String> {
        let c = worn(css);
        let text = ["bg", "sheet", "field", "raised", "pressed", "indigo"].map(|g| ("text", g, 7.0));
        let quiet = ["bg", "sheet", "raised"].into_iter().flat_map(|g| [("muted", g, 7.0), ("text-2", g, 7.0)]);
        let rest = [("bad", "bg", 7.0), ("rail", "bg", 3.0), ("rail", "field", 3.0), ("accent", "sheet", 3.0)];
        let ink = ["accent", "accent-low", "accent-2"].map(|g| ("ink", g, 4.5));
        text.into_iter()
            .chain(quiet)
            .chain(rest)
            .chain(ink)
            .filter(|(a, b, least)| c[a].contrast(&c[b]) < *least)
            .map(|(a, b, _)| format!("{a} on {b}: {:.2}", c[a].contrast(&c[b])))
            .collect()
    }

    #[test]
    fn every_home_screen_dresses_the_page_and_stays_readable() {
        for shell in shells() {
            let css = look(&safe_skin(&shell.id));
            if [DEFAULT_SHELL, "one-row", "no-dock", "app-grid"].contains(&shell.id.as_str()) {
                assert_eq!(css, "", "{} is the page's own look", shell.id);
                continue;
            }
            assert_eq!(low(&css), Vec::<String>::new(), "{}", shell.id);
            assert!(!css.contains(['"', '<', '&']), "safe inside the attribute: {css}");
        }
    }

    #[test]
    fn corners_and_paper_follow_the_home_screen() {
        assert!(look(&safe_skin("lavender")).contains("--r-l:"), "its own corners");
        assert!(look(&safe_skin("pop-sticker")).contains("color-scheme:light"));
        assert!(!look(&safe_skin("nebula")).contains("--stick"));
        let mut own = safe_skin(DEFAULT_SHELL);
        own.colors.accent = colour("#7fb2ff");
        assert!(look(&own).contains("--accent:#7fb2ff"), "a changed color shows");
    }

    fn any_colour() -> impl Strategy<Value = HexColor> {
        any::<(u8, u8, u8)>().prop_map(|(r, g, b)| colour(&format!("#{r:02x}{g:02x}{b:02x}")))
    }

    proptest! {
        #[test]
        fn any_colours_stay_readable(c in proptest::collection::vec(any_colour(), 8)) {
            let mut skin = safe_skin("nebula");
            let k = &mut skin.colors;
            for (role, value) in [
                &mut k.background, &mut k.surface, &mut k.surface_strong, &mut k.text,
                &mut k.text_muted, &mut k.accent, &mut k.on_accent, &mut k.warning,
            ].into_iter().zip(c) {
                *role = value;
            }
            let css = look(&skin);
            prop_assert!(low(&css).is_empty(), "{:?} in {css}", low(&css));
        }
    }
}
