//! The shells built into the launcher and their default skins, read from the
//! same `shell.json` and `skin.json` files the UI bundles, so the daemon and the
//! UI never disagree about a shell's default look or its token names.
//!
//! Safe theme mode (plan §4.8, test T8) is "the default skin of the active
//! shell": [`safe_skin`] returns it and cannot fail.

use std::collections::BTreeMap;

use serde::Deserialize;

use crate::skin::{AccentMode, ColorRoles, Fonts, HexColor, Motion, Radii, SkinV1, Sounds, Wallpaper};

/// The shell used when the configured one is unknown.
/// Also the home screen a new install starts with (owner, 29 December 2026).
pub const DEFAULT_SHELL: &str = "dock";

/// A shell Tenfoot once had. A config, saved skin or theme code that names
/// one shows the shell that took its place.
struct RemovedShell {
    id: &'static str,
    name: &'static str,
    now: &'static str,
    /// The new one is drawn in the same colour roles in the same way, so the
    /// person's own colours and picture move along.
    keeps_colors: bool,
}

const fn removed(id: &'static str, name: &'static str, now: &'static str, keeps_colors: bool) -> RemovedShell {
    RemovedShell { id, name, now, keeps_colors }
}

/// Removed by the owner on 9 December 2026 (the first four) and 30 December 2026.
const REMOVED_SHELLS: [RemovedShell; 7] = [
    removed("big-clear", "Big & Clear", DEFAULT_SHELL, false),
    removed("reactor", "Reactor", DEFAULT_SHELL, false),
    removed("meadow", "Meadow", DEFAULT_SHELL, false),
    removed("marquee", "Marquee", DEFAULT_SHELL, false),
    removed("living-room", "Living Room", "dock", true),
    removed("guide", "Guide", "lavender", false),
    removed("horizon-minimal", "Split Horizon Minimal", "split-horizon", true),
];

fn removed_shell(id: &str) -> Option<&'static RemovedShell> {
    REMOVED_SHELLS.iter().find(|r| r.id == id)
}

/// The shell that took the place of a removed one, and whether the person's
/// own colours move along. `None`: `id` was never removed.
pub fn replacement(id: &str) -> Option<(&'static str, bool)> {
    removed_shell(id).map(|r| (r.now, r.keeps_colors))
}

/// A skin made for a removed shell, as the shell that took its place shows
/// it: with the skin's colours and picture where they fit, else that shell's
/// own skin. Any other skin comes back as it is.
pub fn current_skin(skin: SkinV1) -> SkinV1 {
    let Some(old) = removed_shell(&skin.shell) else { return skin };
    let own = safe_skin(old.now);
    if !old.keeps_colors {
        return own;
    }
    // "Living Room: Ember" is the Dock's own set "Dock: Ember" now.
    let name = match skin.name.strip_prefix(old.name) {
        Some(rest) => format!("{}{rest}", own.name).chars().take(40).collect(),
        None => skin.name,
    };
    SkinV1 { name, colors: skin.colors, wallpaper: skin.wallpaper, ..own }
}

struct Builtin {
    shell_json: &'static str,
    skin_json: &'static str,
}

