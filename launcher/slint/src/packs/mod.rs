//! Shell packs (spike 0.14, feature `shell-packs`): a whole home screen as a
//! folder of `.slint` files, pictures and a `pack.json`, compiled at run time
//! by slint-interpreter and shown inside the core's window.
//!
//! - `scan`: what a pack may contain (checked before compiling);
//! - `manifest`: pack.json, its settings and widget slots;
//! - `load`: compiling the pack against the "@tenfoot" API;
//! - `bridge`: the core's values into the pack, the pack's clicks to the core;
//! - `check`: the self-check that runs the contract rules on a pack, and
//!   times its focus moves against the built-in Dock;
//! - `ring`: where the core draws the focus ring over a pack;
//! - `runtime`: the ring following the focus, and the fallback to the
//!   built-in shell when a pack stops working;
//! - `failures`: packs that stopped working, remembered until they change.
//!
//! The screen itself is `screens::pack` (id "pack"): it builds the pack's
//! component in `PackHost` (ui/pack-host/on) and turns focus ids into actions.
//! See spikes/0.14-shell-packs/API.md and RESULTS.md.

pub mod bridge;
pub mod check;
pub mod failures;
pub mod load;
pub mod manifest;
pub mod ring;
pub mod runtime;
pub mod scan;

use std::cell::RefCell;
use std::rc::Rc;

pub use load::{LoadedPack, load};

/// The registry id of the screen that shows a pack.
pub const SCREEN: &str = "pack";

thread_local! {
    static ACTIVE: RefCell<Option<Rc<LoadedPack>>> = const { RefCell::new(None) };
}

/// Makes `pack` the one the "pack" screen shows (before the window is built).
pub fn activate(pack: LoadedPack) {
    ACTIVE.with(|a| *a.borrow_mut() = Some(Rc::new(pack)));
}

pub fn deactivate() {
    ACTIVE.with(|a| *a.borrow_mut() = None);
}

pub fn active() -> Option<Rc<LoadedPack>> {
    ACTIVE.with(|a| a.borrow().clone())
}

/// One line for the console about a pack that was refused.
pub fn refused(folder: &std::path::Path, problems: &[String]) -> String {
    let mut text = format!("The shell pack in {} was not used:", folder.display());
    for p in problems {
        text.push_str("\n  - ");
        text.push_str(p);
    }
    text.push_str("\nThe built-in shell is used instead.");
    text
}
