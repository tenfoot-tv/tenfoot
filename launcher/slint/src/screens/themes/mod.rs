//! Settings -> Look and colours (launcher/ui/src/settings/themes/): choose the
//! look (shell), change its colours, undo or reset them, and theme codes. Owns
//! ui/screens/themes/ and this folder.
//!
//! Colours apply at once, like every other setting (owner, 12 December 2026):
//! each pick goes to the daemon as `theme save` and is in use once its `skin`
//! comes back. While one change waits for its answer, later picks are only
//! shown in the editor; the latest of them is sent once that answer is in, so
//! quick presses never flood the daemon. Undo brings back the colours Themes
//! opened with (one place to go back to, whatever was tried since). Every
//! request goes to the daemon as `theme {save, reset, shell, export, import}`
//! and comes back as `skin`, `themeCode` or `themeError` (docs/contracts.md
//! §4). The daemon writes the files (CONTRIBUTING.md rule 1). In offline mode
//! (`--sample`, tests) the offline link answers in its place (src/link/offline.rs).
//!
//! Per-shell looks (owner's request, 7 December 2026): each look keeps its own
//! colours (the daemon remembers its saved skin), settings (its `shell.json`
//! `options`, sent as `shellSettings` and applied at once) and widgets;
//! "Reset <look> to how it comes" resets all three (`theme resetShell`).
//! Theme codes are `TVL2-` (launcher_core::theme::share); a long one travels
//! as a file in the config folder's `theme-codes` (`exportFile`, `codeFiles`,
//! `importFile`).
//!
//! Views: "" (the top), "colours" (the colour editor), "share" (theme codes),
//! "options" (the look's own settings), "files" (theme code files).

mod colour;
#[cfg(test)]
mod tests;

use std::collections::HashMap;
use std::path::PathBuf;

use launcher_core::config::shell_option_colour;
use launcher_core::icons::requests::BrowseWant;
use launcher_core::protocol::{ConfigFile, DaemonMessage, ThemeRequest, UiMessage};
use launcher_core::skin::{ColorRoles, SkinV1};
use launcher_core::theme::presets::{preset_of, preset_skin, presets};
use launcher_core::theme::share::{CONTRAST_NOTE, PICTURE_NOTE, my_colours_name};
use launcher_core::theme::{default_skin, find_shell, safe_skin, shells};
use slint::{ComponentHandle, Image, Model, ModelRc, SharedString, VecModel};

use super::{Ctx, Screen, Shared, TextMode, TextRequest, blue_bar};
use crate::core::browser::folder_name;
use crate::data::{self, Row, TileAction};
use crate::skin::color;
use crate::{
    AppWindow, ChoiceData, PreviewIcons, PreviewLook, RoleItem, RoleRow, ShellCard, ShellOptionRow, ThemesState, Tokens,
};

pub const VIEWS: &[&str] = &["", "colours", "share", "options", "files"];

/// How much one Lighter or Darker press changes (HSL lightness).
const STEP: f64 = 0.05;

/// The theme code box (a text field: OK asks the core for the text).
const CODE_BOX: &str = "themes-code-input";

const CHANGED: &str = "Colors changed. Undo puts them back.";
/// The next change in a row says this, so a screen reader announces it too.
const CHANGED_AGAIN: &str = "Colors changed again. Undo puts them back.";
/// Safe theme mode shows its own colours, not the saved ones: an editor
/// built on them would save the safe colours over the person's.
const SAFE: &str = "Colors can be changed once safe mode ends.";
const CHANGED_SAFE: &str = "Colors changed. They are used once safe mode ends.";
const UNDONE: &str = "Your colors are back to how they were.";
/// A new picture saves the look in use: it waits for a colour change in flight.
const WAIT: &str = "One moment: your color change is still being saved.";
/// The link to Tenfoot's helper dropped while a change waited: it was lost.
const LOST: &str = "That change was not made: Tenfoot’s helper did not answer. Try again.";
const NEW_LOOK: &str = "The new look is in use, with its own colors, settings and widgets.";

/// The look's own settings: "themes-opt-<option>-<value>".
const OPTION: &str = "themes-opt-";
/// A colour of its own for an option (the Icon color): "themes-optswatch-<option>-<1..24>".
const OPTION_SWATCH: &str = "themes-optswatch-";
/// A ready-made colour set: "themes-preset-<id>".
const PRESET: &str = "themes-preset-";
/// Themed icons' colour (`shell.json`), and its choice "A color you pick".
const ICON_COLOUR: &str = "icon-color";
const OWN_COLOUR: &str = "own";
/// A theme code file: "themes-file-<index>".
const FILE: &str = "themes-file-";
const OWN_PICTURE: &str = "themes-own-picture";
const LOOK_PICTURE: &str = "themes-look-picture";

/// What each look is like, in Themes and in the setup wizard's Look step.
pub(crate) fn description(shell: &str) -> &'static str {
    match shell {
        "living-room" => "Your apps in a floating row over a calm picture, with the time and the weather.",
        "lavender" => {
            "Your apps as plain words in rows on deep purple, the one you are on written large over a city at dusk."
        }
        "guide" => "Your apps as a TV guide: one line each under its row’s name, with what plays on top.",
        "one-row" => "The Living Room with just your apps: each row’s name above it, no panel around them.",
        "split" => "A misty road on the left with what’s playing, your apps in two columns on deep teal on the right.",
        "pop-sticker" => "Your apps as bright stickers in one row on yellow dotted paper, the one you are on larger.",
        "split-horizon" => {
            "A large clock over a row of tall tiles of drawn shapes in sage, mustard and slate, on dark navy."
        }
        "horizon-minimal" => "Split Horizon with only the clock and your apps on plain tiles: nothing else.",
        "blue-bar" => {
            "The classic media-center look: your rows as big words on a black bar, the chosen row’s apps as cards over it, on blue lights."
        }
        "discover-rail" => {
            "Your rows in a rail on the left, the chosen row as big cards of drawn shapes, the next one under it, on deep teal."
        }
        "crossbar" => {
            "Your rows as icons across the screen and their apps running down through them, over slow waves of light."
        }
        "nebula" => {
            "Northern lights over the whole screen, your rows in a glass menu on the left, the chosen row as glass tiles along the bottom."
        }
        "estuary" => {
            "The modern media-center look: your rows in a dark menu on the left with big icons, the chosen row’s apps as square cards beside it."
        }
        "rainy-window" => {
            "A painted town at dusk behind your apps, in a dock of five along the bottom, with rain if you like."
        }
        _ => "",
    }
}

