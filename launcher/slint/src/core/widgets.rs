//! Home-screen widgets in slots (plan amendments, "Home-screen widgets in
//! slots"). Each home shell declares fixed slots (an id, a size class, a
//! place); the widgets (clock, date, weather, network) are each on or off and
//! sit in one slot, drawn at that slot's size. The shell decides where the
//! slots are; people decide what goes in them (Settings, Home screen
//! widgets). Stored in config.json `homeWidgets` through the daemon
//! (`uiSettings`); a shell that is not stored shows its defaults, which draw
//! the home screen exactly as before.
//!
//! Only widgets with data today: no new data sources. Now playing is not a
//! slot widget: it has its own switch ("Show what's playing", config.json
//! `showNowPlaying`) and its own place on the homes that show it
//! (`screens::now_playing`). There is no "last opened" data yet.

use launcher_core::config::WidgetPlacement;

/// How big a slot draws its widget.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Size {
    /// The big clock, the weather card.
    Large,
    /// One line or a chip.
    Small,
}

/// One place on a shell's home screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Slot {
    pub id: &'static str,
    /// Where it is, in plain words ("Top left, big").
    pub name: &'static str,
    pub size: Size,
}

/// A shell's slots and where each widget is by default (widget, slot).
#[derive(Debug, PartialEq, Eq)]
pub struct ShellSlots {
    pub slots: &'static [Slot],
    pub defaults: &'static [(&'static str, &'static str)],
}

/// Every widget, in the order Settings lists them: id and name.
pub const WIDGETS: [(&str, &str); 4] =
    [("clock", "Clock"), ("date", "Date"), ("weather", "Weather"), ("network", "Network status")];

/// The slots of a home shell (`None`: a shell without slots, such as a pack).
pub fn shell_slots(shell: &str) -> Option<&'static ShellSlots> {
    match shell {
        "living-room" => Some(&crate::screens::living_room::SLOTS),
        "lavender" => Some(&crate::screens::lavender::SLOTS),
        "guide" => Some(&crate::screens::guide::SLOTS),
        "dock" => Some(&crate::screens::dock::SLOTS),
        "one-row" => Some(&crate::screens::living_room::SLOTS),
        "split" => Some(&crate::screens::split::SLOTS),
        "pop-sticker" => Some(&crate::screens::pop_sticker::SLOTS),
        "split-horizon" => Some(&crate::screens::split_horizon::SLOTS),
        "horizon-minimal" => Some(&crate::screens::split_horizon::MINIMAL_SLOTS),
        "discover-rail" => Some(&crate::screens::discover_rail::SLOTS),
        "crossbar" => Some(&crate::screens::crossbar::SLOTS),
        "nebula" => Some(&crate::screens::nebula::SLOTS),
        "blue-bar" => Some(&crate::screens::blue_bar::SLOTS),
        "estuary" => Some(&crate::screens::estuary::SLOTS),
        "rainy-window" => Some(&crate::screens::rainy_window::SLOTS),
        _ => None,
    }
}

pub fn widget_name(widget: &str) -> &'static str {
    WIDGETS.iter().find(|(id, _)| *id == widget).map_or("", |(_, name)| name)
}

/// Where every widget is on one shell: one entry per widget of [`WIDGETS`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Layout {
    shell: &'static ShellSlots,
    placements: Vec<WidgetPlacement>,
}

impl Layout {
    /// The shell's defaults, then what is stored, as far as it fits: unknown
    /// widgets and slots are left out, and of two widgets on in one slot the
    /// one listed first in [`WIDGETS`] stays on.
    pub fn resolve(shell: &'static ShellSlots, stored: Option<&[WidgetPlacement]>) -> Layout {
        let known_slot = |slot: &str| shell.slots.iter().any(|s| s.id == slot);
        let mut placements: Vec<WidgetPlacement> = WIDGETS
            .iter()
            .map(|(widget, _)| {
                let default = shell.defaults.iter().find(|(w, _)| w == widget).map(|(_, s)| *s);
                WidgetPlacement {
                    widget: (*widget).into(),
                    slot: default.or_else(|| shell.slots.first().map(|s| s.id)).unwrap_or_default().into(),
                    on: default.is_some(),
                }
            })
            .collect();
        for saved in stored.unwrap_or_default() {
            if let Some(p) = placements.iter_mut().find(|p| p.widget == saved.widget)
                && known_slot(&saved.slot)
            {
                p.slot.clone_from(&saved.slot);
                p.on = saved.on;
            }
        }
        let mut taken = Vec::new();
        for p in &mut placements {
            if p.on && taken.contains(&p.slot) {
                p.on = false;
            } else if p.on {
                taken.push(p.slot.clone());
            }
        }
        Layout { shell, placements }
    }

