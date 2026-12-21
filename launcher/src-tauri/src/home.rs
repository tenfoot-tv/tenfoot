//! What the page draws, read from the config folder (`docs/contracts.md` §3)
//! and shaped as `launcher/ui/src/core/data/types.ts`. Read-only: the daemon
//! is the only writer of config files. The one file written here is the
//! weather cache (`weather.json`), when the home screen asks for weather.

use std::borrow::Cow;
use std::path::{Component, Path, PathBuf};

use launcher_core::apps::{AppEntry, IconRef, TileBackground, TileSize};
use launcher_core::config::ConfigPaths;
use launcher_core::skin::HexColor;
use launcher_core::weather::{self, UiWeather};
use serde::Serialize;
use sha2::{Digest, Sha256};
use tauri::http::{Request, Response, StatusCode, header};

/// `Tile.icon` in types.ts.
#[derive(Serialize, Debug, PartialEq)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum UiIcon {
    Image { url: String },
    Monogram { letters: String },
    Symbol { name: String },
}

#[derive(Serialize, Debug, PartialEq)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum UiAction {
    App,
    Screen { screen: String },
}

#[derive(Serialize, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct UiTile {
    pub id: String,
    pub name: String,
    pub icon: UiIcon,
    pub background: String,
    pub foreground: String,
    pub size: &'static str,
    pub action: UiAction,
    pub running: bool,
}

#[derive(Serialize, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct UiRow {
    pub id: String,
    pub title: String,
    pub tiles: Vec<UiTile>,
}

#[derive(Serialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct HomeData {
    pub rows: Vec<UiRow>,
    pub shell: String,
    pub lite: bool,
    pub reduce_motion: bool,
    /// Started with `--safe-theme` (plan §3.5 rule 6): the page uses the
    /// default shell and its own skin, whatever config.json says.
    pub safe_theme: bool,
    /// Started with `--setup` (`launcherd --setup`, the installer's last page):
    /// the page opens the setup wizard.
    pub setup: bool,
    /// App files that could not be read, for the settings screen.
    pub broken: Vec<String>,
}

/// The daemon adds this after three failed UI starts in a row (`supervisor::SAFE_THEME_FLAG`).
pub const SAFE_THEME_FLAG: &str = "--safe-theme";

/// The daemon passes this on from `launcherd --setup` (`supervisor::SETUP_FLAG`).
pub const SETUP_FLAG: &str = "--setup";

fn has_flag(flag: &str) -> bool {
    std::env::args().skip(1).any(|a| a == flag)
}

pub(crate) fn safe_theme() -> bool {
    has_flag(SAFE_THEME_FLAG)
}

/// Where icons and wallpapers are served from (the `tvl` scheme below).
const FILE_BASE: &str = "http://tvl.localhost";
/// Tile colours when the app has none of its own: skin variables.
const PLAIN_BACKGROUND: &str = "var(--color-surface-strong)";
const PLAIN_FOREGROUND: &str = "var(--color-text)";
const LIGHT_TEXT: &str = "#ffffff";
const DARK_TEXT: &str = "#111111";

fn paths() -> Result<ConfigPaths, String> {
    ConfigPaths::from_env().ok_or_else(|| "no config folder (APPDATA is not set)".to_string())
}

#[tauri::command]
pub fn load_home() -> Result<HomeData, String> {
    let paths = paths()?;
    let config = paths.load_config().map_err(|e| e.to_string())?;
    let (apps, broken) = paths.load_apps().map_err(|e| e.to_string())?;
    let rows = paths.load_rows(&apps).map_err(|e| e.to_string())?;
    Ok(HomeData {
        rows: build_rows(&apps, &rows.rows),
        shell: config.active_shell,
        lite: config.lite,
        reduce_motion: config.reduce_motion,
        safe_theme: safe_theme(),
        setup: has_flag(SETUP_FLAG),
        broken,
    })
}

/// Every app file, for the settings screen (per-app fullscreen choice).
#[tauri::command]
pub fn load_apps() -> Result<Vec<AppEntry>, String> {
    Ok(paths()?.load_apps().map_err(|e| e.to_string())?.0)
}