fn shell_name(shell: &str) -> String {
    find_shell(shell).map(|s| s.name).unwrap_or_else(|| shell.to_string())
}

/// A saved skin gets its own name, so it never looks like the built-in one.
fn named(mut skin: SkinV1) -> SkinV1 {
    let name = shell_name(&skin.shell);
    if skin.name == name {
        skin.name = my_colours_name(&name);
    }
    skin
}

/// The daemon request waiting for its answer.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Pending {
    Save,
    Reset,
    Shell,
    Export,
    ExportFile,
    Import,
    ImportFile,
    /// An import is in use; the daemon's sentence (what it corrected) follows as a `notice`.
    ImportNotice {
        file: bool,
    },
    /// `wallpaper`: the person's own picture (true) or the look's own.
    Wallpaper {
        own: bool,
    },
    /// Undo back to the look's own colours (`theme reset`).
    Undo,
}

/// Colours picked and not yet confirmed by the daemon. Only the roles the
/// person changed (`colors` against `base`) are sent, over the look in use
/// when they go: a new picture or its highlight colour that came meanwhile
/// stays. A ready-made set sends its whole colours and its name.
#[derive(Clone)]
struct Draft {
    shell: String,
    base: ColorRoles,
    colors: ColorRoles,
    preset: Option<SkinV1>,
}

/// Whether the daemon's sentence after an import says it changed something.
fn corrected(message: &str) -> bool {
    message.contains(CONTRAST_NOTE) || message.contains(PICTURE_NOTE)
}

pub fn make() -> Box<dyn Screen> {
    Box::new(Themes::default())
}

#[derive(Default)]
struct Themes {
    previous_inset: Option<f32>,
    /// The latest colours picked and not yet confirmed by the daemon; `None` =
    /// the look in use. Shown in the editor so quick presses build on each other.
    draft: Option<Draft>,
    /// The look and colours Themes opened with (or that a new look, a reset or
    /// an import brought), and whether they were the look's own: what Undo
    /// brings back.
    opened: Option<(String, ColorRoles, bool)>,
    /// The change being sent is an Undo (its answer says so).
    undoing: bool,
    /// The role being changed (an index of `ROLE_NAMES`).
    role: usize,
    /// A look card has the focus: the preview plays that look.
    highlighted: Option<String>,
    /// The line under Save: text and whether it is a warning.
    message: Option<(String, bool)>,
    pending: Option<Pending>,
    /// A request made while another waited: it goes once that answer is in.
    /// `true` when colours picked before it go first.
    queued: Option<(Pending, ThemeRequest, bool)>,
    /// The colours Save sent: only a skin with these answers it (another
    /// skin, as on a reconnect, is not the save's answer).
    saving: Option<ColorRoles>,
    /// Safe theme mode sends no saved skin to match, so the save's answer
    /// is the skin file changing (`configChanged skin`) while Save waits.
    skin_file_changed: bool,
    #[cfg(not(target_arch = "wasm32"))]
    paste_requests: i32,
    #[cfg(not(target_arch = "wasm32"))]
    copy_requests: i32,
    /// Wallpapers by reference, loaded once (`None`: not on this computer).
    pictures: HashMap<String, Option<Image>>,
    /// The files in `theme-codes`, as the daemon listed them.
    files: Vec<String>,
}

impl Themes {
    /// The look in use.
    fn active(&self, ctx: &Ctx) -> SkinV1 {
        match &ctx.shared.look {
            Some(look) => look.skin.clone(),
            None => safe_skin(&ctx.shared.home),
        }
    }

    /// The look in use with the draft's colours over it (`None`: no draft, or
    /// one for another look).
    fn drafted(&self, ctx: &Ctx) -> Option<SkinV1> {
        let draft = self.draft.as_ref()?;
        let mut skin = self.active(ctx);
        if skin.shell != draft.shell {
            return None;
        }
        if let Some(preset) = &draft.preset {
            skin.name.clone_from(&preset.name);
            skin.wallpaper.accent = preset.wallpaper.accent;
            skin.colors = draft.colors.clone();
        } else {
            for i in 0..colour::ROLE_NAMES.len() {
                let picked = colour::role(&draft.colors, i);
                if picked != colour::role(&draft.base, i) {
                    *colour::role_mut(&mut skin.colors, i) = picked.clone();
                }
            }
        }
        Some(skin)
    }

    /// What the editor shows: the draft, or the look in use.
    fn shown(&self, ctx: &Ctx) -> SkinV1 {
        self.drafted(ctx).unwrap_or_else(|| self.active(ctx))
    }

    /// Whether the colours shown differ from those Themes opened with.
    fn can_undo(&self, ctx: &Ctx) -> bool {
        let shown = self.shown(ctx);
        !ctx.shared.safe_theme
            && self.opened.as_ref().is_some_and(|(shell, colours, _)| *shell == shown.shell && *colours != shown.colors)
    }

    /// The baseline for Undo: the look in use now.
    fn remember_opened(&mut self, ctx: &Ctx) {
        let active = self.active(ctx);
        let own = default_skin(&active.shell).is_some_and(|d| d.name == active.name && d.colors == active.colors);
        self.opened = Some((active.shell, active.colors, own));
    }

    /// A theme request: sent now, or once the one waiting is answered.
    fn request(&mut self, ctx: &mut Ctx, pending: Pending, request: ThemeRequest) {
        if self.pending.is_some() {
            self.queued = Some((pending, request, self.draft.is_some()));
            return;
        }
        self.pending = Some(pending);
        ctx.send(UiMessage::Theme(request));
    }

