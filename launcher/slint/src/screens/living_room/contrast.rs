//! Contrast checks for what every home shell draws on its tiles: monogram
//! placeholders (ui/core/placeholder/placeholder.slint) and the focus ring,
//! in every built-in skin.

/// Every opaque app colour a tile can carry, read from `ui/tokens.slint`
/// so the list never goes stale: the colours people can pick in Icons
/// (`tile-swatches`) and the sample apps' faces (`sample-tile-1..3`).
fn app_colours() -> Vec<launcher_core::skin::HexColor> {
    use launcher_core::skin::HexColor;
    let tokens = include_str!("../../../ui/tokens.slint");
    let swatches = tokens.split("tile-swatches:").nth(1).and_then(|s| s.split(']').next()).expect("tile-swatches");
    let mut out: Vec<HexColor> =
        swatches.split(',').filter_map(|c| HexColor::parse(c.trim().trim_start_matches('[').trim())).collect();
    for name in ["sample-tile-1:", "sample-tile-2:", "sample-tile-3:"] {
        let value = tokens.split(name).nth(1).and_then(|s| s.split(';').next()).expect(name);
        out.push(HexColor::parse(value.trim()).expect("a sample color"));
    }
    assert!(out.len() >= 15, "the tile colors were not all read from tokens.slint");
    out
}

/// A monogram plate: the app's colour at `PlaceholderTokens.monogram-tint`
/// over the skin's strong surface.
fn plate(
    face: &launcher_core::skin::HexColor,
    strong: &launcher_core::skin::HexColor,
) -> launcher_core::skin::HexColor {
    const TINT: f64 = 0.18; // PlaceholderTokens.monogram-tint
    let ((fr, fg, fb), (br, bg, bb)) = (face.rgb(), strong.rgb());
    let mix = |f: u8, b: u8| (f64::from(f) * TINT + f64::from(b) * (1.0 - TINT)).round() as u8;
    launcher_core::skin::HexColor::parse(&format!("#{:02x}{:02x}{:02x}", mix(fr, br), mix(fg, bg), mix(fb, bb)))
        .expect("a color")
}

/// Monogram placeholders (ui/core/placeholder/placeholder.slint): the
/// app's colour at `PlaceholderTokens.monogram-tint` over the skin's strong
/// surface, the letters in the skin's text colour. They must read at 7:1
/// in every built-in skin and every ready-made colour set, whatever the
/// app's colour (the tile colours people can pick, and the sample's white
/// and purple).
#[test]
fn monogram_letters_read_on_every_app_colour() {
    use launcher_core::theme::presets::presets;
    use launcher_core::theme::shells::{safe_skin, shells};
    let mut failed = Vec::new();
    for shell in shells() {
        let mut looks = vec![(shell.id.clone(), safe_skin(&shell.id).colors)];
        looks.extend(presets(&shell.id).into_iter().map(|p| (format!("{} / {}", shell.id, p.name), p.roles())));
        for (look, c) in looks {
            for face in app_colours() {
                let ratio = c.text.contrast(&plate(&face, &c.surface_strong));
                println!("{look} {}: {ratio:.2}:1", face.as_str());
                if ratio < 7.0 {
                    failed.push(format!("{look}: text on {} is {ratio:.2}:1", face.as_str()));
                }
            }
        }
    }
    assert!(failed.is_empty(), "{}", failed.join("\n"));
}

/// The focus ring on every tile colour (redesign §6; CONTRIBUTING.md rule 8),
/// in every built-in skin and on the system screens with each skin's
/// accent. The ring sits a gap away from the item, so the gap shows what
/// the tile stands on (the background or a surface). The ring stands out
/// from a tile when it differs from the tile's colour by 3:1, or when the
/// gap does (the ring is 3:1 on every surface: `palette_table` in
/// launcher-core). Tile colours: every app colour and its monogram plate.
/// `cargo test -p tenfoot-ui ring_shows -- --nocapture` prints the table.
#[test]
fn ring_shows_on_every_tile_colour() {
    use launcher_core::theme::shells::{safe_skin, shells};
    use launcher_core::theme::system::{RING_CONTRAST, accent_ring, ring_neighbours, system_palette};
    let mut looks = Vec::new();
    for shell in shells() {
        let skin = safe_skin(&shell.id);
        let ring = accent_ring(&skin.colors.accent, &skin.colors);
        looks.push((skin.name.clone(), skin.colors.clone(), ring));
        let system = system_palette(&skin.colors.accent);
        let ring = system.accent.clone();
        looks.push((format!("Neutral + {}", skin.name), system, ring));
    }
    let mut failed = Vec::new();
    let mut lowest = f64::MAX;
    for (look, c, ring) in looks {
        let mut tiles: Vec<(String, launcher_core::skin::HexColor)> = Vec::new();
        for face in app_colours() {
            tiles.push((format!("monogram on {}", face.as_str()), plate(&face, &c.surface_strong)));
            tiles.push((face.as_str().to_string(), face));
        }
        // A light skin never puts a focusable item on its wallpaper, only
        // on its surfaces.
        let light = c.text.luminance() < c.background.luminance();
        let gaps: Vec<_> = ring_neighbours(&c).into_iter().skip(usize::from(light)).collect();
        for (what, tile) in &tiles {
            for gap in &gaps {
                let best = ring.contrast(tile).max(gap.contrast(tile));
                lowest = lowest.min(best);
                if best < RING_CONTRAST {
                    failed.push(format!(
                        "{look}: the ring {} on {what} over {}: ring {:.2}:1, gap {:.2}:1",
                        ring.as_str(),
                        gap.as_str(),
                        ring.contrast(tile),
                        gap.contrast(tile)
                    ));
                }
            }
        }
    }
    println!("ring on tiles: the weakest separation is {lowest:.2}:1");
    assert!(failed.is_empty(), "{}", failed.join("\n"));
}
