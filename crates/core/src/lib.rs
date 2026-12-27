//! Shared logic used by both `launcherd` and the launcher UI (plan §3.2).
//!
//! The contracts frozen in `docs/contracts.md` live here: the app registry
//! (`apps`), the skin (`skin`), the config folder (`config`), browser command
//! lines (`browsers`) and the UI–daemon messages (`protocol`).

pub mod admin;
#[cfg(target_os = "android")]
pub mod android;
pub mod apps;
pub mod backup;
pub mod browsers;
pub mod buttons;
pub mod catalog;
pub mod changelog;
pub mod clock;
pub mod config;
pub mod desktop_entry;
pub mod files;
pub mod games;
pub mod host;
pub mod icons;
pub mod levels;
pub mod players;
pub mod protocol;
pub mod sentences;
pub mod shortcut;
pub mod skin;
pub mod theme;
pub mod voice;
pub mod weather;