    /// An answer is in: what waited goes, in the order it was asked for.
    fn next(&mut self, ctx: &mut Ctx) {
        if self.pending.is_some() {
            return;
        }
        if self.queued.as_ref().is_some_and(|(_, _, after_draft)| *after_draft) {
            self.send_draft(ctx);
            if self.pending.is_some() {
                // The colours go first; the request after their answer.
                if let Some(queued) = self.queued.as_mut() {
                    queued.2 = false;
                }
                return;
            }
        }
        if let Some((pending, request, _)) = self.queued.take() {
            self.pending = Some(pending);
            ctx.send(UiMessage::Theme(request));
            return;
        }
        self.send_draft(ctx);
    }

    /// Safe theme mode: colours cannot be changed (it says so).
    fn refused_in_safe_mode(&mut self, ctx: &Ctx) -> bool {
        if ctx.shared.safe_theme {
            self.draft = None;
            self.say(SAFE, true);
        }
        ctx.shared.safe_theme
    }

    /// Sends the draft if nothing waits for an answer (otherwise it goes once
    /// that answer is in). Nothing is sent when it is already the look in use.
    fn send_draft(&mut self, ctx: &mut Ctx) {
        if self.pending.is_some() {
            return;
        }
        let Some(drafted) = self.drafted(ctx) else {
            self.draft = None;
            return;
        };
        let active = self.active(ctx);
        if drafted.colors == active.colors && drafted.name == active.name {
            self.draft = None;
            return;
        }
        let skin = named(drafted);
        self.pending = Some(Pending::Save);
        self.saving = Some(skin.colors.clone());
        self.skin_file_changed = false;
        ctx.send(UiMessage::Theme(ThemeRequest::Save { skin: Box::new(skin) }));
    }

    /// The colour changes not confirmed are dropped: the colours in use show.
    fn forget_changes(&mut self) {
        self.draft = None;
        self.saving = None;
        self.skin_file_changed = false;
        self.undoing = false;
    }

    /// Whether this skin is the one Save sent (its colours).
    fn saved_now(&self, skin: Option<&SkinV1>) -> bool {
        matches!((&self.saving, skin), (Some(sent), Some(got)) if got.colors == *sent)
    }

    fn say(&mut self, text: impl Into<String>, warning: bool) {
        self.message = Some((text.into(), warning));
    }

    fn share_say(&self, ctx: &Ctx, text: &str, warning: bool) {
        let state = ctx.ui.global::<ThemesState>();
        state.set_share_status(text.into());
        state.set_share_warning(warning);
    }

    fn export_say(&self, ctx: &Ctx, text: &str, warning: bool) {
        let state = ctx.ui.global::<ThemesState>();
        state.set_export_status(text.into());
        state.set_export_warning(warning);
    }

    fn files_say(&self, ctx: &Ctx, text: &str, warning: bool) {
        let state = ctx.ui.global::<ThemesState>();
        state.set_files_status(text.into());
        state.set_files_warning(warning);
    }

    /// What an import answer says goes under the box or under the files.
    fn import_say(&self, ctx: &Ctx, file: bool, text: &str, warning: bool) {
        if file { self.files_say(ctx, text, warning) } else { self.share_say(ctx, text, warning) }
    }

    /// The look a shell comes back with: its remembered skin, or its own.
    fn look_of(ctx: &Ctx, shell: &str) -> Option<SkinV1> {
        ctx.shared.shell_skins.get(shell).cloned().or_else(|| default_skin(shell))
    }

    /// The active look's own settings, with the value in use. The Icon color
    /// shows only while Themed icons is on; a colour picked shows as "A color
    /// you pick" with the colour editor's swatches under it.
    fn show_options(&self, ctx: &Ctx, shell: &str) {
        let state = ctx.ui.global::<ThemesState>();
        let themed = ctx.shared.icon_tones(shell, slint::Color::default()).is_some();
        let swatches = ctx.ui.global::<Tokens>().get_swatches();
        let rows: Vec<ShellOptionRow> = find_shell(shell)
            .map(|info| {
                info.options
                    .iter()
                    .filter(|o| o.id != ICON_COLOUR || themed)
                    .map(|o| (o, ctx.shared.shell_option(shell, &o.id)))
                    .map(|(o, value)| {
                        let picked = o.color.then(|| shell_option_colour(&value)).flatten();
                        let value = if picked.is_some() { OWN_COLOUR.to_string() } else { value };
                        let chosen = picked.and_then(|c| {
                            let (r, g, b) = c.rgb();
                            swatches.iter().position(|s| (s.red(), s.green(), s.blue()) == (r, g, b))
                        });
                        (o, value, chosen)
                    })
                    .map(|(o, value, chosen)| ShellOptionRow {
                        swatches: o.color && value == OWN_COLOUR,
                        swatch_chosen: chosen.map_or(-1, |i| i as i32),
                        id: o.id.as_str().into(),
                        name: o.name.as_str().into(),
                        hint: o.hint.as_str().into(),
                        value: value.into(),
                        choices: ModelRc::new(VecModel::from(
                            o.choices
                                .iter()
                                .map(|(v, l)| ChoiceData {
                                    value: v.as_str().into(),
                                    label: l.as_str().into(),
                                    disabled: false,
                                })
                                .collect::<Vec<_>>(),
                        )),
                    })
                    .collect()
            })
            .unwrap_or_default();
        state.set_options(ModelRc::new(VecModel::from(rows)));
        state.set_shell_name(shell_name(shell).into());
    }

    /// OK on "themes-opt-<option>-<value>": stored at once, like Settings rows.
    fn choose_option(&mut self, ctx: &mut Ctx, rest: &str) {
        let shell = self.active(ctx).shell;
        let Some(info) = find_shell(&shell) else { return };
        let Some((option, value)) = info.options.iter().find_map(|o| {
            let value = rest.strip_prefix(o.id.as_str())?.strip_prefix('-')?;
            o.choices.iter().find(|(v, _)| v == value).map(|(v, label)| (o, (v.clone(), label.clone())))
        }) else {
            return;
        };
        // A colour of its own starts as the colour in use, so nothing jumps
        // before a swatch is chosen.
        let stored = if option.color && value.0 == OWN_COLOUR {
            let now =
                ctx.shared.icon_colour(&shell).unwrap_or_else(|| ctx.ui.global::<Tokens>().get_skin_color_accent());
            format!("#{:02x}{:02x}{:02x}", now.red(), now.green(), now.blue())
        } else {
            value.0
        };
        let text = format!("Saved. {}: {}.", option.name, value.1);
        self.store_option(ctx, &shell, &option.id, stored, text);
    }

