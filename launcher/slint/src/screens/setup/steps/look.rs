//! Step 9: the look (shell and its theme; setup/steps/Look.tsx) and the
//! on-screen keyboard (`uiSettings`, stored by the daemon at once). Each
//! shell is shown as a small still preview in its own skin colours.
//! `setLook` makes the daemon switch the shell (it answers with `skin` and
//! `display`), so the wizard itself becomes the live preview. The text size
//! has its own step ("textSize"); `setLook` keeps the size in use.

use std::cell::RefCell;
use std::collections::HashMap;

use launcher_core::protocol::{SetupRequest, UiMessage};
use launcher_core::theme::{default_skin, safe_skin};
use slint::Image;

use super::{Show, Step};
use crate::SetupChoice;
use crate::core::keyboard;
use crate::screens::setup::progress::LookChoice;
use crate::screens::setup::wiz::{Wiz, model, strings};

/// The shells, in the order of the shell list (launcher_core::theme::shells).
const SHELLS: [&str; 15] = [
    "living-room",
    "dock",
    "one-row",
    "lavender",
    "guide",
    "split",
    "pop-sticker",
    "rainy-window",
    "split-horizon",
    "horizon-minimal",
    "discover-rail",
    "crossbar",
    "nebula",
    "blue-bar",
    "estuary",
];

fn shell_name(id: &str) -> String {
    launcher_core::theme::find_shell(id).map_or_else(|| id.to_string(), |s| s.name)
}

/// `keyboard`: the choice just made, shown before the daemon confirms it.
/// `pictures`: the looks' wallpapers, loaded once while the step is open.
#[derive(Default)]
pub struct Look {
    keyboard: Option<launcher_core::config::OnScreenKeyboard>,
    pictures: RefCell<HashMap<String, Option<Image>>>,
}

impl Look {
    fn picture(&self, reference: &str) -> Option<Image> {
        self.pictures
            .borrow_mut()
            .entry(reference.to_string())
            .or_insert_with(|| crate::screens::themes::load_wallpaper(reference))
            .clone()
    }

    /// The saved choice with the text size in use (the "textSize" step may
    /// have changed it since).
    /// Nothing chosen yet: the home screen in use.
    fn current(progress: &crate::screens::setup::progress::Progress, shared: &crate::screens::Shared) -> LookChoice {
        let shell = progress.look.as_ref().map_or_else(|| shared.home.clone(), |l| l.shell.clone());
        LookChoice { shell, text_scale: shared.display.text_scale }
    }

    fn save(w: &mut Wiz, next: LookChoice) {
        w.request(SetupRequest::SetLook { shell: next.shell.clone(), text_scale: next.text_scale });
        w.update(|p| p.look = Some(next));
    }
}

impl Step for Look {
    fn select(&mut self, w: &mut Wiz, item: &str) {
        let look = Look::current(w.progress, w.ctx.shared);
        if let Some(shell) = item.strip_prefix("look-") {
            if SHELLS.contains(&shell) {
                Look::save(w, LookChoice { shell: shell.into(), ..look });
            }
        } else if let Some(choice) = item.strip_prefix("keyboard-").and_then(keyboard::from_value) {
            w.send(UiMessage::UiSettings {
                on_screen_keyboard: Some(choice),
                home_widgets: None,
                code_asks: None,
                show_now_playing: None,
                ui_sounds: None,
            });
            self.keyboard = Some(choice);
        }
    }

    fn show(&self, s: &Show) {
        s.state.set_intro(strings(&["Choose how the home screen looks and how you type.".into()]));
        let look = Look::current(s.progress, s.shared);
        // The same miniatures as the Themes cards: each look's own colours,
        // wallpaper and layout, over the rows on this TV.
        crate::screens::themes::preview_tiles(s.ui, s.shared);
        let previews = SHELLS
            .iter()
            .map(|id| {
                let skin = s
                    .shared
                    .shell_skins
                    .get(*id)
                    .cloned()
                    .or_else(|| default_skin(id))
                    .unwrap_or_else(|| safe_skin(id));
                crate::screens::themes::preview_look(s.ui, s.shared, &skin, |reference| self.picture(reference))
            })
            .collect();
        s.state.set_previews(model(previews));
        let looks = SHELLS
            .iter()
            .enumerate()
            .map(|(i, id)| {
                let chosen = look.shell == *id;
                SetupChoice {
                    id: format!("look-{id}").into(),
                    name: shell_name(id).into(),
                    detail: crate::screens::themes::description(id).into(),
                    mark: if chosen { "Chosen" } else { "Not chosen" }.into(),
                    pressed: chosen,
                    preview: i as i32,
                    ..SetupChoice::default()
                }
            })
            .collect();
        s.state.set_choices(model(looks));
        s.state.set_keyboard(keyboard::value_of(self.keyboard.unwrap_or(s.shared.keyboard)).into());
    }
}
