//! The looks of the system screens (Settings and all it opens). The home
//! screen in use chooses one ([`system_look`]); its fonts, shapes and
//! background are data in ui/core/look, and its colours are made here from
//! the skin in use ([`palette`]), so a colour set changes settings as well.
//!
//! Whatever the skin, settings stay readable (CONTRIBUTING.md rule 8): text,
//! hints and warnings keep 7:1 on everything they lie on here, and the
//! focus ring 3:1 around every item.

use launcher_core::skin::{ColorRoles, HexColor, SkinV1};
use launcher_core::theme::system::{accent_ring, ring_neighbours};

use crate::SystemLook;

/// Text on what it lies on.
const TEXT: f64 = 7.0;
/// Two fills side by side still told apart (a chosen chip among the others).
const APART: f64 = 1.3;
/// Pop Sticker's sky blue (PopStickerTokens.sky): the focused sticker.
const SKY: &str = "#84d2f6";

/// Each home screen's look. A home screen without a line here (a shell pack)
/// gets the plain one.
const LOOKS: &[(&str, SystemLook)] = &[
    (crate::screens::blue_bar::ID, SystemLook::Glass),
    (crate::screens::estuary::ID, SystemLook::Glass),
    ("living-room", SystemLook::LivingRoom),
    ("one-row", SystemLook::LivingRoom),
    ("dock", SystemLook::LivingRoom),
    ("lavender", SystemLook::Lavender),
    ("guide", SystemLook::Guide),
    ("split", SystemLook::Split),
    ("split-horizon", SystemLook::Horizon),
    ("horizon-minimal", SystemLook::HorizonMinimal),
    ("discover-rail", SystemLook::DiscoverRail),
    ("crossbar", SystemLook::Crossbar),
    ("nebula", SystemLook::Nebula),
    ("rainy-window", SystemLook::RainyWindow),
    ("pop-sticker", SystemLook::PopSticker),
];

pub fn system_look(shell: &str) -> SystemLook {
    LOOKS.iter().find(|(id, _)| *id == shell).map_or(SystemLook::Plain, |(_, look)| *look)
}

/// The colours of a look drawn in the skin's own.
#[derive(Clone, Debug)]
pub struct Palette {
    pub roles: ColorRoles,
    /// The focused row: its fill and the words on it.
    pub lit: HexColor,
    pub on_lit: HexColor,
}

/// `part` (0 to 1) of `top` over `under`.
fn mix(top: &HexColor, under: &HexColor, part: f64) -> HexColor {
    let ((r1, g1, b1), (r2, g2, b2)) = (top.rgb(), under.rgb());
    let m = |x: u8, y: u8| (f64::from(x) * part + f64::from(y) * (1.0 - part)).round() as u8;
    HexColor::parse(&format!("#{:02x}{:02x}{:02x}", m(r1, r2), m(g1, g2), m(b1, b2))).unwrap_or_else(|| under.clone())
}

/// The first of `parts` of `top` over `under` that `ok` likes.
fn strongest(
    top: &HexColor,
    under: &HexColor,
    parts: impl Iterator<Item = u8>,
    ok: impl Fn(&HexColor) -> bool,
) -> Option<HexColor> {
    parts.map(|p| mix(top, under, f64::from(p) / 100.0)).find(|c| ok(c))
}

