//! No Dock (the owner's picks of 29 and 30 December 2026): the Dock without a
//! dock. Bare logos on the picture, the one the focus is on large and in its
//! own colours, and a large clock at the top left. Everything it does is the
//! Dock's (`dock`); this is only what differs. Drawn by ui/screens/no-dock/.

use super::Screen;
use super::dock::{self, Icons, Kind, SETTINGS, SONG};
use crate::core::widgets::{ShellSlots, Size, Slot};

pub const ID: &str = "no-dock";

pub static SLOTS: ShellSlots = ShellSlots {
    slots: &[
        Slot { id: "main", name: "Top left, big", size: Size::Large },
        Slot { id: "left", name: "Under it, first", size: Size::Small },
        Slot { id: "middle", name: "Under it, second", size: Size::Small },
        Slot { id: "right", name: "Top right", size: Size::Small },
    ],
    defaults: &[("clock", "main"), ("date", "left"), ("weather", "middle"), ("network", "right")],
};

static KIND: Kind = Kind {
    id: ID,
    slots: &SLOTS,
    order: &["main", "left", "middle", SONG, "right", SETTINGS],
    icons: Icons::Bare,
    across: None,
};

pub fn make() -> Box<dyn Screen> {
    dock::make_kind(&KIND)
}
