//! Ready-made colour sets for each built-in home screen (plan, "More themes":
//! cheap fill-ins, contrast-checked). Each set is data: the 13 colour roles,
//! laid over the home screen's own skin (its fonts, sizes, wallpaper and shell
//! tokens stay). Themes applies one with a single press through the same
//! `theme save` as the colour editor, so the daemon stays the only writer.
//!
//! Living Room and One row share a palette, so they share their sets. Guide
//! Split, Pop Sticker, Rainy Window, Split Horizon (both versions, one
//! palette, so they share their sets), Discover Rail, Crossbar, Nebula and Estuary
//! keep their own colours as the default; their sets are options.

use crate::skin::{AccentMode, ColorRoles, HexColor, SkinV1};
use crate::theme::default_skin;

/// One ready-made set.
pub struct Preset {
    /// Stable id ("themes-preset-<id>" in Themes).
    pub id: &'static str,
    /// What the person reads ("Midnight").
    pub name: &'static str,
    /// The home screens it is made for.
    pub shells: &'static [&'static str],
    /// background, surface, surfaceStrong, text, textMuted, accent, onAccent,
    /// focus, focusInner, scrim, warning, selected, onSelected
    /// (`ColorRoles::ROLES` order).
    colors: [&'static str; 13],
}

const LIVING: &[&str] = &["living-room", "one-row", "dock"];
const LAVENDER: &[&str] = &["lavender"];
const GUIDE: &[&str] = &["guide"];
const SPLIT: &[&str] = &["split"];
const POP_STICKER: &[&str] = &["pop-sticker"];
const RAINY_WINDOW: &[&str] = &["rainy-window"];
const SPLIT_HORIZON: &[&str] = &["split-horizon", "horizon-minimal"];
const DISCOVER_RAIL: &[&str] = &["discover-rail"];
const CROSSBAR: &[&str] = &["crossbar"];
const NEBULA: &[&str] = &["nebula"];
const BLUE_BAR: &[&str] = &["blue-bar"];
const ESTUARY: &[&str] = &["estuary"];

