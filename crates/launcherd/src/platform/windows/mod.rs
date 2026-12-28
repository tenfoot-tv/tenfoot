//! Windows implementations of the platform traits. One file per Wave 2 owner
//! (see `platform/mod.rs`). Unsafe code is allowed only in these files, each
//! block with a `SAFETY` comment (CONTRIBUTING.md rule 9).

pub mod apps;
pub mod desktop;
pub mod dns;
pub mod firewall;
pub mod fullscreen;
pub mod hand;
pub mod hidden_process;
pub mod installer;
pub mod keyboard;
pub mod media;
pub mod network;
pub mod process;
pub mod processes;
pub mod scripts;
pub mod session;
pub mod sounds;
pub mod wake;
pub mod window_list;
