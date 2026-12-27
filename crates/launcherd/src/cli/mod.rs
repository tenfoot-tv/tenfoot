//! `launcherctl` commands (plan §4.9). This file only routes; each command
//! group lives in its own file with one Wave 2 owner:
//!
//! | File | Commands | Owner |
//! |---|---|---|
//! | `apps.rs` | `apps list/add/remove/fullscreen/block` | launch-and-fullscreen agent |
//! | `icons.rs` | `icons set/reset/refresh/extract` | icons agent |
//! | `theme.rs` | `theme set/reset/export/import/shell` | theme agent |
//! | `session.rs` | `autolaunch …`, `shell on/off/status/check` | autolaunch-and-shell agent |
//! | `daemon.rs` | `status`, `inject`, `launch`, `weather set`, `doctor` | app-shell agent |
//! | `network.rs` | `network status`, `wifi scan` (read only) | network agent (slint-rebuild) |
//! | `update.rs` | `update status/check/install/rollback/auto/verify` | updater (slint-rebuild, Wave 4) |
//!
//! Every group exposes `HELP` and `run(args) -> Result<(), String>`; an error
//! is printed in plain words and the exit code is 1.

mod apps;
mod daemon;
mod icons;
mod network;
// Android has no `launcherctl`.
#[cfg_attr(target_os = "android", allow(dead_code, unused_imports))]
mod session;
mod theme;
mod update;

type Run = fn(&[String]) -> Result<(), String>;

/// (command word, run, help)
const GROUPS: &[(&str, Run, &str)] = &[
    ("apps", apps::run, apps::HELP),
    ("icons", icons::run, icons::HELP),
    ("theme", theme::run, theme::HELP),
    ("autolaunch", session::run_autolaunch, session::AUTOLAUNCH_HELP),
    ("shell", session::run_shell, session::SHELL_HELP),
    ("status", daemon::run_status, daemon::STATUS_HELP),
    ("inject", daemon::run_inject, daemon::INJECT_HELP),
    ("launch", daemon::run_launch, daemon::LAUNCH_HELP),
    ("weather", daemon::run_weather, daemon::WEATHER_HELP),
    ("doctor", daemon::run_doctor, daemon::DOCTOR_HELP),
    ("network", network::run_network, network::NETWORK_HELP),
    ("wifi", network::run_wifi, network::WIFI_HELP),
    ("update", update::run, update::HELP),
];

pub fn usage() -> String {
    let mut text = String::from("Usage: launcherctl <command> ...\n\n");
    for (_, _, help) in GROUPS {
        text.push_str(help);
        text.push('\n');
    }
    text
}

/// Runs one command line. Returns the process exit code.
pub fn main(args: Vec<String>) -> i32 {
    let Some(first) = args.first() else {
        print!("{}", usage());
        return 2;
    };
    if matches!(first.as_str(), "help" | "--help" | "-h") {
        print!("{}", usage());
        return 0;
    }
    match GROUPS.iter().find(|(word, _, _)| word == first) {
        Some((_, run, _)) => match run(&args[1..]) {
            Ok(()) => 0,
            Err(message) => {
                eprintln!("launcherctl {first}: {message}");
                1
            }
        },
        None => {
            eprintln!("launcherctl: unknown command \"{first}\"\n");
            eprint!("{}", usage());
            2
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn routing_and_exit_codes() {
        assert_eq!(main(vec![]), 2);
        assert_eq!(main(vec!["help".into()]), 0);
        assert_eq!(main(vec!["explode".into()]), 2);
        assert!(usage().contains("launcherctl autolaunch"));
        // Every group has a help line that names its command.
        for (word, _, help) in GROUPS {
            assert!(help.contains(word), "{word}");
        }
    }
}
