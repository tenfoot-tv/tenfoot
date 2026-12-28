//! In-memory platforms for tests: a scripted desktop with windows and process
//! trees, and a scripted session. They follow the traits in `platform/mod.rs`
//! and record every call so tests can assert on what the daemon did.
//!
//! `windows.rs` belongs to the launch-and-fullscreen agent, `session.rs` to the
//! autolaunch-and-shell-mode agent, `network.rs` to the network agent; each may
//! extend only its own file.

pub mod apps;
pub mod hand;
pub mod keyboard;
pub mod media;
pub mod network;
pub mod radio;
pub mod session;
pub mod windows;