    /// OK on "themes-optswatch-<option>-<n>": that swatch is the option's colour.
    fn choose_option_swatch(&mut self, ctx: &mut Ctx, rest: &str) {
        let shell = self.active(ctx).shell;
        let Some(info) = find_shell(&shell) else { return };
        let Some((option, n)) = info.options.iter().filter(|o| o.color).find_map(|o| {
            let n = rest.strip_prefix(o.id.as_str())?.strip_prefix('-')?.parse::<usize>().ok()?;
            Some((o, n))
        }) else {
            return;
        };
        let Some(c) = ctx.ui.global::<Tokens>().get_swatches().row_data(n.wrapping_sub(1)) else { return };
        let hex = format!("#{:02x}{:02x}{:02x}", c.red(), c.green(), c.blue());
        let text = format!("Saved. {}: color {n}.", option.name);
        self.store_option(ctx, &shell, &option.id.clone(), hex, text);
    }

    /// Sends one shell option with the others as they are, and says so.
    fn store_option(&mut self, ctx: &mut Ctx, shell: &str, id: &str, value: String, said: String) {
        let Some(info) = find_shell(shell) else { return };
        let mut options = info.resolve_options(ctx.shared.shell_options.get(shell));
        options.insert(id.to_string(), value);
        ctx.send(UiMessage::ShellSettings { shell: shell.to_string(), options });
        ctx.ui.global::<ThemesState>().set_options_status(said.into());
    }

    fn show_files(&self, ctx: &Ctx) {
        let names: Vec<SharedString> = self.files.iter().map(|f| f.as_str().into()).collect();
        ctx.ui.global::<ThemesState>().set_code_files(ModelRc::new(VecModel::from(names)));
    }

    /// A bundled wallpaper as a picture (themes/default/wallpapers/<id>.*).
    fn picture(&mut self, reference: &str) -> Option<Image> {
        if let Some(found) = self.pictures.get(reference) {
            return found.clone();
        }
        let loaded = load_wallpaper(reference);
        self.pictures.insert(reference.to_string(), loaded.clone());
        loaded
    }

    /// A new draft from the look in use.
    fn new_draft(&self, ctx: &Ctx) -> Draft {
        let active = self.active(ctx);
        Draft { shell: active.shell, base: active.colors.clone(), colors: active.colors, preset: None }
    }

    /// A colour change: shown at once and sent (or sent after the change in flight).
    fn set_colour(&mut self, ctx: &mut Ctx, value: launcher_core::skin::HexColor) {
        if self.refused_in_safe_mode(ctx) {
            return;
        }
        let shell = self.active(ctx).shell;
        let mut draft = self.draft.take().filter(|d| d.shell == shell).unwrap_or_else(|| self.new_draft(ctx));
        *colour::role_mut(&mut draft.colors, self.role) = value;
        self.draft = Some(draft);
        self.undoing = false;
        self.send_draft(ctx);
    }

    /// Undo: the colours Themes opened with come back (the look's picture
    /// and settings stay as they are). Opened on the look's own colours,
    /// those come back as they are (`theme reset`), with no copy saved.
    fn undo(&mut self, ctx: &mut Ctx) {
        if self.refused_in_safe_mode(ctx) {
            return;
        }
        let Some((shell, colours, own)) = self.opened.clone() else { return };
        if self.shown(ctx).shell != shell {
            return;
        }
        if own {
            self.draft = None;
            self.request(ctx, Pending::Undo, ThemeRequest::Reset);
            return;
        }
        let mut draft = self.new_draft(ctx);
        draft.colors = colours;
        self.draft = Some(draft);
        self.undoing = true;
        self.send_draft(ctx);
        if self.pending.is_none() && self.draft.is_none() {
            // Already the colours in use: nothing to send.
            self.undoing = false;
            self.say(UNDONE, false);
        }
    }

    /// "Colors changed", worded apart from the line before so it is heard.
    fn say_changed(&mut self) {
        let again = self.message.as_ref().is_some_and(|(m, _)| m == CHANGED);
        self.say(if again { CHANGED_AGAIN } else { CHANGED }, false);
    }

    /// Writes everything into ThemesState.
    fn show(&mut self, ctx: &Ctx) {
        let active = self.active(ctx);
        let shown = self.shown(ctx);
        let can_undo = self.can_undo(ctx);
        let state = ctx.ui.global::<ThemesState>();

        let cards: Vec<ShellCard> = shells()
            .into_iter()
            .map(|s| {
                let in_use = s.id == active.shell;
                let skin =
                    if in_use { active.clone() } else { Self::look_of(ctx, &s.id).unwrap_or_else(|| safe_skin(&s.id)) };
                ShellCard {
                    in_use,
                    description: description(&s.id).into(),
                    look: self.preview_look(ctx, &skin),
                    id: s.id.as_str().into(),
                    name: s.name.as_str().into(),
                }
            })
            .collect();
        state.set_shells(ModelRc::new(VecModel::from(cards)));

        let roles: Vec<RoleItem> = colour::ROLE_NAMES
            .iter()
            .enumerate()
            .map(|(i, (key, name))| RoleItem {
                key: (*key).into(),
                name: (*name).into(),
                colour: color(colour::role(&shown.colors, i)),
                chosen: i == self.role,
            })
            .collect();
        let rows: Vec<RoleRow> = roles
            .chunks(if ctx.ui.global::<Tokens>().get_large_text() { 1 } else { 2 })
            .map(|c| RoleRow { items: ModelRc::new(VecModel::from(c.to_vec())) })
            .collect();
        state.set_role_rows(ModelRc::new(VecModel::from(rows)));
        state.set_role_name(colour::ROLE_NAMES[self.role].1.into());

        let now = colour::role(&shown.colors, self.role).rgb();
        let swatches = ctx.ui.global::<Tokens>().get_swatches();
        let chosen = swatches.iter().position(|c| (c.red(), c.green(), c.blue()) == now);
        state.set_swatch_chosen(chosen.map_or(-1, |i| i as i32));

        state.set_can_undo(can_undo);
        let warnings: Vec<SharedString> = colour::contrast_warnings(&shown).into_iter().map(Into::into).collect();
        state.set_warnings(ModelRc::new(VecModel::from(warnings)));
        state.set_safe(ctx.shared.safe_theme);
        state.set_own_picture(active.wallpaper.reference.starts_with("user:"));
        let sets: Vec<ChoiceData> = presets(&active.shell)
            .into_iter()
            .map(|p| ChoiceData { value: p.id.into(), label: p.name.into(), disabled: false })
            .collect();
        state.set_presets(ModelRc::new(VecModel::from(sets)));
        state.set_preset(preset_of(&active).unwrap_or_default().into());
        let (status, warning) = self.message.clone().unwrap_or_default();
        state.set_status(status.into());
        state.set_status_warning(warning);

        // The highlighted look plays in the preview; otherwise the colours shown.
        self.show_options(ctx, &active.shell);
        let other = self.highlighted.as_ref().filter(|h| **h != active.shell).and_then(|h| Self::look_of(ctx, h));
        let (skin, caption) = match other {
            Some(skin) => {
                let caption = format!("Preview: {}", shell_name(&skin.shell));
                (skin, caption)
            }
            None => (shown, format!("Preview: {}", shell_name(&active.shell))),
        };
        let look = self.preview_look(ctx, &skin);
        state.set_preview(look);
        state.set_caption(caption.into());
    }