/// Each shell's files live with its screen in launcher/slint/ui/screens; the
/// test `every_ui_shell_is_known` fails when one is missing here.
const BUILTIN: &[Builtin] = &[
    Builtin {
        shell_json: include_str!("../../../../launcher/slint/ui/screens/dock/shell.json"),
        skin_json: include_str!("../../../../launcher/slint/ui/screens/dock/skin.json"),
    },
    Builtin {
        shell_json: include_str!("../../../../launcher/slint/ui/screens/no-dock/shell.json"),
        skin_json: include_str!("../../../../launcher/slint/ui/screens/no-dock/skin.json"),
    },
    Builtin {
        shell_json: include_str!("../../../../launcher/slint/ui/screens/app-grid/shell.json"),
        skin_json: include_str!("../../../../launcher/slint/ui/screens/app-grid/skin.json"),
    },
    Builtin {
        shell_json: include_str!("../../../../launcher/slint/ui/screens/one-row/shell.json"),
        skin_json: include_str!("../../../../launcher/slint/ui/screens/one-row/skin.json"),
    },
    Builtin {
        shell_json: include_str!("../../../../launcher/slint/ui/screens/lavender/shell.json"),
        skin_json: include_str!("../../../../launcher/slint/ui/screens/lavender/skin.json"),
    },
    Builtin {
        shell_json: include_str!("../../../../launcher/slint/ui/screens/split/shell.json"),
        skin_json: include_str!("../../../../launcher/slint/ui/screens/split/skin.json"),
    },
    Builtin {
        shell_json: include_str!("../../../../launcher/slint/ui/screens/pop-sticker/shell.json"),
        skin_json: include_str!("../../../../launcher/slint/ui/screens/pop-sticker/skin.json"),
    },
    Builtin {
        shell_json: include_str!("../../../../launcher/slint/ui/screens/rainy-window/shell.json"),
        skin_json: include_str!("../../../../launcher/slint/ui/screens/rainy-window/skin.json"),
    },
    Builtin {
        shell_json: include_str!("../../../../launcher/slint/ui/screens/split-horizon/shell.json"),
        skin_json: include_str!("../../../../launcher/slint/ui/screens/split-horizon/skin.json"),
    },
    Builtin {
        shell_json: include_str!("../../../../launcher/slint/ui/screens/discover-rail/shell.json"),
        skin_json: include_str!("../../../../launcher/slint/ui/screens/discover-rail/skin.json"),
    },
    Builtin {
        shell_json: include_str!("../../../../launcher/slint/ui/screens/crossbar/shell.json"),
        skin_json: include_str!("../../../../launcher/slint/ui/screens/crossbar/skin.json"),
    },
    Builtin {
        shell_json: include_str!("../../../../launcher/slint/ui/screens/nebula/shell.json"),
        skin_json: include_str!("../../../../launcher/slint/ui/screens/nebula/skin.json"),
    },
    Builtin {
        shell_json: include_str!("../../../../launcher/slint/ui/screens/blue-bar/shell.json"),
        skin_json: include_str!("../../../../launcher/slint/ui/screens/blue-bar/skin.json"),
    },
    Builtin {
        shell_json: include_str!("../../../../launcher/slint/ui/screens/estuary/shell.json"),
        skin_json: include_str!("../../../../launcher/slint/ui/screens/estuary/skin.json"),
    },
];

#[derive(Deserialize)]
struct ShellFile {
    id: String,
    name: String,
    #[serde(default)]
    tokens: Vec<String>,
    #[serde(default)]
    options: Vec<ShellOption>,
}

/// A built-in shell, as `shell.json` describes it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShellInfo {
    pub id: String,
    pub name: String,
    pub tokens: Vec<String>,
    /// What people may change about this shell besides its colours (Themes),
    /// stored per shell in config.json `shellOptions`.
    pub options: Vec<ShellOption>,
}

/// One setting a shell offers (`shell.json` `options`): one of a few values.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ShellOption {
    pub id: String,
    /// The setting in plain words ("Show the Tenfoot name").
    pub name: String,
    /// One line on what it does.
    #[serde(default)]
    pub hint: String,
    /// `[value, label]`; the first is the default unless `default` names another.
    pub choices: Vec<(String, String)>,
    /// The default when it is not the first choice (Themed icons shows On
    /// before Off, and is off).
    #[serde(default)]
    pub default: Option<String>,
    /// Also takes a colour, `#rrggbb` (the Icon color: the look's colour or
    /// one the person picks; owner, 20 December 2026).
    #[serde(default)]
    pub color: bool,
}

impl ShellOption {
    pub fn default_value(&self) -> &str {
        match &self.default {
            Some(d) if self.choices.iter().any(|(v, _)| v == d) => d,
            _ => self.choices.first().map_or("", |(v, _)| v.as_str()),
        }
    }

    pub fn allows(&self, value: &str) -> bool {
        self.choices.iter().any(|(v, _)| v == value)
            || (self.color && crate::config::shell_option_colour(value).is_some())
    }
}

impl ShellInfo {
    pub fn option(&self, id: &str) -> Option<&ShellOption> {
        self.options.iter().find(|o| o.id == id)
    }

    /// The value of every option: what is stored where it is allowed, else the default.
    pub fn resolve_options(&self, stored: Option<&BTreeMap<String, String>>) -> BTreeMap<String, String> {
        self.options
            .iter()
            .map(|o| {
                let value = stored.and_then(|s| s.get(&o.id)).filter(|v| o.allows(v));
                (o.id.clone(), value.map_or_else(|| o.default_value().to_string(), Clone::clone))
            })
            .collect()
    }