const PRESETS: &[Preset] = &[
    // ----- Living Room and One row (navy and warm gold) -----
    Preset {
        id: "midnight",
        name: "Midnight",
        shells: LIVING,
        colors: [
            "#05070f",
            "#0b1020cc",
            "#0e1428",
            "#ffffff",
            "#b4bdd6",
            "#9fb8ff",
            "#0a0e1c",
            "#ffd23f",
            "#05070f",
            "#000000cc",
            "#ffb4a8",
            "#d9dde3",
            "#14171c",
        ],
    },
    Preset {
        id: "ember",
        name: "Ember",
        shells: LIVING,
        colors: [
            "#1a100b",
            "#24150ecc",
            "#2c1a11",
            "#fff8f0",
            "#e3c9b4",
            "#f2a65a",
            "#1a0f05",
            "#ffd23f",
            "#1a100b",
            "#000000b3",
            "#ffb4a8",
            "#f3e3d3",
            "#1a100b",
        ],
    },
    Preset {
        id: "high-contrast",
        name: "High contrast",
        shells: LIVING,
        colors: [
            "#000000",
            "#000000e6",
            "#0a0a0a",
            "#ffffff",
            "#e6e6e6",
            "#ffe14d",
            "#000000",
            "#ffff00",
            "#000000",
            "#000000e6",
            "#ffb4a8",
            "#ffffff",
            "#000000",
        ],
    },
    // ----- Lavender (deep purple and lilac) -----
    Preset {
        id: "deep-violet",
        name: "Deep violet",
        shells: LAVENDER,
        colors: [
            "#0a0816",
            "#120f25",
            "#1a1534",
            "#ffffff",
            "#c3b6ef",
            "#cbbefb",
            "#0a0816",
            "#dcd2fe",
            "#0a0816",
            "#00000099",
            "#ffb4a8",
            "#cbbefb",
            "#0a0816",
        ],
    },
    Preset {
        id: "rose-dusk",
        name: "Rose dusk",
        shells: LAVENDER,
        colors: [
            "#1c0f1a",
            "#261526",
            "#301b30",
            "#fff5fa",
            "#f0c3dc",
            "#ffc4dd",
            "#1c0f1a",
            "#ffc4dd",
            "#1c0f1a",
            "#00000080",
            "#ffb4a8",
            "#f6d3e5",
            "#1c0f1a",
        ],
    },
    Preset {
        id: "high-contrast",
        name: "High contrast",
        shells: LAVENDER,
        colors: [
            "#000000",
            "#0d0b1a",
            "#15122a",
            "#ffffff",
            "#e8e2ff",
            "#ffffff",
            "#000000",
            "#f2ecff",
            "#000000",
            "#000000cc",
            "#ffb4a8",
            "#ffffff",
            "#000000",
        ],
    },
    // ----- Guide (navy and gold, a TV guide) -----
    Preset {
        id: "night-guide",
        name: "Night guide",
        shells: GUIDE,
        colors: [
            "#050b17",
            "#0c1729",
            "#142238",
            "#ffffff",
            "#b8c3d4",
            "#ffc72c",
            "#0a1426",
            "#ffd75e",
            "#050b17",
            "#000000b3",
            "#ffb4a8",
            "#ffffff",
            "#0a1426",
        ],
    },
    Preset {
        id: "late-show",
        name: "Late show",
        shells: GUIDE,
        colors: [
            "#1a0d0d",
            "#2a1414",
            "#341a1a",
            "#fff7f0",
            "#e8c9c0",
            "#ffb38a",
            "#1a0d0d",
            "#ffcf9e",
            "#1a0d0d",
            "#000000b3",
            "#ffb4a8",
            "#f6e0d6",
            "#1a0d0d",
        ],
    },
    Preset {
        id: "high-contrast",
        name: "High contrast",
        shells: GUIDE,
        colors: [
            "#000000",
            "#0a0a0a",
            "#141414",
            "#ffffff",
            "#e6e6e6",
            "#ffd400",
            "#000000",
            "#ffff00",
            "#000000",
            "#000000cc",
            "#ffb4a8",
            "#ffffff",
            "#000000",
        ],
    },
    // ----- Split (deep teal and mint) -----
    Preset {
        id: "deep-sea",
        name: "Deep sea",
        shells: SPLIT,
        colors: [
            "#061417",
            "#0a1d21",
            "#0e2529",
            "#f7f4e8",
            "#bfeed3",
            "#b9f2c8",
            "#061417",
            "#c9f7d6",
            "#061417",
            "#000000b3",
            "#ffb4a8",
            "#b9f2c8",
            "#061417",
        ],
    },
    Preset {
        id: "golden-hour",
        name: "Golden hour",
        shells: SPLIT,
        colors: [
            "#1f1a12",
            "#2a2318",
            "#342b1e",
            "#fbf5e6",
            "#eedcb8",
            "#f2cf8a",
            "#1f1a12",
            "#f7dca4",
            "#1f1a12",
            "#00000080",
            "#ffb4a8",
            "#f2cf8a",
            "#1f1a12",
        ],
    },
    Preset {
        id: "high-contrast",
        name: "High contrast",
        shells: SPLIT,
        colors: [
            "#000000",
            "#050f10",
            "#0a1a1c",
            "#ffffff",
            "#e6fff0",
            "#d4ffe0",
            "#000000",
            "#e6ffee",
            "#000000",
            "#000000cc",
            "#ffb4a8",
            "#ffffff",
            "#000000",
        ],
    },
    // ----- Pop Sticker (ink on bright paper) -----
    Preset {
        id: "bubblegum",
        name: "Bubblegum",
        shells: POP_STICKER,
        colors: [
            "#f9c9da",
            "#fffdf5",
            "#fffdf5",
            "#1a1625",
            "#3b334d",
            "#1a1625",
            "#fffdf5",
            "#1a1625",
            "#fffdf5",
            "#00000080",
            "#7a1608",
            "#1a1625",
            "#fffdf5",
        ],
    },
    Preset {
        id: "mint-paper",
        name: "Mint paper",
        shells: POP_STICKER,
        colors: [
            "#bfebcf",
            "#fffdf5",
            "#fffdf5",
            "#1a1625",
            "#3b334d",
            "#1a1625",
            "#fffdf5",
            "#1a1625",
            "#fffdf5",
            "#00000080",
            "#7a1608",
            "#1a1625",
            "#fffdf5",
        ],
    },
    Preset {
        id: "high-contrast",
        name: "High contrast",
        shells: POP_STICKER,
        colors: [
            "#ffffff",
            "#ffffff",
            "#ffffff",
            "#000000",
            "#1a1625",
            "#000000",
            "#ffffff",
            "#000000",
            "#ffffff",
            "#000000cc",
            "#7a1608",
            "#000000",
            "#ffffff",
        ],
    },
    // ----- Rainy Window (cream on a dusk town) -----
    Preset {
        id: "lamplight",
        name: "Lamplight",
        shells: RAINY_WINDOW,
        colors: [
            "#120e16",
            "#3d2a2f",
            "#332328",
            "#f6ecd9",
            "#d9ccb8",
            "#f7a53b",
            "#2b1b12",
            "#fce4b8",
            "#120e16",
            "#0a0709cc",
            "#fca5a5",
            "#f7a53b",
            "#2b1b12",
        ],
    },
    Preset {
        id: "blue-hour",
        name: "Blue hour",
        shells: RAINY_WINDOW,
        colors: [
            "#0b1422",
            "#24344f",
            "#1f2c44",
            "#eef4fb",
            "#c3d0df",
            "#8fd3ff",
            "#0b1a2b",
            "#e0f2ff",
            "#0b1422",
            "#060b14cc",
            "#fca5a5",
            "#8fd3ff",
            "#0b1a2b",
        ],
    },
    Preset {
        id: "high-contrast",
        name: "High contrast",
        shells: RAINY_WINDOW,
        colors: [
            "#000000",
            "#000000",
            "#000000",
            "#ffffff",
            "#e5e5e5",
            "#ffd166",
            "#000000",
            "#ffffff",
            "#000000",
            "#000000cc",
            "#ffb4b4",
            "#ffd166",
            "#000000",
        ],
    },
    // ----- Split Horizon, Standard and Minimal (pale shapes on dark navy) -----
    Preset {
        id: "evergreen",
        name: "Evergreen",
        shells: SPLIT_HORIZON,
        colors: [
            "#0f1a17",
            "#1c2b26",
            "#1f2e27",
            "#eef3ec",
            "#b9c7b5",
            "#d6a24a",
            "#0f1a17",
            "#ffffff",
            "#0f1a17",
            "#08100dcc",
            "#fecaca",
            "#d6a24a",
            "#0f1a17",
        ],
    },
    Preset {
        id: "charcoal",
        name: "Charcoal",
        shells: SPLIT_HORIZON,
        colors: [
            "#18181b",
            "#27272a",
            "#2c2c30",
            "#f4f4f1",
            "#c4c4bf",
            "#e2b25c",
            "#18181b",
            "#ffffff",
            "#18181b",
            "#0c0c0ecc",
            "#fecaca",
            "#e2b25c",
            "#18181b",
        ],
    },
    Preset {
        id: "high-contrast",
        name: "High contrast",
        shells: SPLIT_HORIZON,
        colors: [
            "#000000",
            "#121212",
            "#1a1a1a",
            "#ffffff",
            "#e5e5e5",
            "#ffd166",
            "#000000",
            "#ffffff",
            "#000000",
            "#000000cc",
            "#ffb4b4",
            "#ffd166",
            "#000000",
        ],
    },
    // ----- Discover Rail (bright cyan on deep teal) -----
    Preset {
        id: "midnight-tide",
        name: "Midnight",
        shells: DISCOVER_RAIL,
        colors: [
            "#0b1220",
            "#152036",
            "#18243c",
            "#f5f7fb",
            "#b8c2d6",
            "#7cb8ff",
            "#06162e",
            "#7cb8ff",
            "#0b1220",
            "#050a14cc",
            "#fecaca",
            "#1d3a66",
            "#f5f7fb",
        ],
    },
    Preset {
        id: "warm-ember",
        name: "Ember",
        shells: DISCOVER_RAIL,
        colors: [
            "#1a1210",
            "#2a1d19",
            "#2e201b",
            "#fbf4ef",
            "#d4c3b8",
            "#ffb36b",
            "#2a1406",
            "#ffb36b",
            "#1a1210",
            "#0d0806cc",
            "#fecaca",
            "#5a3220",
            "#fbf4ef",
        ],
    },
    Preset {
        id: "high-contrast",
        name: "High contrast",
        shells: DISCOVER_RAIL,
        colors: [
            "#000000",
            "#111111",
            "#1a1a1a",
            "#ffffff",
            "#e5e5e5",
            "#5ef0ff",
            "#000000",
            "#5ef0ff",
            "#000000",
            "#000000cc",
            "#ffb4b4",
            "#0d4d5c",
            "#ffffff",
        ],
    },
    // ----- Crossbar (the owner's nine colors; Garnet is its own) -----
    Preset {
        id: "ember",
        name: "Ember",
        shells: CROSSBAR,
        colors: [
            "#6c2a16",
            "#742d18",
            "#612514",
            "#ffffff",
            "#f6e1da",
            "#fbcabb",
            "#33140a",
            "#ffffff",
            "#2a1509",
            "#130b06cc",
            "#ffe08a",
            "#fbcabb",
            "#33140a",
        ],
    },
    Preset {
        id: "gold",
        name: "Gold",
        shells: CROSSBAR,
        colors: [
            "#523b14",
            "#583f15",
            "#453111",
            "#ffffff",
            "#f6ecda",
            "#fae3bd",
            "#31230c",
            "#ffffff",
            "#29220a",
            "#131007cc",
            "#ffe08a",
            "#fae3bd",
            "#31230c",
        ],
    },
    Preset {
        id: "moss",
        name: "Moss",
        shells: CROSSBAR,
        colors: [
            "#2e3e20",
            "#314222",
            "#2a381d",
            "#ffffff",
            "#e8efe1",
            "#daf0c7",
            "#1e2815",
            "#ffffff",
            "#172211",
            "#0c1009cc",
            "#ffe08a",
            "#daf0c7",
            "#1e2815",
        ],
    },
    Preset {
        id: "lagoon",
        name: "Lagoon",
        shells: CROSSBAR,
        colors: [
            "#153f3e",
            "#164342",
            "#143b3b",
            "#ffffff",
            "#ddf4f3",
            "#c1f6f4",
            "#0f2e2d",
            "#ffffff",
            "#0d2426",
            "#081112cc",
            "#ffe08a",
            "#c1f6f4",
            "#0f2e2d",
        ],
    },
    Preset {
        id: "ocean",
        name: "Ocean",
        shells: CROSSBAR,
        colors: [
            "#173c5c",
            "#194062",
            "#153755",
            "#ffffff",
            "#dae9f6",
            "#bdddfa",
            "#0c2031",
            "#ffffff",
            "#0a1629",
            "#070c13cc",
            "#ffe08a",
            "#bdddfa",
            "#0c2031",
        ],
    },
    Preset {
        id: "slate",
        name: "Slate",
        shells: CROSSBAR,
        colors: [
            "#323b46",
            "#353f4b",
            "#2d353f",
            "#ffffff",
            "#e4e8ec",
            "#cdd9ea",
            "#1a1e23",
            "#ffffff",
            "#15181e",
            "#0b0c0ecc",
            "#ffe08a",
            "#cdd9ea",
            "#1a1e23",
        ],
    },
    Preset {
        id: "rose",
        name: "Rose",
        shells: CROSSBAR,
        colors: [
            "#662c45",
            "#6d2f4a",
            "#56263a",
            "#ffffff",
            "#f1dfe7",
            "#f3c4d8",
            "#2b121d",
            "#ffffff",
            "#240f15",
            "#11090bcc",
            "#ffe08a",
            "#f3c4d8",
            "#2b121d",
        ],
    },
    Preset {
        id: "graphite",
        name: "Graphite",
        shells: CROSSBAR,
        colors: [
            "#303236",
            "#33363a",
            "#323338",
            "#ffffff",
            "#e7e8e9",
            "#d1d8e6",
            "#1d1e20",
            "#ffffff",
            "#18191b",
            "#0c0c0dcc",
            "#ffe08a",
            "#d1d8e6",
            "#1d1e20",
        ],
    },
    Preset {
        id: "high-contrast",
        name: "High contrast",
        shells: CROSSBAR,
        colors: [
            "#000000",
            "#111111",
            "#262626",
            "#ffffff",
            "#e5e5e5",
            "#ffd166",
            "#000000",
            "#ffffff",
            "#000000",
            "#000000e6",
            "#ffb4b4",
            "#ffd166",
            "#000000",
        ],
    },
    // ----- Nebula (cyan on northern lights) -----
    Preset {
        id: "green-lights",
        name: "Green lights",
        shells: NEBULA,
        colors: [
            "#0b1410",
            "#122019",
            "#1a3226",
            "#eef6f0",
            "#cfdfd5",
            "#8ef0b4",
            "#06281a",
            "#8ef0b4",
            "#0b1410",
            "#070d0acc",
            "#fecaca",
            "#1f5038",
            "#eefff4",
        ],
    },
    Preset {
        id: "violet-sky",
        name: "Violet sky",
        shells: NEBULA,
        colors: [
            "#120f1c",
            "#1d182c",
            "#2c2444",
            "#f4f0fb",
            "#d9d0e8",
            "#cdb4ff",
            "#21123f",
            "#cdb4ff",
            "#120f1c",
            "#0b0812cc",
            "#fecaca",
            "#45347a",
            "#f6f0ff",
        ],
    },
    Preset {
        id: "high-contrast",
        name: "High contrast",
        shells: NEBULA,
        colors: [
            "#000000",
            "#0e1313",
            "#1a2424",
            "#ffffff",
            "#e5e5e5",
            "#7df9ff",
            "#000000",
            "#7df9ff",
            "#000000",
            "#000000e6",
            "#ffb4b4",
            "#0d4d5c",
            "#ffffff",
        ],
    },
    // ----- Blue Bar (the classic blue) -----
    Preset {
        id: "soft-blue",
        name: "Soft blue",
        shells: BLUE_BAR,
        colors: [
            "#020b20",
            "#0b1426",
            "#16233d",
            "#f1f1f1",
            "#b4b4b4",
            "#8cc6ff",
            "#00101f",
            "#8cc6ff",
            "#020b20",
            "#000000cc",
            "#fecaca",
            "#1d4a73",
            "#f1f1f1",
        ],
    },
    Preset {
        id: "silver-bar",
        name: "Silver",
        shells: BLUE_BAR,
        colors: [
            "#05080f",
            "#12161f",
            "#1d2330",
            "#f1f1f1",
            "#bcbcbc",
            "#e8eef6",
            "#0a0d13",
            "#e8eef6",
            "#05080f",
            "#000000cc",
            "#fecaca",
            "#3a4658",
            "#ffffff",
        ],
    },
    Preset {
        id: "emerald-bar",
        name: "Emerald",
        shells: BLUE_BAR,
        colors: [
            "#04140c",
            "#0b1f15",
            "#143024",
            "#f1f1f1",
            "#b4b4b4",
            "#5fe0a0",
            "#00150b",
            "#5fe0a0",
            "#04140c",
            "#000000cc",
            "#fecaca",
            "#0b5a38",
            "#f1f1f1",
        ],
    },
    Preset {
        id: "ruby-bar",
        name: "Ruby",
        shells: BLUE_BAR,
        colors: [
            "#1a0508",
            "#240c10",
            "#3a161c",
            "#f1f1f1",
            "#b8b4b4",
            "#ff7a7a",
            "#1a0000",
            "#ff7a7a",
            "#1a0508",
            "#000000cc",
            "#fecaca",
            "#7a1420",
            "#f1f1f1",
        ],
    },
    Preset {
        id: "violet-bar",
        name: "Violet",
        shells: BLUE_BAR,
        colors: [
            "#0f0620",
            "#180f2c",
            "#2a1d47",
            "#f1f1f1",
            "#b8b4c0",
            "#b78aff",
            "#10002a",
            "#b78aff",
            "#0f0620",
            "#000000cc",
            "#fecaca",
            "#4a2a86",
            "#f1f1f1",
        ],
    },
    Preset {
        id: "amber-bar",
        name: "Amber",
        shells: BLUE_BAR,
        colors: [
            "#170d02",
            "#21150a",
            "#362412",
            "#f1f1f1",
            "#bcb6ae",
            "#ffc266",
            "#1a0e00",
            "#ffc266",
            "#170d02",
            "#000000cc",
            "#fecaca",
            "#6b4300",
            "#f1f1f1",
        ],
    },
    Preset {
        id: "high-contrast",
        name: "High contrast",
        shells: BLUE_BAR,
        colors: [
            "#000000",
            "#111111",
            "#1a1a1a",
            "#ffffff",
            "#e5e5e5",
            "#8fd0ff",
            "#000000",
            "#8fd0ff",
            "#000000",
            "#000000cc",
            "#ffb4b4",
            "#00436e",
            "#ffffff",
        ],
    },
    // ----- Estuary (its own colour themes: charcoal, green) -----
    Preset {
        id: "estuary-charcoal",
        name: "Charcoal",
        shells: ESTUARY,
        colors: [
            "#474747",
            "#101010",
            "#1a1a1a",
            "#f0f0f0",
            "#bdbdbd",
            "#c0c0c0",
            "#000000",
            "#c0c0c0",
            "#282828",
            "#000000cc",
            "#fecaca",
            "#4d4d4d",
            "#f0f0f0",
        ],
    },
    Preset {
        id: "estuary-green",
        name: "Green",
        shells: ESTUARY,
        colors: [
            "#0e5232",
            "#101010",
            "#1a2320",
            "#f0f0f0",
            "#bdbdbd",
            "#24ca7a",
            "#000000",
            "#24ca7a",
            "#09321e",
            "#000000cc",
            "#fecaca",
            "#0f5835",
            "#f0f0f0",
        ],
    },
    Preset {
        id: "high-contrast",
        name: "High contrast",
        shells: ESTUARY,
        colors: [
            "#000000",
            "#111111",
            "#1a1a1a",
            "#ffffff",
            "#e5e5e5",
            "#5fd4ff",
            "#000000",
            "#5fd4ff",
            "#000000",
            "#000000cc",
            "#ffb4b4",
            "#004b66",
            "#ffffff",
        ],
    },
];

