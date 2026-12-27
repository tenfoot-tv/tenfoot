//! Raising a skin's contrast to the floor (CONTRIBUTING.md rule 8) when a theme code
//! brings colours that would make text hard to read. The colour editor only
//! warns (`SkinV1::contrast_warnings`); a code from someone else is corrected
//! before it is used, and the person is told.

use crate::skin::{ColorRoles, HexColor};
use crate::theme::system::over;

/// Text: 7:1. Labels, hints and warnings: 4.5:1. The focus ring: 3:1.
const TEXT: f64 = 7.0;
const LABEL: f64 = 4.5;
const RING: f64 = 3.0;

/// Steps from a colour to black or white.
const STEPS: u32 = 64;

/// A colour drawn on another.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ink {
    Text,
    TextMuted,
    Warning,
    OnAccent,
    OnSelected,
    Focus,
}

/// What an ink is drawn on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ground {
    Background,
    /// The see-through panels, as they show over the background.
    Surface,
    SurfaceStrong,
    Accent,
    Selected,
    FocusInner,
}

/// One pair the screens draw that must stay readable.
#[derive(Debug)]
pub struct Pair {
    pub ink: Ink,
    pub ground: Ground,
    pub min: f64,
    /// In plain words, for the colour editor.
    pub what: &'static str,
}

const fn pair(ink: Ink, ground: Ground, min: f64, what: &'static str) -> Pair {
    Pair { ink, ground, min, what }
}

/// Every pair the screens draw (CONTRIBUTING.md rule 8): text, quiet text and
/// warnings on the background and on both panels (tile names, monograms,
/// the weather card and chips sit on the panels), text on the highlight and
/// the chosen colour, and the focus outline against its inner ring. The
/// one list for `raise_contrast`, `meets_floor`, `SkinV1::contrast_warnings`
/// and the colour editor.
pub const PAIRS: [Pair; 12] = [
    pair(Ink::Text, Ground::Background, TEXT, "Text on the background"),
    pair(Ink::Text, Ground::Surface, TEXT, "Text on panels over the picture"),
    pair(Ink::Text, Ground::SurfaceStrong, TEXT, "Text on solid panels"),
    pair(Ink::TextMuted, Ground::Background, LABEL, "Quiet text on the background"),
    pair(Ink::TextMuted, Ground::Surface, LABEL, "Quiet text on panels over the picture"),
    pair(Ink::TextMuted, Ground::SurfaceStrong, LABEL, "Quiet text on solid panels"),
    pair(Ink::Warning, Ground::Background, LABEL, "Warnings on the background"),
    pair(Ink::Warning, Ground::Surface, LABEL, "Warnings on panels over the picture"),
    pair(Ink::Warning, Ground::SurfaceStrong, LABEL, "Warnings on solid panels"),
    pair(Ink::OnAccent, Ground::Accent, LABEL, "Text on the highlight color"),
    pair(Ink::OnSelected, Ground::Selected, TEXT, "Text on the chosen color"),
    pair(Ink::Focus, Ground::FocusInner, RING, "The focus outline against its inner ring"),
];

impl Pair {
    pub fn ink<'a>(&self, c: &'a ColorRoles) -> &'a HexColor {
        match self.ink {
            Ink::Text => &c.text,
            Ink::TextMuted => &c.text_muted,
            Ink::Warning => &c.warning,
            Ink::OnAccent => &c.on_accent,
            Ink::OnSelected => &c.on_selected,
            Ink::Focus => &c.focus,
        }
    }

    fn ink_mut<'a>(&self, c: &'a mut ColorRoles) -> &'a mut HexColor {
        match self.ink {
            Ink::Text => &mut c.text,
            Ink::TextMuted => &mut c.text_muted,
            Ink::Warning => &mut c.warning,
            Ink::OnAccent => &mut c.on_accent,
            Ink::OnSelected => &mut c.on_selected,
            Ink::Focus => &mut c.focus,
        }
    }

    fn ground_mut<'a>(&self, c: &'a mut ColorRoles) -> &'a mut HexColor {
        match self.ground {
            Ground::Background => &mut c.background,
            Ground::Surface => &mut c.surface,
            Ground::SurfaceStrong => &mut c.surface_strong,
            Ground::Accent => &mut c.accent,
            Ground::Selected => &mut c.selected,
            Ground::FocusInner => &mut c.focus_inner,
        }
    }

    /// The ground as it shows: the see-through panel over the background.
    pub fn ground(&self, c: &ColorRoles) -> HexColor {
        match self.ground {
            Ground::Background => c.background.clone(),
            Ground::Surface => over(&c.surface, &c.background),
            Ground::SurfaceStrong => c.surface_strong.clone(),
            Ground::Accent => c.accent.clone(),
            Ground::Selected => c.selected.clone(),
            Ground::FocusInner => c.focus_inner.clone(),
        }
    }

    /// The ground that decides whether the ink goes light or dark: the
    /// background for everything drawn on the background and the panels,
    /// so one ink never has to go both ways.
    fn lead(&self, c: &ColorRoles) -> HexColor {
        match self.ground {
            Ground::Surface | Ground::SurfaceStrong => c.background.clone(),
            _ => self.ground(c),
        }
    }

    pub fn ratio(&self, c: &ColorRoles) -> f64 {
        self.ink(c).contrast(&self.ground(c))
    }

    pub fn passes(&self, c: &ColorRoles) -> bool {
        self.ratio(c) >= self.min
    }
}

