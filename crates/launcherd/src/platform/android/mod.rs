//! Android TV: the daemon runs inside the Tenfoot app, on its own thread
//! (`docs/android-tv-plan.md`). Android shows one app at a time and lets no
//! app see, close or move another, so `desktop` works with the two things
//! Tenfoot does know: which app it started, and whether Tenfoot itself is in
//! front. `apps`, `network` and `run` talk to Android and build only there.
//!
//! Needs device test: this has only run in Android's emulator so far.

#[cfg(target_os = "android")]
pub mod apps;
pub mod desktop;
#[cfg(target_os = "android")]
mod installer;
#[cfg(target_os = "android")]
pub mod network;
#[cfg(target_os = "android")]
mod run;

#[cfg(target_os = "android")]
pub use run::run;
