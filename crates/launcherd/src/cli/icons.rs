//! `launcherctl icons …` (icons agent, Wave 2, feature A).
//!
//! Edits app files through `ConfigPaths::save_app`; pictures go into the icon
//! cache (`icons/auto`, `icons/custom`). The work itself is in
//! `launcher_core::icons`; this file only reads the command line.

use std::path::{Path, PathBuf};

use launcher_core::apps::AppEntry;
use launcher_core::config::{ConfigPaths, read_json};
use launcher_core::icons::resolve::{self, source_name};
use launcher_core::icons::{BundledSet, Crop, ExeIcons, Fetcher, FitMode, HttpFetcher, IconSources, IconStore};

pub const HELP: &str = "  launcherctl icons set <id> <file|bundled:name> [--fill] [--zoom <1-4>] | reset <id>\n  launcherctl icons refresh [<id>] | extract <id> <exe> | bundled";

/// What the commands work on; the tests swap in a temporary folder and fakes.
struct Env<'a> {
    paths: ConfigPaths,
    fetcher: &'a dyn Fetcher,
    exe: &'a dyn ExeIcons,
    bundled: Option<BundledSet>,
}

pub fn run(args: &[String]) -> Result<(), String> {
    let paths = ConfigPaths::from_env().ok_or("the config folder could not be found (set TV_LAUNCHER_CONFIG)")?;
    // The network client starts only for `refresh`, the one command that downloads.
    let offline = Offline;
    let online;
    let fetcher: &dyn Fetcher = if args.first().map(String::as_str) == Some("refresh") {
        online = HttpFetcher::new()?;
        &online
    } else {
        &offline
    };
    let env = Env { paths, fetcher, exe: launcher_core::icons::platform_exe_icons(), bundled: BundledSet::locate() };
    for line in run_with(args, &env)? {
        println!("{line}");
    }
    if args.first().is_some_and(|w| w != "bundled") {
        super::daemon::tell_daemon(launcher_core::protocol::ConfigFile::Apps);
    }
    Ok(())
}

/// Stands in for the network where a command never downloads.
struct Offline;

impl Fetcher for Offline {
    fn get(&self, url: &str, _max_bytes: usize) -> Result<launcher_core::icons::Fetched, String> {
        Err(format!("{url}: this command does not download"))
    }
}

