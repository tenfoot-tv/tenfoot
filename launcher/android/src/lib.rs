//! Tenfoot on Android TV. Android starts one activity; it shows the same
//! screens as `tenfoot.exe`, and the daemon runs beside them on a thread of the
//! same app (docs/android-tv-plan.md).
#![cfg(target_os = "android")]

use std::os::unix::net::UnixStream;
use std::path::Path;
use std::sync::Arc;

use launcher_core::config::ConfigPaths;
use launcherd::platform::android::desktop::Front;
use slint::ComponentHandle;
use slint::android::AndroidApp;
use slint::android::android_activity::{MainEvent, PollEvent};
use tenfoot_ui::app::{self, App, Options};
use tenfoot_ui::link::{Inbox, pipe::PipeLink};

/// The app's own files on the device, unpacked from the package at each start
/// because the screens read pictures as files.
const ASSET_FOLDERS: &[&str] = &["themes/default/wallpapers", "resources/icons", "resources/logos"];

// SAFETY: Android's native activity looks this name up; nothing else in the
// app defines it.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
fn android_main(app: AndroidApp) {
    if let Some(home) = app.internal_data_path() {
        if let Err(e) = unpack(&app, &home) {
            eprintln!("MISSING: Tenfoot's pictures ({e})  How to fix: install Tenfoot again");
        }
        // `skin::find_assets` looks here.
        let _ = std::env::set_current_dir(&home);
        launcher_core::android::set_home(home);
    }
    if let Err(e) = run(app) {
        eprintln!("MISSING: a window for the home screen ({e})  How to fix: restart Tenfoot");
    }
}

fn unpack(app: &AndroidApp, home: &Path) -> std::io::Result<()> {
    use std::ffi::CString;
    let assets = app.asset_manager();
    for folder in ASSET_FOLDERS {
        let Some(dir) = CString::new(*folder).ok().and_then(|f| assets.open_dir(&f)) else { continue };
        std::fs::create_dir_all(home.join(folder))?;
        for name in dir {
            let Ok(file) = name.to_str() else { continue };
            let path = format!("{folder}/{file}");
            let Some(mut asset) = CString::new(path.as_str()).ok().and_then(|p| assets.open(&p)) else { continue };
            std::fs::write(home.join(&path), asset.buffer()?)?;
        }
    }
    Ok(())
}

fn run(android: AndroidApp) -> Result<(), slint::PlatformError> {
    let front = Arc::new(Front::default());
    let seen = front.clone();
    slint::android::init_with_event_listener(android, move |event| match event {
        PollEvent::Main(MainEvent::Resume { .. }) => seen.resumed(),
        PollEvent::Main(MainEvent::Pause) => seen.paused(),
        _ => {}
    })
    .map_err(|e| e.to_string())?;

    let line = |e: std::io::Error| format!("the daemon connection: {e}");
    let paths = ConfigPaths::from_env().ok_or("Android gave the app no folder of its own")?;
    let (ours, daemons) = UnixStream::pair().map_err(line)?;
    std::thread::Builder::new()
        .name("launcherd".into())
        .spawn(move || {
            launcherd::platform::android::run(paths, daemons, front);
            // The person chose to leave Tenfoot.
            let _ = slint::quit_event_loop();
        })
        .map_err(line)?;

    let ui = tenfoot_ui::AppWindow::new()?;
    let link = PipeLink::start_with(ours, app::deliver, app::link_changed).map_err(line)?;
    let options = Options { manage_window: true, ..Options::default() };
    let app = App::new(ui.clone_strong(), options, Box::new(link), Inbox::default());
    ui.show()?;
    app.borrow_mut().start();
    slint::run_event_loop_until_quit()
}
