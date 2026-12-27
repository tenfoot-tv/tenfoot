//! The daemon as a part of the Android app.

use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::sync::Arc;

use launcher_core::config::ConfigPaths;

use super::apps::{self, AndroidAppScan};
use super::desktop::{AndroidDesktop, Front};
use super::installer::ApkInstaller;
use super::network::AndroidNetwork;
use crate::supervisor::{Hooks, Options, UiCommand, run_with_desktop};

/// Runs until the person leaves Tenfoot. `ui` is the daemon's end of the
/// line to the screens, which speaks the same messages as the pipe on a PC.
pub fn run(paths: ConfigPaths, ui: UnixStream, front: Arc<Front>) {
    let opts = Options {
        profiles_root: paths.root.join("profiles"),
        paths,
        ui: UiCommand { program: PathBuf::from("tenfoot"), args: Vec::new() },
        browsers: Default::default(),
        too_old: Vec::new(),
        echo_log: true,
    };
    let hooks = Hooks {
        start_pipes: Some(Box::new(move |incoming, outbox| {
            if let Err(e) = crate::ipc::pipe::serve_stream(ui, incoming, outbox) {
                eprintln!(
                    "MISSING: the line between Tenfoot's screens and its background part ({e})  How to fix: restart Tenfoot"
                );
            }
        })),
        network: Some(Arc::new(AndroidNetwork)),
        apps: Some(Arc::new(AndroidAppScan::default())),
        installer: Some(Arc::new(ApkInstaller)),
        ..Hooks::default()
    };
    run_with_desktop(AndroidDesktop::new(front, apps::start), opts, hooks);
}