fn run_with(args: &[String], env: &Env) -> Result<Vec<String>, String> {
    let store = IconStore::new(&env.paths);
    let arg = |i: usize, what: &str| args.get(i).map(String::as_str).ok_or_else(|| format!("missing {what}\n{HELP}"));
    match args.first().map(String::as_str) {
        Some("set") => {
            let mut app = load_app(&env.paths, arg(1, "the app ID")?)?;
            let choice = arg(2, "a picture file or bundled:<name>")?;
            if let Some(name) = choice.strip_prefix("bundled:") {
                resolve::set_bundled(&mut app, name, &store)?;
            } else {
                let crop = parse_crop(&args[3..])?;
                let bytes = resolve::read_picture(Path::new(choice))?;
                resolve::set_picture(&mut app, &bytes, &crop, &store)?;
            }
            env.paths.save_app(&app)?;
            Ok(vec![format!("{}: icon set ({})", app.id, describe_custom(&app))])
        }
        Some("reset") => {
            let mut app = load_app(&env.paths, arg(1, "the app ID")?)?;
            resolve::reset(&mut app, &store);
            env.paths.save_app(&app)?;
            Ok(vec![format!("{}: back to the automatic icon", app.id)])
        }
        Some("extract") => {
            let mut app = load_app(&env.paths, arg(1, "the app ID")?)?;
            let exe = PathBuf::from(arg(2, "the program (.exe or shortcut)")?);
            resolve::set_from_program(&mut app, &exe, env.exe, &store)?;
            env.paths.save_app(&app)?;
            Ok(vec![format!("{}: icon taken from {}", app.id, exe.display())])
        }
        Some("refresh") => {
            let apps = match args.get(1) {
                Some(id) => vec![load_app(&env.paths, id)?],
                None => {
                    let (apps, broken) = env.paths.load_apps().map_err(|e| e.to_string())?;
                    if !broken.is_empty() {
                        eprintln!("Skipped broken app files:\n  {}", broken.join("\n  "));
                    }
                    apps
                }
            };
            let pack = active_pack_dir(&env.paths);
            let sources = IconSources {
                fetcher: env.fetcher,
                exe: env.exe,
                bundled: env.bundled.as_ref(),
                pack_dir: pack.as_deref(),
            };
            let mut out = Vec::new();
            for mut app in apps {
                let found = resolve::resolve_auto(&app, &sources, &store);
                out.push(format!("{}: {}", app.id, source_name(found.icon.source)));
                out.extend(
                    found
                        .tried
                        .iter()
                        .filter(|t| !t.ends_with(": found") && !t.ends_with(": used"))
                        .map(|t| format!("  tried {t}")),
                );
                if app.icon.custom.is_some() {
                    out.push("  (your own icon still shows; `icons reset` to use this one)".into());
                }
                app.icon.resolved = Some(found.icon);
                env.paths.save_app(&app)?;
            }
            if out.is_empty() {
                out.push("No apps yet.".into());
            }
            Ok(out)
        }
        Some("bundled") => Ok(launcher_core::icons::bundled::ICONS
            .iter()
            .map(|i| format!("bundled:{:<10} {}", i.name, i.label))
            .collect()),
        Some(other) => Err(format!("unknown icons command \"{other}\"\n{HELP}")),
        None => Err(format!("missing a command\n{HELP}")),
    }
}

fn load_app(paths: &ConfigPaths, id: &str) -> Result<AppEntry, String> {
    if !launcher_core::apps::is_valid_id(id) {
        return Err(format!("\"{id}\" is not an app ID (see `launcherctl apps list`)"));
    }
    read_json::<AppEntry>(&paths.app_file(id))
        .map_err(|e| e.to_string())?
        .ok_or_else(|| format!("there is no app \"{id}\" (see `launcherctl apps list`)"))
}

/// `--fill` and `--zoom <n>` after the file name.
fn parse_crop(flags: &[String]) -> Result<Crop, String> {
    let mut crop = Crop::default();
    let mut rest = flags.iter();
    while let Some(flag) = rest.next() {
        match flag.as_str() {
            "--fill" => crop.mode = FitMode::Fill,
            "--zoom" => {
                let value = rest.next().ok_or("--zoom needs a number from 1 to 4")?;
                crop.zoom = value.parse().map_err(|_| format!("--zoom needs a number from 1 to 4, not \"{value}\""))?;
            }
            other => return Err(format!("unknown option \"{other}\"\n{HELP}")),
        }
    }
    Ok(crop.clamped())
}

fn describe_custom(app: &AppEntry) -> String {
    match &app.icon.custom {
        Some(launcher_core::apps::IconRef::Bundled { name }) => format!("bundled:{name}"),
        Some(launcher_core::apps::IconRef::Cached { file, .. }) => format!("icons/{file}"),
        None => "automatic".into(),
    }
}

/// The active theme pack: `themes/<active skin>` when it has an `icons` folder.
/// (Convention pending the theme agent; see the Wave 2 report.)
fn active_pack_dir(paths: &ConfigPaths) -> Option<PathBuf> {
    let config = paths.load_config().ok()?;
    if !launcher_core::apps::is_valid_id(&config.active_skin) {
        return None;
    }
    let dir = paths.themes_dir().join(&config.active_skin);
    dir.join("icons").is_dir().then_some(dir)
}

#[cfg(test)]
mod tests {
    use super::*;
    use launcher_core::apps::{IconRef, IconSource, Launch};
    use launcher_core::icons::resolve::NoExeIcons;

