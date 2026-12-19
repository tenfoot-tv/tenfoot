//! Home screen widgets: turning them on or off and moving them between the
//! shell's slots.

use super::*;

impl Settings {
    // ----- Home screen widgets -----

    pub(super) fn open_widgets(&mut self, ctx: &mut Ctx) {
        self.widgets_status.clear();
        self.show_widgets(ctx);
        self.show(ctx, WIDGETS_VIEW);
        ctx.push_back(WIDGETS_VIEW);
        ctx.focus_item("settings-back");
    }

    pub(super) fn leave_widgets(&mut self, ctx: &mut Ctx) {
        ctx.pop_back(WIDGETS_VIEW);
        self.show(ctx, "list");
        ctx.focus_item("settings-widgets");
    }

    /// The home shell's widgets as they are now (`None`: a shell without slots).
    pub(super) fn layout(ctx: &Ctx) -> Option<Layout> {
        let shell = shell_slots(&ctx.shared.home)?;
        Some(Layout::resolve(shell, ctx.shared.home_widgets.get(&ctx.shared.home).map(Vec::as_slice)))
    }

    pub(super) fn show_widgets(&self, ctx: &Ctx) {
        let s = state(ctx);
        let shell =
            launcher_core::theme::find_shell(&ctx.shared.home).map_or_else(|| ctx.shared.home.clone(), |s| s.name);
        let Some(layout) = Self::layout(ctx) else {
            s.set_widgets_note(format!("{shell} has no places for widgets.").into());
            s.set_widgets(model(Vec::new()));
            return;
        };
        s.set_widgets_note(format!("What the {shell} look shows, and where. Each place has its own size.").into());
        let widgets = WIDGETS
            .iter()
            .filter_map(|(id, name)| {
                let p = layout.get(id)?;
                let places = layout
                    .slots()
                    .iter()
                    .map(|slot| {
                        let there = layout.in_slot(slot.id);
                        let taken = !there.is_empty() && there != *id;
                        ChoiceData { value: slot.id.into(), label: slot.name.into(), disabled: taken }
                    })
                    .collect();
                Some(WidgetData {
                    id: (*id).into(),
                    name: (*name).into(),
                    on: p.on,
                    slot: p.slot.as_str().into(),
                    places: model(places),
                })
            })
            .collect();
        s.set_widgets(model(widgets));
        s.set_widgets_status(self.widgets_status.as_str().into());
        s.set_show_now_playing(self.now_playing.unwrap_or(ctx.shared.show_now_playing));
    }

    /// Turns a widget on or off, or moves it, and tells the daemon.
    pub(super) fn change_widget(&mut self, ctx: &mut Ctx, change: impl FnOnce(&mut Layout) -> Result<String, String>) {
        let Some(mut layout) = Self::layout(ctx) else { return };
        match change(&mut layout) {
            Ok(said) => {
                self.widgets_status = said;
                let widgets = HomeWidgets::from([(ctx.shared.home.clone(), layout.placements().to_vec())]);
                ctx.send(UiMessage::UiSettings {
                    on_screen_keyboard: None,
                    home_widgets: Some(widgets),
                    code_asks: None,
                    show_now_playing: None,
                    ui_sounds: None,
                });
            }
            Err(why) => self.widgets_status = why,
        }
        self.show_widgets(ctx);
    }

    pub(super) fn widgets_select(&mut self, ctx: &mut Ctx, item: &str) {
        // The weather's town is chosen in General (the brother looked for it here).
        if item == "widgets-weather-town" {
            ctx.pop_back(WIDGETS_VIEW);
            self.open_general(ctx);
            ctx.focus_item(TOWN_FIELD);
            return;
        }
        if item == NOW_PLAYING {
            // From the switch as shown, so a second quick press turns it back.
            let on = !self.now_playing.unwrap_or(ctx.shared.show_now_playing);
            self.now_playing = Some(on);
            self.widgets_status = format!("What's playing: {}.", if on { "on" } else { "off" });
            ctx.send(UiMessage::UiSettings {
                on_screen_keyboard: None,
                home_widgets: None,
                code_asks: None,
                show_now_playing: Some(on),
                ui_sounds: None,
            });
            // The switch turns at once; the daemon's `uiSettings` confirms it.
            state(ctx).set_show_now_playing(on);
            state(ctx).set_widgets_status(self.widgets_status.as_str().into());
            return;
        }
        if let Some(widget) = item.strip_prefix("widgets-on-") {
            let Some(on) = Self::layout(ctx).and_then(|l| l.get(widget).map(|p| !p.on)) else { return };
            let name = crate::core::widgets::widget_name(widget);
            self.change_widget(ctx, |l| {
                l.set_on(widget, on)?;
                Ok(format!("{name}: {}.", if on { "on" } else { "off" }))
            });
        } else if let Some(rest) = item.strip_prefix("widgets-place-") {
            let Some((widget, slot)) =
                WIDGETS.iter().find_map(|(id, _)| Some((*id, rest.strip_prefix(id)?.strip_prefix('-')?)))
            else {
                return;
            };
            let (widget, slot) = (widget.to_string(), slot.to_string());
            self.change_widget(ctx, |l| {
                l.move_to(&widget, &slot)?;
                let place = l.slots().iter().find(|s| s.id == slot).map_or("", |s| s.name);
                Ok(format!("{} is now at: {place}.", crate::core::widgets::widget_name(&widget)))
            });
        }
    }
}