    pub fn slots(&self) -> &'static [Slot] {
        self.shell.slots
    }

    pub fn placements(&self) -> &[WidgetPlacement] {
        &self.placements
    }

    /// The widget shown in a slot ("" when it is empty).
    pub fn in_slot(&self, slot: &str) -> &str {
        self.placements.iter().find(|p| p.on && p.slot == slot).map_or("", |p| p.widget.as_str())
    }

    pub fn get(&self, widget: &str) -> Option<&WidgetPlacement> {
        self.placements.iter().find(|p| p.widget == widget)
    }

    /// Turns a widget on or off. A widget turned on whose slot is taken goes
    /// to the first free slot; with none free it stays off (`Err` says why).
    pub fn set_on(&mut self, widget: &str, on: bool) -> Result<(), String> {
        let free = self.shell.slots.iter().map(|s| s.id).find(|s| self.in_slot(s).is_empty());
        let mine = self.get(widget).ok_or_else(|| format!("There is no widget called {widget}."))?.clone();
        let slot = if !on || self.in_slot(&mine.slot).is_empty() || self.in_slot(&mine.slot) == widget {
            mine.slot
        } else {
            match free {
                Some(slot) => slot.to_string(),
                None => return Err("Every place is taken. Turn another widget off first.".into()),
            }
        };
        if let Some(p) = self.placements.iter_mut().find(|p| p.widget == widget) {
            p.on = on;
            p.slot = slot;
        }
        Ok(())
    }

    /// Moves a widget to a free slot (and shows it). A slot taken by another
    /// widget is refused, with the reason in plain words.
    pub fn move_to(&mut self, widget: &str, slot: &str) -> Result<(), String> {
        let Some(target) = self.shell.slots.iter().find(|s| s.id == slot) else {
            return Err("There is no such place on this home screen.".into());
        };
        let there = self.in_slot(slot);
        if !there.is_empty() && there != widget {
            return Err(format!(
                "The {} is already in that place ({}). Turn it off or move it first.",
                widget_name(there),
                target.name.to_lowercase()
            ));
        }
        let Some(p) = self.placements.iter_mut().find(|p| p.widget == widget) else {
            return Err(format!("There is no widget called {widget}."));
        };
        p.slot = slot.into();
        p.on = true;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    static SHELL: ShellSlots = ShellSlots {
        slots: &[
            Slot { id: "main", name: "Top left, big", size: Size::Large },
            Slot { id: "under", name: "Below it, small", size: Size::Small },
            Slot { id: "side", name: "Right side, big", size: Size::Large },
        ],
        defaults: &[("clock", "main"), ("date", "under"), ("weather", "side")],
    };

    fn place(widget: &str, slot: &str, on: bool) -> WidgetPlacement {
        WidgetPlacement { widget: widget.into(), slot: slot.into(), on }
    }

    #[test]
    fn defaults_fill_the_slots_and_a_widget_without_one_is_off() {
        let l = Layout::resolve(&SHELL, None);
        assert_eq!((l.in_slot("main"), l.in_slot("under"), l.in_slot("side")), ("clock", "date", "weather"));
        assert!(!l.get("network").unwrap().on);
    }

    #[test]
    fn stored_places_win_and_clashes_and_unknowns_are_dropped() {
        let stored = [
            place("weather", "main", true),
            place("clock", "side", true),
            place("date", "nowhere", true),
            place("x", "main", true),
        ];
        let l = Layout::resolve(&SHELL, Some(&stored));
        assert_eq!(l.in_slot("main"), "weather");
        assert_eq!(l.in_slot("side"), "clock");
        assert_eq!(l.in_slot("under"), "date", "an unknown slot keeps the default");
        let clash = [place("date", "main", true)];
        let l = Layout::resolve(&SHELL, Some(&clash));
        assert_eq!(l.in_slot("main"), "clock", "the first widget keeps the slot");
        assert!(!l.get("date").unwrap().on);
    }

    #[test]
    fn on_off_and_moving_to_a_free_slot() {
        let mut l = Layout::resolve(&SHELL, None);
        assert!(l.move_to("clock", "side").unwrap_err().contains("The Weather is already in that place"));
        l.set_on("date", false).unwrap();
        l.move_to("clock", "under").unwrap();
        assert_eq!((l.in_slot("main"), l.in_slot("under")), ("", "clock"));
        // Network turned on goes to the free slot; then every slot is taken.
        l.set_on("network", true).unwrap();
        assert_eq!(l.in_slot("main"), "network");
        assert!(l.set_on("date", true).is_err());
        assert!(!l.get("date").unwrap().on);
        l.set_on("weather", false).unwrap();
        l.set_on("date", true).unwrap();
        assert_eq!(l.in_slot("side"), "date");
    }
}