/// The weather card. Asks Open-Meteo only when a request is due (every 30
/// minutes at most); otherwise answers from `weather.json`.
#[tauri::command]
pub async fn refresh_weather() -> Result<Option<UiWeather>, String> {
    let paths = paths()?;
    tauri::async_runtime::spawn_blocking(move || weather::refresh(&paths, weather::now_secs(), weather::http_get))
        .await
        .map_err(|e| e.to_string())?
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AdminCheck {
    pub ok: bool,
    /// No code has been set yet (setup sets it).
    pub unset: bool,
}

/// Checks the 4-digit admin code against `adminCodeHash` in config.json.
#[tauri::command]
pub fn check_admin_code(code: String) -> Result<AdminCheck, String> {
    let config = paths()?.load_config().map_err(|e| e.to_string())?;
    Ok(match config.admin_code_hash {
        None => AdminCheck { ok: true, unset: true },
        Some(stored) => AdminCheck { ok: code_matches(&stored, &code), unset: false },
    })
}

/// Stored form: `sha256:<salt>:<hex of SHA-256(salt + code)>` (proposed in the
/// Wave 2 report; the setup wizard writes it through the daemon).
pub fn code_matches(stored: &str, code: &str) -> bool {
    let mut parts = stored.splitn(3, ':');
    let (Some("sha256"), Some(salt), Some(hash)) = (parts.next(), parts.next(), parts.next()) else {
        return false;
    };
    if code.len() != 4 || !code.bytes().all(|b| b.is_ascii_digit()) {
        return false;
    }
    let digest = Sha256::digest(format!("{salt}{code}").as_bytes());
    let hex: String = digest.iter().map(|b| format!("{b:02x}")).collect();
    hex.eq_ignore_ascii_case(hash)
}

pub fn build_rows(apps: &[AppEntry], rows: &[launcher_core::apps::Row]) -> Vec<UiRow> {
    let mut out: Vec<UiRow> = rows
        .iter()
        .map(|row| UiRow {
            id: row.id.clone(),
            title: row.title.clone(),
            tiles: row.apps.iter().filter_map(|id| apps.iter().find(|a| &a.id == id)).map(app_tile).collect(),
        })
        .collect();
    if out.is_empty() {
        out.push(UiRow { id: "watch".into(), title: "Watch".into(), tiles: Vec::new() });
    }
    // Settings is always reachable from the first row (behind the admin code).
    out[0].tiles.push(UiTile {
        id: "settings".into(),
        name: "Settings".into(),
        icon: UiIcon::Symbol { name: "settings".into() },
        background: PLAIN_BACKGROUND.into(),
        foreground: PLAIN_FOREGROUND.into(),
        size: "normal",
        action: UiAction::Screen { screen: "settings".into() },
        running: false,
    });
    out
}

fn app_tile(app: &AppEntry) -> UiTile {
    let resolved = app.icon.resolved.as_ref();
    let icon = match &app.icon.custom {
        Some(IconRef::Cached { file, .. }) if safe_relative(file) => image(file),
        // The bundled set is the icons agent's; until it is served, a monogram.
        Some(_) => monogram(&app.name),
        None => match resolved {
            Some(r) if !r.file.is_empty() && safe_relative(&r.file) => image(&r.file),
            _ => monogram(&app.name),
        },
    };
    let color = match &app.tile.background {
        TileBackground::Color { color } => Some(color.clone()),
        TileBackground::Auto => resolved.and_then(|r| r.dominant_color.clone()),
    };
    let (background, foreground) = match color {
        Some(c) => (c.as_str().to_string(), readable_text(&c).to_string()),
        None => (PLAIN_BACKGROUND.into(), PLAIN_FOREGROUND.into()),
    };
    UiTile {
        id: app.id.clone(),
        name: app.name.clone(),
        icon,
        background,
        foreground,
        size: match app.tile.size {
            TileSize::Normal => "normal",
            TileSize::Large => "large",
        },
        action: UiAction::App,
        running: false,
    }
}

fn image(file: &str) -> UiIcon {
    UiIcon::Image { url: format!("{FILE_BASE}/icons/{}", file.trim_start_matches('/')) }
}

/// "The Roku Channel" -> "TR"; "YouTube" -> "Y".
fn monogram(name: &str) -> UiIcon {
    let letters: String = name.split_whitespace().filter_map(|w| w.chars().next()).take(2).collect();
    UiIcon::Monogram { letters: letters.to_uppercase() }
}

/// White or near-black, whichever reads better on the tile colour.
fn readable_text(background: &HexColor) -> &'static str {
    let (Some(light), Some(dark)) = (HexColor::parse(LIGHT_TEXT), HexColor::parse(DARK_TEXT)) else {
        return LIGHT_TEXT;
    };
    if background.contrast(&light) >= background.contrast(&dark) { LIGHT_TEXT } else { DARK_TEXT }
}

/// A relative path inside the config folder: no `..`, no drive, no root.
fn safe_relative(path: &str) -> bool {
    !path.is_empty()
        && !path.contains('\\')
        && !path.contains(':')
        && Path::new(path).components().all(|c| matches!(c, Component::Normal(_)))
}

/// `http://tvl.localhost/icons/<file>` and `/wallpapers/<file>`: files from
/// the icon cache and the prepared wallpapers, nothing else.
pub fn serve_file<R: tauri::Runtime>(
    _app: &tauri::AppHandle<R>,
    request: Request<Vec<u8>>,
) -> Response<Cow<'static, [u8]>> {
    let found = paths().ok().and_then(|p| resolve_file(&p, request.uri().path()));
    let Some(path) = found else { return not_found() };
    match std::fs::read(&path) {
        Ok(bytes) => Response::builder()
            .header(header::CONTENT_TYPE, content_type(&path))
            .header(header::CACHE_CONTROL, "no-cache")
            .body(Cow::Owned(bytes))
            .unwrap_or_else(|_| not_found()),
        Err(_) => not_found(),
    }
}

