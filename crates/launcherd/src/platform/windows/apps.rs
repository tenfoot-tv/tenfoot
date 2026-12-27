//! The apps already on this PC, for "Add an app" (the app library,
//! slint-rebuild). Read only: nothing is written, installed or started, and no
//! registry key is touched.
//!
//! - Shortcuts: the `.lnk` and `.url` files in the Start menu (this user's and
//!   everyone's) and on the desktop (this user's and Public), found by walking
//!   the folders.
//! - Store apps: Windows PowerShell's `Get-StartApps`, or the `shell:AppsFolder`
//!   list where that command is missing; only IDs with `!` (application user
//!   model IDs) are kept. Tiny10 may have no Store apps at all: then the list
//!   is just empty. Needs device test on the Wyse.
//!
//! No unsafe code: folders are read with `std::fs`, PowerShell runs hidden.

use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;

use launcher_core::catalog::expand_vars;
use launcher_core::protocol::{InstalledApp, InstalledKind};

use crate::platform::AppScan;

/// `CREATE_NO_WINDOW`: PowerShell gets no console window.
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// How deep the Start menu's folders are walked.
const DEPTH: usize = 4;

/// Store apps as `[{Name, AppID}]` JSON, UTF-8.
const STORE_APPS: &str = "[Console]::OutputEncoding = [Text.Encoding]::UTF8; \
$ErrorActionPreference = 'Stop'; \
try { $a = Get-StartApps } catch { $a = (New-Object -ComObject Shell.Application).NameSpace('shell:AppsFolder').Items() | ForEach-Object { [pscustomobject]@{ Name = $_.Name; AppID = $_.Path } } }; \
@($a | Where-Object { $_.AppID -like '*!*' } | Select-Object Name, AppID) | ConvertTo-Json -Compress";

#[derive(Default)]
pub struct WinAppScan {
    /// The Store apps found by the last `installed`.
    store: Mutex<Option<Vec<String>>>,
}

fn env(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|v| !v.is_empty())
}

/// The folders whose shortcuts are listed.
fn shortcut_folders() -> Vec<PathBuf> {
    let start = r"Microsoft\Windows\Start Menu\Programs";
    [
        env("APPDATA").map(|d| Path::new(&d).join(start)),
        env("ProgramData").map(|d| Path::new(&d).join(start)),
        env("USERPROFILE").map(|d| Path::new(&d).join("Desktop")),
        env("PUBLIC").map(|d| Path::new(&d).join("Desktop")),
    ]
    .into_iter()
    .flatten()
    .collect()
}

fn walk(dir: &Path, depth: usize, found: &mut Vec<InstalledApp>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if depth > 0 {
                walk(&path, depth - 1, found);
            }
            continue;
        }
        let ext = path.extension().and_then(|e| e.to_str()).map(str::to_ascii_lowercase);
        if !matches!(ext.as_deref(), Some("lnk" | "url")) {
            continue;
        }
        let (Some(name), Some(target)) = (path.file_stem().and_then(|s| s.to_str()), path.to_str()) else { continue };
        found.push(InstalledApp { name: name.to_string(), kind: InstalledKind::Shortcut, target: target.to_string() });
    }
}

fn powershell() -> PathBuf {
    env("SystemRoot")
        .map(|root| Path::new(&root).join(r"System32\WindowsPowerShell\v1.0\powershell.exe"))
        .filter(|p| p.is_file())
        .unwrap_or_else(|| PathBuf::from("powershell.exe"))
}

/// `[{Name, AppID}]` (or one object) as Store apps.
pub fn parse_store_apps(json: &str) -> Result<Vec<InstalledApp>, String> {
    let value: serde_json::Value = serde_json::from_str(json.trim()).map_err(|e| e.to_string())?;
    let items = match value {
        serde_json::Value::Array(items) => items,
        serde_json::Value::Null => Vec::new(),
        one => vec![one],
    };
    Ok(items
        .iter()
        .filter_map(|i| {
            let name = i.get("Name")?.as_str()?.trim();
            let id = i.get("AppID")?.as_str()?.trim();
            (!name.is_empty() && id.contains('!')).then(|| InstalledApp {
                name: name.to_string(),
                kind: InstalledKind::StoreApp,
                target: id.to_string(),
            })
        })
        .collect())
}

fn store_apps() -> Result<Vec<InstalledApp>, String> {
    let out = Command::new(powershell())
        .args(["-NoProfile", "-NonInteractive", "-Command", STORE_APPS])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| format!("Windows PowerShell could not start ({e})"))?;
    if !out.status.success() {
        return Err("Windows PowerShell could not list them".into());
    }
    let text = String::from_utf8_lossy(&out.stdout);
    if text.trim().is_empty() {
        return Ok(Vec::new());
    }
    parse_store_apps(&text)
}

impl AppScan for WinAppScan {
    fn installed(&self) -> (Vec<InstalledApp>, Option<String>) {
        let mut found = Vec::new();
        for folder in shortcut_folders() {
            walk(&folder, DEPTH, &mut found);
        }
        let mut message = None;
        match store_apps() {
            Ok(store) => {
                if let Ok(mut s) = self.store.lock() {
                    *s = Some(store.iter().map(|a| a.target.clone()).collect());
                }
                found.extend(store);
            }
            Err(e) => {
                eprintln!("launcherd: Store apps not listed: {e}");
                message = Some("Store apps could not be listed on this PC.".into());
            }
        }
        (found, message)
    }

    fn find_program(&self, paths: &[String]) -> Option<String> {
        let named = paths.iter().filter(|p| !launcher_core::catalog::is_linux_name(p));
        named.filter_map(|p| expand_vars(p, env)).find(|p| Path::new(p).is_file())
    }

    fn known_store_app(&self, app_user_model_id: &str) -> Option<bool> {
        let store = self.store.lock().ok()?;
        store.as_ref().map(|ids| ids.iter().any(|id| id.eq_ignore_ascii_case(app_user_model_id)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn store_app_lists_read() {
        let many =
            parse_store_apps(r#"[{"Name":"Game","AppID":"Pub.Game_x!App"},{"Name":"Tool","AppID":"C:\\t.exe"}]"#)
                .expect("a list");
        assert_eq!(many.len(), 1, "only application user model IDs");
        assert_eq!(many[0].target, "Pub.Game_x!App");
        let one = parse_store_apps(r#"{"Name":"Game","AppID":"Pub.Game_x!App"}"#).expect("one");
        assert_eq!(one.len(), 1);
        assert!(parse_store_apps("not json").is_err());
    }

    /// Reads this PC's lists (read only) and prints only how many were found.
    #[test]
    #[ignore = "reads this PC's Start menu and Store apps; run with --ignored"]
    fn lists_this_pc() {
        let scan = WinAppScan::default();
        let (apps, message) = scan.installed();
        let store = apps.iter().filter(|a| a.kind == InstalledKind::StoreApp).count();
        println!("{} shortcuts, {store} Store apps, message {message:?}", apps.len() - store);
        assert!(scan.known_store_app("nobody.nothing_0!App").is_some_and(|known| !known) || message.is_some());
    }
}