    fn preview_look(&mut self, ctx: &Ctx, skin: &SkinV1) -> PreviewLook {
        preview_look(ctx.ui, ctx.shared, skin, |reference| self.picture(reference))
    }

    /// A ready-made set, in use with one press, like any colour change.
    fn choose_preset(&mut self, ctx: &mut Ctx, id: &str) {
        if self.refused_in_safe_mode(ctx) {
            return;
        }
        let shell = self.active(ctx).shell;
        let Some(skin) = preset_skin(&shell, id) else { return };
        let base = self.shown(ctx).colors;
        self.draft = Some(Draft { shell, base, colors: skin.colors.clone(), preset: Some(skin) });
        self.undoing = false;
        self.send_draft(ctx);
    }

    /// The look in use back to how it comes: colours, settings and widgets.
    fn reset(&mut self, ctx: &mut Ctx) {
        let shell = self.active(ctx).shell;
        self.request(ctx, Pending::Reset, ThemeRequest::ResetShell { shell });
    }

    fn choose_shell(&mut self, ctx: &mut Ctx, shell: &str) {
        let active = self.active(ctx);
        if shell == active.shell {
            self.say(format!("{} is already in use.", shell_name(shell)), false);
            return;
        }
        self.request(ctx, Pending::Shell, ThemeRequest::Shell { shell: shell.into() });
    }

    // The daemon exports the saved skin: changes not saved yet are not in the code.
    fn export(&mut self, ctx: &mut Ctx) {
        self.request(ctx, Pending::Export, ThemeRequest::Export);
    }

    fn show_code(&self, ctx: &Ctx, text: &str) {
        ctx.ui.global::<ThemesState>().set_code(text.into());
        let said = "This is your theme code. Type it on another TV, or copy it. The dashes only help reading: you can leave them out.";
        self.export_say(ctx, said, false);
    }

    fn picture_say(&self, ctx: &Ctx, text: &str, warning: bool) {
        let state = ctx.ui.global::<ThemesState>();
        state.set_picture_status(text.into());
        state.set_picture_warning(warning);
    }

    fn import(&mut self, ctx: &mut Ctx) {
        let pasted = ctx.ui.global::<ThemesState>().get_pasted().trim().to_string();
        if pasted.is_empty() {
            self.share_say(ctx, "Paste a theme code into the box first.", true);
            return;
        }
        self.request(ctx, Pending::Import, ThemeRequest::Import { code: pasted });
    }
}

/// Copy and Paste in a browser. The text boxes' own clipboard functions work
/// there only inside the browser's copy and paste events, so the page is asked;
/// it answers later, and only then does the screen say what happened.
#[cfg(target_arch = "wasm32")]
mod clipboard {
    use launcher_core::host;
    use slint::ComponentHandle;

    use crate::{AppWindow, ThemesState};

    /// Changes the screen on the event loop's next turn.
    fn show(ui: slint::Weak<AppWindow>, change: impl FnOnce(&ThemesState) + Send + 'static) {
        let _ = slint::invoke_from_event_loop(move || {
            let Some(ui) = ui.upgrade() else { return };
            change(&ui.global::<ThemesState>());
            crate::app::look_again();
        });
    }

    pub fn copy(ui: &AppWindow) {
        let code = ui.global::<ThemesState>().get_code();
        let ui = ui.as_weak();
        let copied = move |done: bool| {
            show(ui, move |state| {
                let said = if done {
                    "The code is copied."
                } else {
                    "The browser did not copy the code. Type it on the other TV."
                };
                state.set_export_status(said.into());
                state.set_export_warning(!done);
            });
        };
        host::copy_text(&code, Box::new(copied));
    }

    pub fn paste(ui: &AppWindow) {
        let ui = ui.as_weak();
        let pasted = move |text: Option<String>| {
            show(ui, move |state| {
                let (said, warning) = match text.as_deref().map(str::trim) {
                    Some("") => ("Nothing to paste. Copy a theme code first.", true),
                    Some(code) => {
                        state.set_pasted(code.into());
                        ("Pasted. Choose “Use this code”.", false)
                    }
                    None => ("The browser did not let Tenfoot paste. Type the code instead.", true),
                };
                state.set_share_status(said.into());
                state.set_share_warning(warning);
            });
        };
        host::paste_text(Box::new(pasted));
    }
}

/// The tiles the previews show: the Living Room's rows without the Settings
/// tile (its header has the Settings button).
fn show_tiles(ctx: &Ctx) {
    preview_tiles(ctx.ui, ctx.shared);
}