/// The skin's colours for settings: see-through surfaces made solid (a page
/// may lie on a picture), quiet words and warnings brought up to 7:1, a
/// chosen option quieter than the focused row.
pub fn palette(skin: &SkinV1, look: SystemLook) -> Palette {
    let c = &skin.colors;
    let [background, surface, surface_strong] = ring_neighbours(c);
    let on_all = |ink: &HexColor| [&background, &surface, &surface_strong].iter().all(|b| ink.contrast(b) >= TEXT);
    let readable = |ink: &HexColor| {
        strongest(&c.text, ink, (0..=100).step_by(5), |ink| on_all(ink)).unwrap_or_else(|| c.text.clone())
    };
    let light = c.text.luminance() < background.luminance();
    let on_lit_text = |fill: &HexColor| c.text.contrast(fill) >= TEXT;

    let (lit, on_lit) = match look {
        // The home screen's own focus: a solid bar with dark words.
        SystemLook::Lavender | SystemLook::Guide | SystemLook::Split | SystemLook::RainyWindow
            if c.on_selected.contrast(&c.selected) >= TEXT && c.selected.contrast(&surface) >= 3.0 =>
        {
            (c.selected.clone(), c.on_selected.clone())
        }
        SystemLook::PopSticker if HexColor::parse(SKY).is_some_and(|sky| on_lit_text(&sky)) => {
            (HexColor::parse(SKY).expect("a literal color"), c.text.clone())
        }
        // The focused tile's glass: the accent laid thinly over a chip.
        SystemLook::Nebula => {
            let tinted = strongest(&c.accent, &surface_strong, (0..=32).rev().step_by(4), on_lit_text);
            (tinted.unwrap_or_else(|| surface_strong.clone()), c.text.clone())
        }
        // Lifted towards the light, as a focused tile is.
        _ => {
            let lifted = strongest(&c.text, &surface_strong, (0..=14).rev().step_by(2), on_lit_text);
            (lifted.unwrap_or_else(|| surface_strong.clone()), c.text.clone())
        }
    };

    // Chosen: the skin's chosen colour laid thinly over a chip, so the
    // focused row stays the brightest. A light skin keeps its own (dark) one.
    let quiet = [&c.selected, &c.accent].into_iter().find_map(|hue| {
        strongest(hue, &surface_strong, (12..=40).rev().step_by(4), |fill| {
            on_lit_text(fill) && fill.contrast(&surface_strong) >= APART
        })
    });
    let (selected, on_selected) = match quiet {
        Some(fill) if !light => (fill, c.text.clone()),
        _ => (c.selected.clone(), c.on_selected.clone()),
    };

    let mut roles = ColorRoles {
        text_muted: readable(&c.text_muted),
        warning: readable(&c.warning),
        surface,
        surface_strong,
        background,
        selected,
        on_selected,
        ..c.clone()
    };
    roles.accent = accent_ring(&c.accent, &roles);
    Palette { roles, lit, on_lit }
}

#[cfg(test)]
mod tests {
    use launcher_core::theme::presets::{preset_skin, presets};
    use launcher_core::theme::{safe_skin, shells};

    use super::*;

    #[test]
    fn pop_stickers_sky_is_its_token() {
        let tokens = include_str!("../ui/screens/pop-sticker/tokens.slint");
        assert!(tokens.contains(&format!("out property <color> sky: {SKY};")), "SKY must match PopStickerTokens.sky");
    }

    #[test]
    fn every_home_screen_has_its_own_look() {
        for shell in shells() {
            assert_ne!(system_look(&shell.id), SystemLook::Plain, "{}", shell.id);
            assert_eq!(
                system_look(&shell.id) == SystemLook::Glass,
                matches!(shell.id.as_str(), "blue-bar" | "estuary"),
                "{}",
                shell.id
            );
        }
        assert_eq!(system_look("someone-elses-pack"), SystemLook::Plain);
    }

    /// Every look in its own colours and in every ready-made set.
    #[test]
    fn settings_stay_readable_in_every_colour_set() {
        let mut wrong = Vec::new();
        for shell in shells().into_iter().filter(|s| s.id != "blue-bar") {
            let look = system_look(&shell.id);
            let sets = presets(&shell.id).into_iter().filter_map(|p| Some((p.id, preset_skin(&shell.id, p.id)?)));
            for (set, skin) in std::iter::once(("own", safe_skin(&shell.id))).chain(sets) {
                let p = palette(&skin, look);
                let c = &p.roles;
                let mut check = |what: &str, ratio: f64, least: f64| {
                    if ratio < least {
                        wrong.push(format!("{} / {set}: {what} {ratio:.2}, under {least}", shell.id));
                    }
                };
                for (on, fill) in [("page", &c.background), ("row", &c.surface), ("chip", &c.surface_strong)] {
                    check(&format!("text on a {on}"), c.text.contrast(fill), TEXT);
                    check(&format!("a hint on a {on}"), c.text_muted.contrast(fill), TEXT);
                    check(&format!("a warning on a {on}"), c.warning.contrast(fill), 4.5);
                    check(&format!("the ring by a {on}"), c.accent.contrast(fill), 3.0);
                }
                check("words on the focused row", p.on_lit.contrast(&p.lit), TEXT);
                check("words on what is chosen", c.on_selected.contrast(&c.selected), TEXT);
                check("chosen beside not chosen", c.selected.contrast(&c.surface_strong), 1.15);
            }
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }

    #[test]
    fn a_colour_set_changes_settings() {
        for shell in shells().into_iter().filter(|s| s.id != "blue-bar") {
            let look = system_look(&shell.id);
            let own = palette(&safe_skin(&shell.id), look).roles.background;
            let other = presets(&shell.id)
                .into_iter()
                .filter_map(|p| preset_skin(&shell.id, p.id))
                .any(|s| palette(&s, look).roles.background != own);
            assert!(other, "{}: every set looks the same", shell.id);
        }
    }
}