/// The ready-made sets for a home screen, in the order Themes shows them.
pub fn presets(shell: &str) -> Vec<&'static Preset> {
    PRESETS.iter().filter(|p| p.shells.contains(&shell)).collect()
}

impl Preset {
    pub fn roles(&self) -> ColorRoles {
        let c = |i: usize| HexColor::parse(self.colors[i]).expect("a ready-made color");
        ColorRoles {
            background: c(0),
            surface: c(1),
            surface_strong: c(2),
            text: c(3),
            text_muted: c(4),
            accent: c(5),
            on_accent: c(6),
            focus: c(7),
            focus_inner: c(8),
            scrim: c(9),
            warning: c(10),
            selected: c(11),
            on_selected: c(12),
        }
    }

    /// The skin name it is saved under ("Living Room: Midnight").
    pub fn skin_name(&self, shell_name: &str) -> String {
        format!("{shell_name}: {}", self.name)
    }
}

/// The home screen's own skin with this set's colours. The accent is the
/// set's own (not picked from the wallpaper), so it is kept as made.
pub fn preset_skin(shell: &str, id: &str) -> Option<SkinV1> {
    let preset = presets(shell).into_iter().find(|p| p.id == id)?;
    let mut skin = default_skin(shell)?;
    skin.name = preset.skin_name(&skin.name);
    skin.colors = preset.roles();
    skin.wallpaper.accent = AccentMode::Manual;
    Some(skin)
}

