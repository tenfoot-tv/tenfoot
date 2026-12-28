//! Linux: the platform parts for an X11 session (Tenfoot's own runs Openbox).
//! `docs/linux-plan.md` says what each part stands for on Windows and what is
//! still missing. No unsafe code in this folder.
//!
//! Needs device test: everything here has only run on a build PC's invisible
//! test screen so far.

pub mod apps;
pub mod desktop;
pub mod hand;
pub mod hidden_process;
pub mod installer;
pub mod keyboard;
pub mod media;
pub mod network;
pub mod proc;
pub mod processes;
pub mod scripts;
pub mod session;
pub mod sound;
pub mod wake;
pub mod x11;

/// How long to wait before connecting to a D-Bus bus again: one bad message
/// from another program can end a connection (RUSTSEC-2026-0724, `deny.toml`).
const BUS_AGAIN: std::time::Duration = std::time::Duration::from_secs(5);