/// `show_tiles` for the setup wizard's Look step, which draws the same miniatures.
pub(crate) fn preview_tiles(ui: &AppWindow, shared: &Shared) {
    let settings = TileAction::Screen("settings".into());
    let rows: Vec<Row> = shared
        .rows
        .iter()
        .map(|r| Row { tiles: r.tiles.iter().filter(|t| t.action != settings).cloned().collect(), ..r.clone() })
        .filter(|r| !r.tiles.is_empty())
        .collect();
    let state = ui.global::<ThemesState>();
    state.set_pv_rows(data::rows_model(ui, &rows));
    // The look in use can draw the icons in its own colours (Themed icons).
    let (shell, accent) = match &shared.look {
        Some(look) => (look.skin.shell.clone(), Some(color(&look.skin.colors.accent))),
        None => (shared.home.clone(), default_skin(&shared.home).map(|s| color(&s.colors.accent))),
    };
    let tones = accent.and_then(|a| shared.icon_tones(&shell, a));
    let icons = ui.global::<PreviewIcons>();
    icons.set_toned(tones.is_some());
    icons.set_shell(shell.as_str().into());
    icons.set_rows(if tones.is_some() { data::rows_model_in(ui, &rows, tones) } else { Default::default() });
}

/// A look as the miniatures draw it (the Themes cards and preview, and the
/// setup wizard's Look step). `picture` loads a wallpaper by its reference.
pub(crate) fn preview_look(
    ui: &AppWindow,
    shared: &Shared,
    skin: &SkinV1,
    picture: impl FnOnce(&str) -> Option<Image>,
) -> PreviewLook {
    let c = &skin.colors;
    let scrim = color(&c.scrim);
    let tokens = ui.global::<Tokens>();
    // The picture in use is already loaded: show it rather than a second copy.
    let live = shared.look.as_ref().is_some_and(|l| l.skin.wallpaper.reference == skin.wallpaper.reference);
    let (has_wallpaper, live_wallpaper, wallpaper) = if live && tokens.get_has_wallpaper() {
        (true, true, Image::default())
    } else {
        match picture(&skin.wallpaper.reference) {
            Some(img) => (true, false, img),
            None => (false, false, Image::default()),
        }
    };
    let backdrop = if skin.shell == blue_bar::ID { blue_bar::backdrop(color(&c.accent)) } else { None };
    PreviewLook {
        own_backdrop: backdrop.is_some(),
        backdrop: backdrop.unwrap_or_default(),
        shell: skin.shell.as_str().into(),
        name: skin.name.as_str().into(),
        background: color(&c.background),
        surface: color(&c.surface),
        surface_strong: color(&c.surface_strong),
        text: color(&c.text),
        text_muted: color(&c.text_muted),
        accent: color(&c.accent),
        on_accent: color(&c.on_accent),
        scrim: scrim.with_alpha(1.0),
        scrim_strength: f32::from(scrim.alpha()) / 128.0,
        font_body: skin.fonts.body.as_str().into(),
        font_display: skin.fonts.display.as_str().into(),
        radius_tile: skin.radii.tile as f32,
        radius_card: skin.radii.card as f32,
        radius_dock: skin.radii.dock as f32,
        has_wallpaper,
        live_wallpaper,
        wallpaper,
    }
}

/// A wallpaper by its reference (`bundled:<id>`, or the person's own
/// `user:<file>` in the config folder's `wallpapers`), loaded, or None.
pub(crate) fn load_wallpaper(reference: &str) -> Option<Image> {
    bundled_wallpaper(reference).or_else(|| user_wallpaper(reference)).and_then(|p| crate::core::pictures::open(&p))
}

/// `user:<file>` as a file of the config folder's `wallpapers`, if it is there.
fn user_wallpaper(reference: &str) -> Option<PathBuf> {
    let file = reference.strip_prefix("user:").filter(|f| !f.contains(['/', '\\']) && !f.contains(".."))?;
    let path = launcher_core::config::ConfigPaths::from_env()?.wallpapers_dir().join(file);
    launcher_core::host::is_file(&path).then_some(path)
}

/// `bundled:<id>` as a file of themes/default/wallpapers, if it is there.
fn bundled_wallpaper(reference: &str) -> Option<PathBuf> {
    let id = reference.strip_prefix("bundled:")?;
    let dir = crate::skin::find_assets()?.join("themes/default/wallpapers");
    ["jpg", "png", "webp"].iter().map(|e| dir.join(format!("{id}.{e}"))).find(|p| launcher_core::host::is_file(p))
}

impl Screen for Themes {
    fn enter(&mut self, ctx: &mut Ctx, view: &str) {
        self.highlighted = None;
        self.message = None;
        // A colour change sent before Themes was left is still on its way.
        if self.pending != Some(Pending::Save) {
            self.draft = None;
            self.pending = None;
            self.queued = None;
            self.saving = None;
            self.undoing = false;
        }
        self.role = 0;
        self.remember_opened(ctx);
        let state = ctx.ui.global::<ThemesState>();
        state.set_code(SharedString::new());
        state.set_pasted(SharedString::new());
        state.set_share_status(SharedString::new());
        state.set_share_warning(false);
        state.set_options_status(SharedString::new());
        state.set_export_status(SharedString::new());
        state.set_export_warning(false);
        state.set_files_status(SharedString::new());
        state.set_files_warning(false);
        self.picture_say(ctx, "", false);
        show_tiles(ctx);
        self.show(ctx);
        self.show_files(ctx);
        // The folder may have changed since last time (a USB copy, another TV).
        ctx.send(UiMessage::Theme(ThemeRequest::CodeFiles));
        match view {
            "colours" => ctx.focus_item("themes-role-background"),
            "share" => ctx.focus_item("themes-export"),
            "files" => ctx.focus_item("themes-files-again"),
            "options" => {
                let shell = self.active(ctx).shell;
                if let Some(first) = find_shell(&shell).and_then(|i| i.options.first().cloned()) {
                    let value = ctx.shared.shell_option(&shell, &first.id);
                    ctx.focus_item(&format!("{OPTION}{}-{value}", first.id));
                }
            }
            _ => {}
        }
    }

    /// Colours picked are still sent (the person saw them in use); the other
    /// requests' answers are for this screen only and are dropped.
    fn arrow(&mut self, ctx: &mut Ctx, from: &str, action: launcher_core::protocol::Action) -> Option<String> {
        use launcher_core::protocol::Action;
        self.previous_inset?;
        let tokens = ctx.ui.global::<crate::Tokens>();
        let direction = if matches!(action, Action::Right | Action::Down) { 1.0 } else { -1.0 };
        let next = tokens.get_screen_inset() + direction * tokens.get_inset_step();
        tokens.set_screen_inset(next.clamp(0.0, tokens.get_inset_limit()));
        Some(from.to_owned())
    }