    /// Checks options from outside (a theme code): every id and value must be
    /// the shell's. Values equal to the default are dropped.
    pub fn check_options(&self, options: &BTreeMap<String, String>) -> Result<BTreeMap<String, String>, Vec<String>> {
        let mut problems = Vec::new();
        let mut kept = BTreeMap::new();
        for (id, value) in options {
            match self.option(id) {
                None => problems.push(format!("{} has no setting called \"{}\"", self.name, short(id))),
                Some(o) if !o.allows(value) => {
                    problems.push(format!("\"{}\" is not a choice for {}", short(value), o.name.to_lowercase()));
                }
                Some(o) if value == o.default_value() => {}
                Some(_) => {
                    kept.insert(id.clone(), value.clone());
                }
            }
        }
        if problems.is_empty() { Ok(kept) } else { Err(problems) }
    }
}

/// A value from outside, cut short for a message.
fn short(text: &str) -> String {
    let mut s: String = text.chars().filter(|c| !c.is_control()).take(24).collect();
    if text.chars().count() > 24 {
        s.push('…');
    }
    s
}

fn parse(b: &Builtin) -> Option<ShellInfo> {
    let f: ShellFile = serde_json::from_str(b.shell_json).ok()?;
    Some(ShellInfo { id: f.id, name: f.name, tokens: f.tokens, options: f.options })
}

/// Every built-in shell, in the order of the UI registry.
pub fn shells() -> Vec<ShellInfo> {
    BUILTIN.iter().filter_map(parse).collect()
}

pub fn find_shell(id: &str) -> Option<ShellInfo> {
    shells().into_iter().find(|s| s.id == id)
}

pub fn is_shell(id: &str) -> bool {
    find_shell(id).is_some()
}

/// The shell's own default skin, if the shell exists and its `skin.json` is valid.
pub fn default_skin(shell: &str) -> Option<SkinV1> {
    BUILTIN.iter().find(|b| parse(b).is_some_and(|s| s.id == shell)).and_then(|b| {
        let skin: SkinV1 = serde_json::from_str(b.skin_json).ok()?;
        let info = parse(b)?;
        let tokens: Vec<&str> = info.tokens.iter().map(String::as_str).collect();
        (skin.shell == shell && skin.validate(&tokens).is_ok()).then_some(skin)
    })
}

/// Safe theme mode: the default skin of `shell`, or of the default shell when
/// `shell` is unknown, or a skin built into this code if even that is broken.
/// Never fails and never touches the disk.
pub fn safe_skin(shell: &str) -> SkinV1 {
    default_skin(shell).or_else(|| default_skin(DEFAULT_SHELL)).unwrap_or_else(emergency_skin)
}

/// How a shell came before its own look changed: its first skin, and the
/// settings whose default is another one now. Theme codes hold only what
/// differs from these, so a code made before the change still reads as the
/// look that was shared, and `keep_earlier_looks` gives them to people who
/// already used the shell.
pub(crate) fn earlier_skin(shell: &str) -> SkinV1 {
    let mut skin = safe_skin(shell);
    // One row stood on Dusk until 29 December 2026.
    if skin.shell == "one-row" {
        skin.wallpaper.reference = "bundled:dusk".into();
    }
    skin
}

/// `(option, value)`: see [`earlier_skin`].
pub(crate) fn earlier_options(shell: &str) -> &'static [(&'static str, &'static str)] {
    if shell == "one-row" { &[("weather", "box")] } else { &[] }
}

/// Checks a skin against the rules and against the token list of its shell.
pub fn validate_skin(skin: &SkinV1) -> Result<(), Vec<String>> {
    let Some(shell) = find_shell(&skin.shell) else {
        let mut problems = vec![format!("this launcher has no look called \"{}\"", skin.shell)];
        if let Err(more) = skin.validate(&[]) {
            problems.extend(more.into_iter().filter(|p| !p.contains("has no token")));
        }
        return Err(problems);
    };
    let tokens: Vec<&str> = shell.tokens.iter().map(String::as_str).collect();
    skin.validate(&tokens)
}