    fn setup(name: &str) -> ConfigPaths {
        let dir = std::env::temp_dir().join(format!("tvl-cli-icons-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let paths = ConfigPaths::new(dir);
        let app: AppEntry = serde_json::from_str(
            r#"{"schema":1,"id":"news","name":"Evening News","launch":{"kind":"website","url":"https://example.invalid/"}}"#,
        )
        .unwrap();
        paths.save_app(&app).unwrap();
        paths
    }

    fn env(paths: &ConfigPaths) -> Env<'static> {
        Env {
            paths: paths.clone(),
            fetcher: &Offline,
            exe: &NoExeIcons,
            bundled: Some(BundledSet::new(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../resources/icons"))),
        }
    }

    fn args(text: &str) -> Vec<String> {
        text.split_whitespace().map(String::from).collect()
    }

    fn app(paths: &ConfigPaths) -> AppEntry {
        load_app(paths, "news").unwrap()
    }

    #[test]
    fn set_bundled_and_reset() {
        let paths = setup("bundled");
        let env = env(&paths);
        run_with(&args("set news bundled:tv"), &env).unwrap();
        assert_eq!(app(&paths).icon.custom, Some(IconRef::Bundled { name: "tv".into() }));
        assert!(run_with(&args("set news bundled:not-there"), &env).is_err());
        run_with(&args("reset news"), &env).unwrap();
        assert_eq!(app(&paths).icon.custom, None);
        let _ = std::fs::remove_dir_all(&paths.root);
    }

    #[test]
    fn set_picture_file_with_crop() {
        let paths = setup("file");
        let env = env(&paths);
        let picture = paths.root.join("photo.svg");
        std::fs::write(&picture, r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 4 2"><rect width="4" height="2" fill="#3366cc"/></svg>"##).unwrap();
        let line = format!("set news {} --fill --zoom 1.5", picture.display());
        run_with(&args(&line), &env).unwrap();
        let Some(IconRef::Cached { file, .. }) = app(&paths).icon.custom else { panic!() };
        assert!(IconStore::new(&paths).path_of(&file).unwrap().is_file());
        assert!(run_with(&args(&format!("set news {} --zoom", picture.display())), &env).is_err());
        assert!(run_with(&args("set news C:/no/such/picture.png"), &env).is_err());
        let _ = std::fs::remove_dir_all(&paths.root);
    }

    #[test]
    fn refresh_offline_falls_back_and_saves() {
        let paths = setup("refresh");
        let env = env(&paths);
        let out = run_with(&args("refresh"), &env).unwrap();
        assert_eq!(out[0], "news: bundled set", "{out:?}");
        assert!(out.iter().any(|l| l.starts_with("  tried page:")), "{out:?}");
        let resolved = app(&paths).icon.resolved.unwrap();
        assert_eq!(resolved.source, IconSource::Bundled);
        assert!(resolved.dominant_color.is_some());
        let _ = std::fs::remove_dir_all(&paths.root);
    }

    #[test]
    fn plain_errors() {
        let paths = setup("errors");
        let env = env(&paths);
        assert!(run_with(&args("set ghost bundled:tv"), &env).unwrap_err().contains("no app"));
        assert!(run_with(&args("set ../x bundled:tv"), &env).unwrap_err().contains("not an app ID"));
        assert!(run_with(&args("extract news C:/x.exe"), &env).is_err());
        assert!(run_with(&args("explode"), &env).is_err());
        assert!(run_with(&[], &env).is_err());
        assert!(run_with(&args("bundled"), &env).unwrap().iter().any(|l| l.contains("bundled:tv")));
        // A program app keeps working with refresh too (no network, no exe reader).
        let mut prog = app(&paths);
        prog.launch = Launch::Program { command: "nothing-here-x9.exe".into(), args: vec![], working_dir: None };
        prog.name = "Qwerty".into();
        paths.save_app(&prog).unwrap();
        assert_eq!(run_with(&args("refresh news"), &env).unwrap()[0], "news: monogram");
        let _ = std::fs::remove_dir_all(&paths.root);
    }
}