    fn back(&mut self, ctx: &mut Ctx, key: &str) {
        if key == "fit" {
            if let Some(old) = self.previous_inset.take() {
                ctx.ui.global::<crate::Tokens>().set_screen_inset(old);
            }
            ctx.pop_back("fit");
            ctx.ui.global::<ThemesState>().set_fitting(false);
            ctx.focus_item("themes-fit");
        }
    }

    fn leave(&mut self, ctx: &mut Ctx) {
        if let Some(old) = self.previous_inset.take() {
            ctx.ui.global::<crate::Tokens>().set_screen_inset(old);
        }
        ctx.ui.global::<ThemesState>().set_fitting(false);
        self.highlighted = None;
        self.queued = None;
        if self.pending != Some(Pending::Save) {
            self.pending = None;
            self.send_draft(ctx);
        }
        ctx.ui.global::<ThemesState>().set_pasted(SharedString::new());
    }

    fn picked(&mut self, ctx: &mut Ctx, key: &str, path: &str) {
        if key == OWN_PICTURE {
            self.picture_say(ctx, &format!("Putting {} in…", folder_name(path)), false);
            let file = Some(path.to_owned());
            self.request(ctx, Pending::Wallpaper { own: true }, ThemeRequest::Wallpaper { file });
        }
    }

    fn select(&mut self, ctx: &mut Ctx, item: &str) {
        match item {
            "themes-fit" => {
                self.previous_inset = Some(ctx.ui.global::<crate::Tokens>().get_screen_inset());
                ctx.ui.global::<crate::Focus>().set_scroll_y(0.0);
                ctx.ui.global::<ThemesState>().set_fitting(true);
                ctx.push_back("fit");
                ctx.focus_item("fit-save");
                return;
            }
            "fit-save" => {
                self.previous_inset = None;
                let pixels = ctx.ui.global::<crate::Tokens>().get_screen_inset() as u32;
                ctx.send(UiMessage::ScreenInset { pixels });
                self.back(ctx, "fit");
                return;
            }
            "themes-back" => {
                ctx.close();
                return;
            }
            "themes-lighter" | "themes-darker" => {
                let step = if item == "themes-lighter" { STEP } else { -STEP };
                let now = colour::role(&self.shown(ctx).colors, self.role).clone();
                self.set_colour(ctx, colour::adjust_lightness(&now, step));
            }
            "themes-undo" => {
                self.undo(ctx);
                // Undo goes away with nothing left to undo: the focus moves on.
                ctx.focus_item("themes-reset");
            }
            "themes-reset" => self.reset(ctx),
            "themes-export" => self.export(ctx),
            #[cfg(target_arch = "wasm32")]
            "themes-copy" => clipboard::copy(ctx.ui),
            #[cfg(target_arch = "wasm32")]
            "themes-paste" => clipboard::paste(ctx.ui),
            #[cfg(not(target_arch = "wasm32"))]
            "themes-copy" => {
                self.copy_requests += 1;
                ctx.ui.global::<ThemesState>().set_copy_request(self.copy_requests);
                self.export_say(ctx, "The code is copied.", false);
            }
            #[cfg(not(target_arch = "wasm32"))]
            "themes-paste" => {
                self.paste_requests += 1;
                ctx.ui.global::<ThemesState>().set_paste_request(self.paste_requests);
            }
            CODE_BOX => {
                let initial = ctx.ui.global::<ThemesState>().get_pasted().to_string();
                ctx.request_text(TextRequest {
                    key: CODE_BOX.into(),
                    mode: TextMode::Text,
                    title: "Theme code from someone else".into(),
                    initial,
                    // A pasted code may be wrapped over lines: twice the
                    // code's own limit, as the import reads it.
                    max_len: Some(launcher_core::theme::code::MAX_CODE_CHARS * 2),
                });
                return;
            }
            "themes-import" => self.import(ctx),
            "themes-export-file" => self.request(ctx, Pending::ExportFile, ThemeRequest::ExportFile),
            "themes-files-again" => {
                ctx.send(UiMessage::Theme(ThemeRequest::CodeFiles));
                self.files_say(ctx, "", false);
            }
            // A new picture saves the look in use: a colour change still on
            // its way goes first, so neither replaces the other.
            OWN_PICTURE | LOOK_PICTURE if self.draft.is_some() || self.pending == Some(Pending::Save) => {
                self.picture_say(ctx, WAIT, true);
                ctx.focus_item(item);
                return;
            }
            OWN_PICTURE => {
                self.picture_say(ctx, "", false);
                ctx.pick(OWN_PICTURE, "Choose a background", BrowseWant::Picture);
                return;
            }
            LOOK_PICTURE => {
                self.request(ctx, Pending::Wallpaper { own: false }, ThemeRequest::Wallpaper { file: None });
            }
            _ => {
                if let Some(rest) = item.strip_prefix(OPTION) {
                    self.choose_option(ctx, rest);
                } else if let Some(rest) = item.strip_prefix(OPTION_SWATCH) {
                    self.choose_option_swatch(ctx, rest);
                } else if let Some(file) = item.strip_prefix(FILE).and_then(|n| n.parse::<usize>().ok()) {
                    if let Some(name) = self.files.get(file).cloned() {
                        self.files_say(ctx, &format!("Reading “{name}”…"), false);
                        self.request(ctx, Pending::ImportFile, ThemeRequest::ImportFile { file: name });
                    }
                } else if let Some(id) = item.strip_prefix(PRESET) {
                    self.choose_preset(ctx, id);
                } else if let Some(shell) = item.strip_prefix("themes-shell-") {
                    self.choose_shell(ctx, shell);
                } else if let Some(key) = item.strip_prefix("themes-role-") {
                    if let Some(i) = colour::ROLE_NAMES.iter().position(|(k, _)| *k == key) {
                        self.role = i;
                    }
                } else if let Some(n) = item.strip_prefix("themes-swatch-") {
                    let swatches = ctx.ui.global::<Tokens>().get_swatches();
                    if let Some(c) = n.parse::<usize>().ok().and_then(|n| swatches.row_data(n.wrapping_sub(1))) {
                        let now = colour::role(&self.shown(ctx).colors, self.role).clone();
                        self.set_colour(ctx, colour::with_alpha_of((c.red(), c.green(), c.blue()), &now));
                    }
                } else {
                    return;
                }
            }
        }
        self.show(ctx);
    }