/// Which set a skin is, if it is one (same shell, name and colours).
pub fn preset_of(skin: &SkinV1) -> Option<&'static str> {
    presets(&skin.shell)
        .into_iter()
        .find(|p| preset_skin(&skin.shell, p.id).is_some_and(|s| s.name == skin.name && s.colors == skin.colors))
        .map(|p| p.id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::contrast::meets_floor;
    use crate::theme::{shells, validate_skin};

    /// CONTRIBUTING.md rule 8 on every set: the skin floor (text 7:1, labels 4.5:1,
    /// text on the accent and the chosen colour, the ring against its inner
    /// ring 3:1), the ring also 3:1 against the background and the surfaces it
    /// sits on, and a valid skin for its home screen.
    #[test]
    fn every_ready_made_set_passes_the_contrast_rules() {
        for shell in shells() {
            for p in presets(&shell.id) {
                let skin = preset_skin(&shell.id, p.id).unwrap_or_else(|| panic!("{} {}", shell.id, p.id));
                let c = &skin.colors;
                let what = format!("{} / {}", shell.id, p.name);
                assert!(meets_floor(c), "{what}: {:?}", skin.contrast_warnings());
                assert!(skin.contrast_warnings().is_empty(), "{what}: {:?}", skin.contrast_warnings());
                // The panel surface is see-through: measured as it shows, over
                // the background.
                let surface = crate::theme::system::over(&c.surface, &c.background);
                for (bg, name) in
                    [(&c.background, "background"), (&surface, "surface"), (&c.surface_strong, "strong surface")]
                {
                    assert!(c.focus.contrast(bg) >= 3.0, "{what}: the focus ring on the {name}");
                    assert!(c.text.contrast(bg) >= 7.0, "{what}: text on the {name}");
                    // Labels and hints (muted), and problems (warning), are labels: 4.5:1.
                    assert!(c.text_muted.contrast(bg) >= 4.5, "{what}: muted text on the {name}");
                    assert!(c.warning.contrast(bg) >= 4.5, "{what}: a warning on the {name}");
                }
                assert!(validate_skin(&skin).is_ok(), "{what}: {:?}", validate_skin(&skin));
                assert_eq!(preset_of(&skin), Some(p.id), "{what} is recognised");
            }
        }
    }

    #[test]
    fn each_built_in_home_screen_has_at_least_three_sets() {
        // Every built-in home screen, so a new screen without sets fails here.
        let all = shells();
        assert!(
            all.len() >= 15,
            "living room, dock, one row, lavender, guide, split, pop sticker, rainy window, split horizon (two), discover rail, crossbar, nebula, blue bar, estuary"
        );
        for shell in all.iter().map(|s| s.id.as_str()) {
            let ids: Vec<&str> = presets(shell).iter().map(|p| p.id).collect();
            assert!(ids.len() >= 3, "{shell}: {ids:?}");
            let mut unique = ids.clone();
            unique.sort_unstable();
            unique.dedup();
            assert_eq!(unique.len(), ids.len(), "{shell}: ids are unique");
        }
        assert!(presets("no-such-screen").is_empty());
        assert!(preset_skin("lavender", "midnight").is_none(), "a set belongs to its own screens");
    }

    #[test]
    fn a_set_keeps_the_screens_own_fonts_and_picture() {
        let own = default_skin("living-room").unwrap();
        let ember = preset_skin("living-room", "ember").unwrap();
        assert_eq!(ember.name, "Living Room: Ember");
        assert_eq!((&ember.fonts, &ember.wallpaper.reference), (&own.fonts, &own.wallpaper.reference));
        assert_eq!(ember.wallpaper.accent, AccentMode::Manual, "the set's accent is kept");
        assert_eq!(preset_of(&own), None, "the screen's own colors are no set");
        // Mutation-testing gap: both the name and the colours must match.
        let renamed = SkinV1 { name: "My colors".into(), ..ember.clone() };
        assert_eq!(preset_of(&renamed), None, "a renamed copy is the person's own skin");
        let recoloured = SkinV1 { colors: own.colors.clone(), ..ember };
        assert_eq!(preset_of(&recoloured), None, "a changed color makes it the person's own");
    }
}