/// The pairs below their floor, the weakest one per ink (so one dark text
/// colour gives one warning, not three), in `PAIRS` order, with its ratio.
pub fn shortfalls(c: &ColorRoles) -> Vec<(&'static Pair, f64)> {
    let mut out: Vec<(&'static Pair, f64)> = Vec::new();
    for p in &PAIRS {
        let ratio = p.ratio(c);
        if ratio >= p.min {
            continue;
        }
        match out.iter_mut().find(|(q, _)| q.ink == p.ink) {
            Some(worst) if ratio < worst.1 => *worst = (p, ratio),
            Some(_) => {}
            None => out.push((p, ratio)),
        }
    }
    out
}

/// Changes as few colours as needed, as little as needed, so every pair meets
/// its ratio: first the ink moves towards black or white (whichever reads
/// better on the background it leads with), then, if that is not enough, the
/// ground moves the other way. Returns true if anything changed.
pub fn raise_contrast(colors: &mut ColorRoles) -> bool {
    let before = colors.clone();
    // A ground moved for one pair can matter to another: go round until
    // nothing moves.
    for _ in 0..8 {
        let mut moved = false;
        for p in &PAIRS {
            moved |= fix(colors, p);
        }
        if !moved {
            break;
        }
    }
    *colors != before
}

/// Whether every pair meets its ratio.
pub fn meets_floor(c: &ColorRoles) -> bool {
    PAIRS.iter().all(|p| p.passes(c))
}

fn fix(c: &mut ColorRoles, p: &Pair) -> bool {
    if p.passes(c) {
        return false;
    }
    let white = (255, 255, 255);
    let black = (0, 0, 0);
    let lead = p.lead(c);
    let to_white = rgb_color(white).contrast(&lead) >= rgb_color(black).contrast(&lead);
    let (far, other) = if to_white { (white, black) } else { (black, white) };
    let with = |c: &ColorRoles, put: &dyn Fn(&mut ColorRoles)| {
        let mut t = c.clone();
        put(&mut t);
        p.passes(&t)
    };
    let ink = p.ink(c).clone();
    if let Some(x) = towards(&ink, far, |x| with(c, &|t| *p.ink_mut(t) = x.clone())) {
        *p.ink_mut(c) = x;
        return true;
    }
    *p.ink_mut(c) = with_rgb(&ink, far);
    let ground = p.ground_mut(c).clone();
    let moved = towards(&ground, other, |x| with(c, &|t| *p.ground_mut(t) = x.clone()))
        .unwrap_or_else(|| with_rgb(&ground, other));
    *p.ground_mut(c) = moved;
    true
}

/// The first colour on the way from `from` to `to` that passes `ok`.
fn towards(from: &HexColor, to: (u8, u8, u8), ok: impl Fn(&HexColor) -> bool) -> Option<HexColor> {
    let (r, g, b) = from.rgb();
    (1..=STEPS).find_map(|i| {
        let t = f64::from(i) / f64::from(STEPS);
        let mix = |a: u8, z: u8| (f64::from(a) + (f64::from(z) - f64::from(a)) * t).round() as u8;
        let c = with_rgb(from, (mix(r, to.0), mix(g, to.1), mix(b, to.2)));
        ok(&c).then_some(c)
    })
}

fn rgb_color((r, g, b): (u8, u8, u8)) -> HexColor {
    HexColor::parse(&format!("#{r:02x}{g:02x}{b:02x}")).expect("six hex digits are a color")
}

/// The colour with new red, green and blue, keeping its alpha.
fn with_rgb(c: &HexColor, (r, g, b): (u8, u8, u8)) -> HexColor {
    let alpha = c.as_str().get(7..9).unwrap_or("");
    HexColor::parse(&format!("#{r:02x}{g:02x}{b:02x}{alpha}")).expect("six or eight hex digits are a color")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::shells::{safe_skin, shells};
    use proptest::prelude::*;

    fn hex() -> impl Strategy<Value = HexColor> {
        (any::<(u8, u8, u8)>(), proptest::option::of(any::<u8>())).prop_map(|((r, g, b), a)| {
            let alpha = a.map(|a| format!("{a:02x}")).unwrap_or_default();
            HexColor::parse(&format!("#{r:02x}{g:02x}{b:02x}{alpha}")).unwrap()
        })
    }

    #[test]
    fn built_in_colours_are_left_alone() {
        for shell in shells() {
            let mut colors = safe_skin(&shell.id).colors;
            assert!(!raise_contrast(&mut colors), "{}", shell.id);
        }
    }

    #[test]
    fn grey_on_grey_becomes_readable() {
        let mut colors = safe_skin("living-room").colors;
        colors.text = HexColor::parse("#777777").unwrap();
        colors.background = HexColor::parse("#666666").unwrap();
        assert!(raise_contrast(&mut colors));
        assert!(meets_floor(&colors), "{colors:?}");
    }

    /// The review's case (18 December): dark tile names on a mid-grey solid
    /// panel pass against a light background but not on the panel.
    #[test]
    fn text_on_the_panels_is_raised_too() {
        let mut colors = safe_skin("living-room").colors;
        colors.background = HexColor::parse("#f4f4f4").unwrap();
        colors.text = HexColor::parse("#1c2026").unwrap();
        colors.text_muted = HexColor::parse("#4a4f57").unwrap();
        colors.surface = HexColor::parse("#ffffffcc").unwrap();
        colors.surface_strong = HexColor::parse("#444f62").unwrap();
        colors.warning = HexColor::parse("#b00020").unwrap();
        assert!(!meets_floor(&colors));
        let weak = shortfalls(&colors);
        assert!(weak.iter().any(|(p, _)| p.ink == Ink::Text && p.ground == Ground::SurfaceStrong), "{weak:?}");
        assert!(raise_contrast(&mut colors));
        assert!(meets_floor(&colors), "{colors:?}");
    }

    #[test]
    fn a_warning_is_checked_on_every_ground() {
        let mut colors = safe_skin("living-room").colors;
        colors.warning = colors.surface_strong.clone();
        let weak = shortfalls(&colors);
        assert_eq!(weak.len(), 1, "one warning per ink: {weak:?}");
        assert_eq!(weak[0].0.ink, Ink::Warning);
        assert_eq!(weak[0].0.ground, Ground::SurfaceStrong, "the weakest ground is named");
    }

    proptest! {
        /// Whatever colours come in, every pair meets the floor afterwards,
        /// and alpha is kept.
        #[test]
        fn any_colours_meet_the_floor(
            text in hex(), muted in hex(), background in hex(),
            accent in hex(), on_accent in hex(), focus in hex(), inner in hex(),
            selected in hex(), on_selected in hex(),
            surface in hex(), strong in hex(), warning in hex(),
        ) {
            let mut colors = safe_skin("living-room").colors;
            colors.text = text;
            colors.text_muted = muted;
            colors.background = background.clone();
            colors.accent = accent;
            colors.on_accent = on_accent;
            colors.focus = focus;
            colors.focus_inner = inner;
            colors.selected = selected;
            colors.on_selected = on_selected;
            colors.surface = surface;
            colors.surface_strong = strong;
            colors.warning = warning;
            raise_contrast(&mut colors);
            prop_assert!(meets_floor(&colors), "{:?}", colors);
            prop_assert_eq!(colors.background.as_str().len(), background.as_str().len());
        }

        /// Colours that already pass are never touched.
        #[test]
        fn passing_colours_stay(text in hex(), background in hex()) {
            let mut colors = safe_skin("living-room").colors;
            colors.text = text;
            colors.background = background;
            let before = colors.clone();
            if meets_floor(&before) {
                prop_assert!(!raise_contrast(&mut colors));
                prop_assert_eq!(colors, before);
            }
        }
    }
}