/// The Dock's default skin as code: used only if the bundled JSON files
/// cannot be read, so safe theme mode works even in a broken build.
fn emergency_skin() -> SkinV1 {
    let c = |s: &str| HexColor::parse(s).unwrap_or_else(|| HexColor::parse("#000000").expect("literal color"));
    SkinV1 {
        version: 1,
        name: "Dock".into(),
        shell: DEFAULT_SHELL.into(),
        colors: ColorRoles {
            background: c("#171b38"),
            surface: c("#080c1c8c"),
            surface_strong: c("#0d1226"),
            text: c("#ffffff"),
            text_muted: c("#d6dcf0"),
            accent: c("#e9b872"),
            on_accent: c("#1a1206"),
            focus: c("#ffd23f"),
            focus_inner: c("#0d1226"),
            scrim: c("#00000080"),
            warning: c("#ffb4a8"),
            selected: c("#d9dde3"),
            on_selected: c("#14171c"),
        },
        fonts: Fonts { body: "Inter".into(), display: "Outfit".into() },
        text_scale: 1.0,
        radii: Radii { tile: 1.2, card: 1.4, dock: 1.8 },
        wallpaper: Wallpaper { reference: "bundled:dusk".into(), accent: AccentMode::Manual },
        sounds: Sounds::default(),
        motion: Motion { focus_ms: 150, screen_ms: 200, focus_scale: 1.06, shadows: true },
        shell_tokens: BTreeMap::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_builtin_shell_has_a_valid_default_skin() {
        let all = shells();
        assert_eq!(all.len(), BUILTIN.len(), "a shell.json does not parse");
        for shell in &all {
            let skin =
                default_skin(&shell.id).unwrap_or_else(|| panic!("{}: skin.json is missing or invalid", shell.id));
            assert_eq!(validate_skin(&skin), Ok(()));
            assert_eq!(safe_skin(&shell.id), skin);
        }
    }

    #[test]
    fn a_removed_shell_has_a_working_replacement() {
        for old in &REMOVED_SHELLS {
            assert!(!is_shell(old.id), "{} is still built in", old.id);
            assert!(is_shell(old.now), "{} -> {}", old.id, old.now);
        }
        assert_eq!(replacement("dock"), None);
        assert_eq!(replacement("windows-xp"), None);
    }

    #[test]
    fn own_colors_move_to_the_shell_that_took_over() {
        let made_for = |shell: &str, name: &str| {
            let mut skin = safe_skin("lavender");
            skin.shell = shell.into();
            skin.name = name.into();
            skin.radii.tile = 3.0;
            skin
        };
        let old = made_for("living-room", "Living Room: Ember");
        let new = current_skin(old.clone());
        assert_eq!((new.shell.as_str(), new.name.as_str()), ("dock", "Dock: Ember"));
        assert_eq!((&new.colors, &new.wallpaper), (&old.colors, &old.wallpaper));
        assert_eq!(new.radii, safe_skin("dock").radii, "its shapes are the Dock's own");
        assert_eq!(validate_skin(&new), Ok(()));
        assert_eq!(current_skin(made_for("horizon-minimal", "Mine")).name, "Mine");
        assert_eq!(current_skin(made_for("guide", "Mine")), safe_skin("lavender"), "other colors than Lavender's");
        assert_eq!(current_skin(made_for("reactor", "Mine")), safe_skin(DEFAULT_SHELL));
        let mine = made_for("lavender", "Mine");
        assert_eq!(current_skin(mine.clone()), mine);
    }

    #[test]
    fn every_ui_shell_is_known() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        for dir in ["launcher/ui/src/shells", "launcher/slint/ui/screens"] {
            for entry in std::fs::read_dir(root.join(dir)).unwrap().flatten() {
                if entry.path().join("shell.json").is_file() {
                    let id = entry.file_name().to_string_lossy().into_owned();
                    // The reference UI keeps the Living Room it was built with.
                    assert!(
                        is_shell(&id) || replacement(&id).is_some(),
                        "add shell {id} to BUILTIN in theme/shells.rs"
                    );
                }
            }
        }
    }

    #[test]
    fn every_builtin_skin_meets_the_contrast_floor() {
        for shell in shells() {
            let skin = default_skin(&shell.id).expect("a valid skin");
            assert_eq!(skin.contrast_warnings(), Vec::<String>::new(), "{}", shell.id);
        }
    }

    #[test]
    fn shell_options_are_well_formed() {
        for shell in shells() {
            let mut seen = std::collections::HashSet::new();
            for o in &shell.options {
                assert!(crate::config::shell_option_id_ok(&o.id), "{}: {}", shell.id, o.id);
                assert!(seen.insert(o.id.clone()), "{}: {} twice", shell.id, o.id);
                assert!(o.choices.len() >= 2, "{}: {} needs two choices", shell.id, o.id);
                for (v, label) in &o.choices {
                    assert!(crate::config::shell_option_id_ok(v) && !label.is_empty(), "{}: {v}", shell.id);
                }
            }
        }
    }

    #[test]
    fn options_resolve_to_defaults_and_refuse_strangers() {
        let lavender = find_shell("lavender").unwrap();
        let name = lavender.option("name").expect("Lavender offers its name");
        assert_eq!(lavender.resolve_options(None)["name"], name.default_value());
        let stored = BTreeMap::from([("name".to_string(), "on".to_string()), ("x".into(), "y".into())]);
        assert_eq!(lavender.resolve_options(Some(&stored))["name"], "on");
        let bad = BTreeMap::from([("name".to_string(), "purple".to_string())]);
        assert_eq!(lavender.resolve_options(Some(&bad))["name"], name.default_value());
        assert!(lavender.check_options(&bad).is_err());
        assert!(lavender.check_options(&stored).is_err());
        let default = BTreeMap::from([("name".to_string(), name.default_value().to_string())]);
        assert_eq!(lavender.check_options(&default), Ok(BTreeMap::new()));
    }

    /// Rainy Window's rain is on by default (owner, 26 December 2026), so Off
    /// is the choice that gets stored and kept, in config.json and in codes.
    #[test]
    fn rain_switched_off_is_stored() {
        let rainy = find_shell("rainy-window").unwrap();
        assert_eq!(rainy.resolve_options(None)["rain"], "on");
        let off = BTreeMap::from([("rain".to_string(), "off".to_string())]);
        assert_eq!(rainy.check_options(&off), Ok(off.clone()));
        assert_eq!(rainy.resolve_options(Some(&off))["rain"], "off");
    }

    /// Themed icons (owner, 20 December 2026): every look with app icons of
    /// its own offers them, off by default, with an Icon color that is the
    /// look's colour or one picked; Blue Bar keeps its own "Icon colors";
    /// Estuary and Crossbar (1:1 copies) offer neither.
    #[test]
    fn themed_icons_are_offered_where_they_apply() {
        for shell in shells() {
            let themed = shell.option("themed-icons");
            let colour = shell.option("icon-color");
            match shell.id.as_str() {
                // Copies of their originals.
                "estuary" | "crossbar" => assert!(themed.is_none() && colour.is_none(), "{}", shell.id),
                "blue-bar" => {
                    assert!(themed.is_none() && shell.option("icon-colors").is_some());
                    assert!(colour.is_some());
                }
                _ => {
                    let themed = themed.unwrap_or_else(|| panic!("{} offers themed icons", shell.id));
                    assert_eq!(themed.default_value(), "off", "{}", shell.id);
                    assert!(themed.allows("on") && !themed.color, "{}", shell.id);
                    assert!(colour.is_some(), "{}", shell.id);
                }
            }
            if let Some(colour) = colour {
                assert_eq!(colour.default_value(), "look", "{}", shell.id);
                assert!(colour.color && colour.allows("#ffc266") && colour.allows("own"));
                assert!(!colour.allows("#FFC266") && !colour.allows("#ffc2") && !colour.allows("red"));
                let stored = BTreeMap::from([("icon-color".to_string(), "#5fe0a0".to_string())]);
                assert_eq!(shell.resolve_options(Some(&stored))["icon-color"], "#5fe0a0");
                assert_eq!(shell.check_options(&stored).map(|k| k.len()), Ok(1));
            }
        }
        let kept = crate::config::clean_shell_options(BTreeMap::from([(
            "dock".to_string(),
            BTreeMap::from([("icon-color".to_string(), "#5fe0a0".to_string()), ("x".into(), "#5FE0A0".into())]),
        )]));
        assert_eq!(kept["dock"].len(), 1, "a colour is stored, in lower case only");
    }

    #[test]
    fn the_built_in_shells_are_the_ones_that_stay() {
        let ids: Vec<String> = shells().into_iter().map(|s| s.id).collect();
        assert_eq!(
            ids,
            [
                "dock",
                "no-dock",
                "app-grid",
                "one-row",
                "lavender",
                "split",
                "pop-sticker",
                "rainy-window",
                "split-horizon",
                "discover-rail",
                "crossbar",
                "nebula",
                "blue-bar",
                "estuary"
            ]
        );
    }

    #[test]
    fn safe_skin_never_fails() {
        assert_eq!(safe_skin("no-such-shell").shell, DEFAULT_SHELL);
        assert_eq!(safe_skin("").shell, DEFAULT_SHELL);
        let emergency = emergency_skin();
        assert_eq!(validate_skin(&emergency), Ok(()));
        assert!(emergency.contrast_warnings().is_empty());
    }

    #[test]
    fn unknown_shell_is_refused() {
        let mut skin = safe_skin(DEFAULT_SHELL);
        skin.shell = "space-age".into();
        let problems = validate_skin(&skin).unwrap_err();
        assert!(problems[0].contains("space-age"), "{problems:?}");
    }
}