fn resolve_file(paths: &ConfigPaths, uri_path: &str) -> Option<PathBuf> {
    let rest = uri_path.trim_start_matches('/');
    let (folder, file) = rest.split_once('/')?;
    let file = percent_decode(file)?;
    if !safe_relative(&file) {
        return None;
    }
    let base = match folder {
        "icons" => paths.icons_dir(),
        "wallpapers" => paths.wallpapers_dir(),
        _ => return None,
    };
    Some(base.join(file))
}

fn percent_decode(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let hex = std::str::from_utf8(bytes.get(i + 1..i + 3)?).ok()?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

fn content_type(path: &Path) -> &'static str {
    match path.extension().and_then(|e| e.to_str()).map(str::to_ascii_lowercase).as_deref() {
        Some("png") => "image/png",
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("webp") => "image/webp",
        Some("svg") => "image/svg+xml",
        Some("ico") => "image/x-icon",
        _ => "application/octet-stream",
    }
}

fn not_found() -> Response<Cow<'static, [u8]>> {
    let mut response = Response::new(Cow::Borrowed(&b""[..]));
    *response.status_mut() = StatusCode::NOT_FOUND;
    response
}

#[cfg(test)]
mod tests {
    use super::*;
    use launcher_core::apps::{ResolvedIcon, Row};

    fn app(id: &str, name: &str) -> AppEntry {
        serde_json::from_value(serde_json::json!({
            "schema": 1, "id": id, "name": name,
            "launch": {"kind": "website", "url": "https://example.org"}
        }))
        .unwrap()
    }

    #[test]
    fn rows_follow_rows_json_and_end_with_settings() {
        let mut yt = app("youtube", "YouTube");
        yt.icon.resolved = Some(ResolvedIcon {
            source: launcher_core::apps::IconSource::Manifest,
            file: "auto/youtube.png".into(),
            dominant_color: HexColor::parse("#ffffff"),
        });
        let roku = app("roku", "The Roku Channel");
        let rows = vec![
            Row {
                id: "watch".into(),
                title: "Watch".into(),
                apps: vec!["youtube".into(), "gone".into(), "roku".into()],
            },
            Row { id: "games".into(), title: "Games".into(), apps: vec![] },
        ];
        let ui = build_rows(&[yt, roku], &rows);
        let first = &ui[0].tiles;
        assert_eq!(first.len(), 3, "missing apps are skipped, settings is added");
        assert_eq!(first[0].icon, UiIcon::Image { url: "http://tvl.localhost/icons/auto/youtube.png".into() });
        assert_eq!((first[0].background.as_str(), first[0].foreground.as_str()), ("#ffffff", DARK_TEXT));
        assert_eq!(first[1].icon, UiIcon::Monogram { letters: "TR".into() });
        assert_eq!(first[1].background, PLAIN_BACKGROUND);
        assert_eq!(first[2].action, UiAction::Screen { screen: "settings".into() });
        assert!(ui[1].tiles.is_empty());
        let json = serde_json::to_value(&first[2]).unwrap();
        assert_eq!(json["icon"], serde_json::json!({"kind": "symbol", "name": "settings"}));
        assert_eq!(json["action"], serde_json::json!({"kind": "screen", "screen": "settings"}));
    }

    #[test]
    fn no_rows_still_gives_settings() {
        let ui = build_rows(&[], &[]);
        assert_eq!(ui.len(), 1);
        assert_eq!(ui[0].tiles[0].id, "settings");
    }

    #[test]
    fn files_stay_inside_their_folders() {
        let p = ConfigPaths::new("C:/cfg");
        assert_eq!(resolve_file(&p, "/icons/auto/a%20b.png"), Some(p.icons_dir().join("auto/a b.png")));
        assert!(resolve_file(&p, "/wallpapers/w.jpg").is_some());
        for bad in
            ["/icons/../config.json", "/icons/%2e%2e/config.json", "/logs/x", "/icons/C:/x", "/icons/a\\b", "/icons/"]
        {
            assert_eq!(resolve_file(&p, bad), None, "{bad}");
        }
    }

    #[test]
    fn admin_code() {
        let hash: String = Sha256::digest(b"pepper1234").iter().map(|b| format!("{b:02x}")).collect();
        let stored = format!("sha256:pepper:{hash}");
        assert!(code_matches(&stored, "1234"));
        assert!(!code_matches(&stored, "1235"));
        assert!(!code_matches(&stored, "12345"));
        assert!(!code_matches("plain1234", "1234"));
    }
}
