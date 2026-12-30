//! `launcherctl theme …` (theme agent, Wave 2). Uses the same rules as the
//! settings screen: everything goes through `launcher_core::theme`.

use launcher_core::config::ConfigPaths;
use launcher_core::theme;

pub const HELP: &str =
    "  launcherctl theme set <skin> | reset | shell <id> | reset-shell <id> | export | import <TVL-code>";

pub fn run(args: &[String]) -> Result<(), String> {
    let paths = ConfigPaths::from_env().ok_or("the settings folder cannot be found (APPDATA is not set)")?;
    println!("{}", run_in(&paths, args)?);
    if args.first().is_some_and(|w| w != "export") {
        super::daemon::tell_daemon(launcher_core::protocol::ConfigFile::Skin);
    }
    Ok(())
}

/// Runs one `theme` command against a config folder; returns what to print.
fn run_in(paths: &ConfigPaths, args: &[String]) -> Result<String, String> {
    let word = args.first().map(String::as_str);
    let rest = args.get(1..).unwrap_or_default();
    match (word, rest) {
        (Some("set"), [name]) => theme::set_active_skin(paths, name),
        (Some("reset"), []) => theme::reset_skin(paths),
        (Some("reset-shell"), [id]) => theme::reset_shell(paths, id),
        (Some("shell"), [id]) => theme::set_shell(paths, id),
        (Some("export"), []) => theme::export_code(paths),
        // A code wrapped over several lines may arrive as several arguments.
        (Some("import"), parts) if !parts.is_empty() => theme::import_code(paths, &parts.concat()).map(|(_, m)| m),
        _ => Err(format!("usage:\n{HELP}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn args(words: &[&str]) -> Vec<String> {
        words.iter().map(|w| (*w).to_string()).collect()
    }

    #[test]
    fn every_command() {
        let dir = std::env::temp_dir().join(format!("tvl-ctl-theme-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let paths = ConfigPaths::new(&dir);

        let code = run_in(&paths, &args(&["export"])).unwrap();
        assert!(code.starts_with("TVL2-"));
        // Importing a code split in two (a wrapped paste) works.
        let (a, b) = code.split_at(code.len() / 2);
        assert!(run_in(&paths, &args(&["import", a, b])).unwrap().contains("is in use"));
        assert!(run_in(&paths, &args(&["import", "TVL3-abc-00000000"])).unwrap_err().contains("newer launcher"));
        assert!(run_in(&paths, &args(&["import", &code[..code.len() - 3]])).unwrap_err().contains("damaged"));

        assert!(run_in(&paths, &args(&["shell", "lavender"])).unwrap().contains("Lavender"));
        assert_eq!(paths.load_config().unwrap().active_shell, "lavender");
        assert!(run_in(&paths, &args(&["shell", "nope"])).is_err());

        assert!(run_in(&paths, &args(&["set", "living-room-one-row-shared"])).is_ok());
        assert_eq!(paths.load_config().unwrap().active_shell, "one-row");
        assert!(run_in(&paths, &args(&["set", "missing"])).is_err());
        assert!(run_in(&paths, &args(&["reset"])).is_ok());
        assert_eq!(paths.load_config().unwrap().active_skin, "default");
        assert!(run_in(&paths, &args(&["reset-shell", "living-room"])).unwrap().contains("Living Room"));

        for bad in [&[][..], &["set"][..], &["reset", "x"][..], &["import"][..], &["paint"][..]] {
            assert!(run_in(&paths, &args(bad)).unwrap_err().starts_with("usage"), "{bad:?}");
        }
        fs::remove_dir_all(&dir).unwrap();
    }
}