    fn focus_changed(&mut self, ctx: &mut Ctx, item: &str) {
        let highlighted = item.strip_prefix("themes-shell-").map(str::to_string);
        if highlighted != self.highlighted {
            self.highlighted = highlighted;
            self.show(ctx);
        }
    }

    /// The theme code, from the core (`request_text`): shown as it is typed;
    /// Done (or Enter) uses it at once.
    fn text_entered(&mut self, ctx: &mut Ctx, key: &str, text: &str, done: bool) {
        if key != CODE_BOX {
            return;
        }
        ctx.ui.global::<ThemesState>().set_pasted(text.into());
        if done && !text.trim().is_empty() {
            self.import(ctx);
        }
    }

    fn message(&mut self, ctx: &mut Ctx, message: &DaemonMessage) {
        // The file list is not an answer to anything pending: it may come at any time.
        if let DaemonMessage::ThemeCodeFiles { folder, files, saved } = message {
            self.files.clone_from(files);
            ctx.ui.global::<ThemesState>().set_codes_folder(folder.as_str().into());
            self.show_files(ctx);
            if let Some(file) = saved {
                let said = format!("Saved as “{file}” in the folder under Theme code files.");
                self.export_say(ctx, &said, false);
            }
            return;
        }
        if self.pending.is_none() && !matches!(message, DaemonMessage::Skin { .. }) {
            return;
        }
        match message {
            DaemonMessage::Skin { skin, shell, safe } => {
                match self.pending.take() {
                    // Safe theme mode shows its own look whatever is saved: its
                    // skin answers a change only after the skin file changed.
                    Some(Pending::Save)
                        if (*safe && self.skin_file_changed) || (!*safe && self.saved_now(skin.as_deref())) =>
                    {
                        self.saving = None;
                        self.skin_file_changed = false;
                        // Later picks (or a request) waited for this answer: they go now.
                        self.next(ctx);
                        if self.pending.is_none() {
                            match (self.undoing, *safe) {
                                (true, _) => self.say(UNDONE, false),
                                (false, true) => self.say(CHANGED_SAFE, false),
                                (false, false) => self.say_changed(),
                            }
                            self.undoing = false;
                        }
                    }
                    // Not the change's answer (a reconnect, another change): keep waiting.
                    Some(Pending::Save) => self.pending = Some(Pending::Save),
                    Some(Pending::Reset) => {
                        self.draft = None;
                        self.remember_opened(ctx);
                        let name = shell_name(shell);
                        self.say(format!("{name} is back to how it comes: its colors, settings and widgets."), false);
                    }
                    Some(Pending::Shell) => {
                        self.draft = None;
                        self.remember_opened(ctx);
                        self.say(NEW_LOOK, false);
                    }
                    Some(Pending::Undo) => self.say(UNDONE, false),
                    Some(Pending::Wallpaper { own }) => {
                        let said = if own {
                            "Your picture is the background now."
                        } else {
                            "The look’s own picture is back."
                        };
                        self.picture_say(ctx, said, false);
                        ctx.focus_item(OWN_PICTURE);
                    }
                    Some(p @ (Pending::Import | Pending::ImportFile)) => {
                        self.draft = None;
                        self.remember_opened(ctx);
                        let file = p == Pending::ImportFile;
                        let name = skin.as_ref().map(|s| s.name.clone()).unwrap_or_else(|| shell_name(shell));
                        self.import_say(ctx, file, &format!("The look “{name}” is in use."), false);
                        self.pending = Some(Pending::ImportNotice { file });
                    }
                    other => self.pending = other,
                }
                // A colour picked (or a request made) while another waited goes now.
                self.next(ctx);
                self.show(ctx);
            }
            DaemonMessage::ConfigChanged { what: ConfigFile::Skin } if self.pending == Some(Pending::Save) => {
                self.skin_file_changed = true;
            }
            DaemonMessage::Notice { message } => {
                if let Some(Pending::ImportNotice { file }) = self.pending.take() {
                    self.import_say(ctx, file, message, corrected(message));
                    self.next(ctx);
                    self.show(ctx);
                }
            }
            DaemonMessage::ThemeCode { code }
                if matches!(self.pending, Some(Pending::Export | Pending::ExportFile)) =>
            {
                self.pending = None;
                self.show_code(ctx, code);
                // The code shows under the Copy button: going there brings it into view.
                ctx.focus_item("themes-copy");
                self.next(ctx);
                self.show(ctx);
            }
            DaemonMessage::ThemeError { message } => {
                match self.pending.take() {
                    Some(Pending::Export | Pending::ExportFile) => self.export_say(ctx, message, true),
                    Some(Pending::Import) => self.share_say(ctx, message, true),
                    Some(Pending::ImportFile) => self.files_say(ctx, message, true),
                    Some(Pending::Wallpaper { .. }) => self.picture_say(ctx, message, true),
                    // A refused colour change: the colours in use stay, and
                    // the picks that waited behind it go with it.
                    Some(Pending::Save) => {
                        self.forget_changes();
                        self.say(message.clone(), true);
                    }
                    _ => self.say(message.clone(), true),
                }
                self.next(ctx);
                self.show(ctx);
            }
            _ => {}
        }
    }

    /// The link dropped: what waited for an answer was lost with it, and the
    /// editor shows the colours in use again.
    fn link_lost(&mut self, ctx: &mut Ctx) {
        let waited = self.pending.take().is_some();
        self.queued = None;
        self.forget_changes();
        if waited {
            self.say(LOST, true);
        }
        self.show(ctx);
    }

    fn skin_changed(&mut self, ctx: &mut Ctx, _look: &crate::skin::Look) {
        self.show(ctx);
    }

    fn data_changed(&mut self, ctx: &mut Ctx) {
        show_tiles(ctx);
        // The text size decides how many colour roles fit on a row.
        self.show(ctx);
    }
}
