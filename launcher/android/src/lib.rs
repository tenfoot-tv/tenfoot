//! Tenfoot on Android TV. Android starts one activity; it shows the same
//! screens as `tenfoot.exe`. There is no daemon there: until the Android half
//! of the daemon link exists, the sample link answers (docs/android-tv-plan.md).
#![cfg(target_os = "android")]

use std::path::Path;

use slint::android::AndroidApp;

/// The app's own files on the device, unpacked from the package at each start
/// because the screens read pictures as files.
const ASSET_FOLDERS: &[&str] = &["themes/default/wallpapers"];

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

fn run(app: AndroidApp) -> Result<(), slint::PlatformError> {
    slint::android::init(app).map_err(|e| e.to_string())?;
    let options = tenfoot_ui::app::Options { offline: true, manage_window: true, ..Default::default() };
    // The size is only a wish here: Android gives the whole screen.
    let _app = tenfoot_ui::offline_app(options, (1920, 1080))?;
    slint::run_event_loop()
}
