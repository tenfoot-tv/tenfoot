//! Tenfoot: the launcher's own window (plan §3.2).
//!
//! A borderless full-screen window that shows the built UI (embedded, no
//! development server). It never starts, closes or moves another program
//! (CONTRIBUTING.md rule 1): choosing a tile only sends `launch` to `launcherd`
//! over `\\.\pipe\tv-launcher-ui` (bridge.rs). It reads the config folder to
//! draw the home screen (home.rs) but writes nothing there except the weather
//! cache; settings changes go to the daemon as messages.
//!
//! Environment:
//!   TV_LAUNCHER_WINDOWED  open a 1280x720 window instead of full screen (laptop checks)
//!   TV_LAUNCHER_CONFIG    config folder (as for launcherd)
#![windows_subsystem = "windows"]

mod bridge;
mod home;
#[cfg(windows)]
mod memory;

use tauri::{Manager, WebviewUrl, WebviewWindowBuilder};

fn main() {
    log_panics();
    tauri::Builder::default()
        .manage(bridge::Bridge::new())
        .register_uri_scheme_protocol("tvl", |ctx, request| home::serve_file(ctx.app_handle(), request))
        .invoke_handler(tauri::generate_handler![
            bridge::daemon_send,
            bridge::daemon_connected,
            home::load_home,
            home::load_apps,
            home::refresh_weather,
            home::check_admin_code,
        ])
        .setup(|app| {
            let windowed = std::env::var_os("TV_LAUNCHER_WINDOWED").is_some();
            let builder = WebviewWindowBuilder::new(app, bridge::WINDOW, WebviewUrl::default()).title("Tenfoot");
            let builder =
                if windowed { builder.inner_size(1280.0, 720.0) } else { builder.fullscreen(true).decorations(false) };
            // WebView2 arguments (they replace wry's defaults, so those are repeated):
            // - Chromium's occlusion check is off: on the Wyse it took the full-screen
            //   window for covered, stopped drawing it (a white window) and slowed its
            //   timers until the daemon restarted it. The daemon decides visibility.
            // - After three failed starts the daemon passes --safe-theme; the page then
            //   also draws without the graphics card, for GPU drivers WebView2 cannot
            //   use. TENFOOT_NO_GPU=1 forces it. Different arguments need their own
            //   WebView2 data folder.
            const BASE_ARGS: &str = concat!(
                "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection,CalculateNativeWinOcclusion ",
                "--disable-background-timer-throttling --disable-renderer-backgrounding"
            );
            let no_gpu = home::safe_theme() || std::env::var_os("TENFOOT_NO_GPU").is_some();
            let builder = if no_gpu {
                builder
                    .additional_browser_args(&format!("{BASE_ARGS} --disable-gpu --disable-gpu-compositing"))
                    .data_directory(app.path().app_local_data_dir()?.join("EBWebView-nogpu"))
            } else {
                builder.additional_browser_args(BASE_ARGS)
            };
            let window = builder.build()?;
            window.set_focus()?;
            bridge::start(app.handle().clone(), app.state::<bridge::Bridge>().inner().clone());
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("the launcher window could not start");
}

/// A crash (panic) is written to `<config>/logs/tenfoot.log` before the
/// program ends: the window has no console, so it would leave no trace.
fn log_panics() {
    let Some(dir) = launcher_core::config::ConfigPaths::from_env().map(|p| p.logs_dir()) else { return };
    let default = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        use std::io::Write;
        let _ = std::fs::create_dir_all(&dir);
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(dir.join("tenfoot.log")) {
            let now =
                std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
            let _ = writeln!(f, "tenfoot {} crashed (Unix time {now}): {info}", env!("CARGO_PKG_VERSION"));
        }
        default(info);
    }));
}
