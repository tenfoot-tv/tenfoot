//! `launcherctl status | inject | launch | weather | doctor`: talk to the
//! running daemon over the control pipe (`ipc/pipe.rs`), and set the weather
//! place in `config.json` (plan §4.9, §4.12).

use launcher_core::config::{ConfigPaths, TemperatureUnit};
use launcher_core::protocol::{Action, ConfigFile, CtlRequest, CtlResponse};
use launcher_core::weather;

use crate::ipc::pipe::CtlError;

pub const STATUS_HELP: &str = "  launcherctl status            state, foreground window, running apps (JSON)";
pub const INJECT_HELP: &str = "  launcherctl inject <action>   press a remote button, e.g. home, ok, down, digit1";
pub const LAUNCH_HELP: &str = "  launcherctl launch <id>       start an app as if its tile was chosen";
pub const WEATHER_HELP: &str =
    "  launcherctl weather set <place> [--country CC] [--pick N] | find <place> | unit c|f | show";
pub const DOCTOR_HELP: &str =
    "  launcherctl doctor            check the launcher, config, network, weather service, disk";

fn ask(request: &CtlRequest) -> Result<CtlResponse, CtlError> {
    crate::ipc::pipe::CtlClient::connect()?.request(request)
}

/// Sends a request; a refused request is an error with the daemon's words.
fn ask_ok(request: &CtlRequest) -> Result<CtlResponse, String> {
    let response = ask(request).map_err(|e| e.to_string())?;
    if response.ok { Ok(response) } else { Err(response.message.unwrap_or_else(|| "the launcher said no".into())) }
}

pub fn run_status(args: &[String]) -> Result<(), String> {
    no_more(args, 0)?;
    let response = ask_ok(&CtlRequest::Status)?;
    let status = response.status.ok_or("the launcher sent no status")?;
    // The verification tool reads this JSON.
    println!("{}", serde_json::to_string_pretty(&status).map_err(|e| e.to_string())?);
    Ok(())
}

pub fn run_inject(args: &[String]) -> Result<(), String> {
    let [word] = args else { return Err(format!("say which button.\n{INJECT_HELP}")) };
    let action = parse_action(word)?;
    print_message(ask_ok(&CtlRequest::Inject { action })?, &format!("pressed {word}"));
    Ok(())
}

pub fn run_launch(args: &[String]) -> Result<(), String> {
    let [id] = args else { return Err(format!("say which app.\n{LAUNCH_HELP}")) };
    if !launcher_core::apps::is_valid_id(id) {
        return Err(format!("\"{id}\" is not an app id (a-z, 0-9 and -); see launcherctl apps list"));
    }
    print_message(ask_ok(&CtlRequest::Launch { app_id: id.clone() })?, &format!("starting {id}"));
    Ok(())
}

pub fn run_weather(args: &[String]) -> Result<(), String> {
    let paths = ConfigPaths::from_env().ok_or("no config folder (APPDATA is not set)")?;
    match args.split_first() {
        Some((cmd, rest)) if cmd == "find" => {
            let (place, country, _) = place_args(rest)?;
            let list = weather::search_places(&place, country.as_deref(), weather::http_get)?;
            if list.is_empty() {
                return Err(format!("no place called \"{place}\" was found"));
            }
            for (i, p) in list.iter().enumerate() {
                println!("{:>2}. {}", i + 1, p.label);
            }
            Ok(())
        }
        Some((cmd, rest)) if cmd == "set" => {
            let (place, country, pick) = place_args(rest)?;
            let list = weather::search_places(&place, country.as_deref(), weather::http_get)?;
            let chosen = list.get(pick.saturating_sub(1)).ok_or_else(|| {
                format!("found {} place(s) for \"{place}\"; --pick {pick} is not one of them", list.len())
            })?;
            let mut config = paths.load_config().map_err(|e| e.to_string())?;
            config.weather = Some(chosen.to_place());
            paths.save_config(&config).map_err(|e| e.to_string())?;
            println!("Weather place set to {}.", chosen.label);
            if list.len() > 1 && pick == 1 {
                println!("Not the right one? See them all with: launcherctl weather find {place}, then use --pick N.");
            }
            tell_daemon_config_changed();
            Ok(())
        }
        Some((cmd, rest)) if cmd == "unit" => {
            let unit = match rest {
                [u] if matches!(u.to_ascii_lowercase().as_str(), "c" | "celsius") => TemperatureUnit::Celsius,
                [u] if matches!(u.to_ascii_lowercase().as_str(), "f" | "fahrenheit") => TemperatureUnit::Fahrenheit,
                _ => return Err("say c (Celsius) or f (Fahrenheit)".into()),
            };
            let mut config = paths.load_config().map_err(|e| e.to_string())?;
            config.temperature_unit = unit;
            paths.save_config(&config).map_err(|e| e.to_string())?;
            println!("Temperatures will be shown in {unit:?}.");
            tell_daemon_config_changed();
            Ok(())
        }
        Some((cmd, rest)) if cmd == "show" => {
            no_more(rest, 0)?;
            let config = paths.load_config().map_err(|e| e.to_string())?;
            match &config.weather {
                Some(p) => println!(
                    "Place: {} ({:.4}, {:.4}), unit {:?}",
                    p.name, p.latitude, p.longitude, config.temperature_unit
                ),
                None => println!("No weather place is set. Use: launcherctl weather set <place>"),
            }
            match weather::load_cache(&paths.weather_file()).and_then(|c| weather::to_ui(&c, weather::now_secs())) {
                Some(w) => println!(
                    "Last forecast {} ({}): {}°{}, {}",
                    w.fetched_at,
                    if w.stale { "old" } else { "fresh" },
                    w.now.temperature,
                    w.unit,
                    w.now.description
                ),
                None => println!("No forecast saved yet."),
            }
            Ok(())
        }
        _ => Err(format!("unknown weather command.\n{WEATHER_HELP}")),
    }
}

/// `<place words…> [--country CC] [--pick N]`
fn place_args(args: &[String]) -> Result<(String, Option<String>, usize), String> {
    let mut words = Vec::new();
    let mut country = None;
    let mut pick = 1;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--country" => country = Some(it.next().ok_or("--country needs a two-letter code, e.g. US")?.clone()),
            "--pick" => {
                pick = it
                    .next()
                    .and_then(|n| n.parse::<usize>().ok())
                    .filter(|n| *n >= 1)
                    .ok_or("--pick needs a number from the list, e.g. 2")?;
            }
            _ => words.push(a.as_str()),
        }
    }
    if words.is_empty() {
        return Err(format!("say which place.\n{WEATHER_HELP}"));
    }
    Ok((words.join(" "), country, pick))
}

/// The UI re-reads the config and the weather; a stopped daemon is fine.
fn tell_daemon_config_changed() {
    tell_daemon(ConfigFile::Config);
}

/// After `launcherctl` changed a config file: the running daemon re-reads it
/// and tells the UI (`reload {what}`). A stopped daemon is fine.
pub fn tell_daemon(what: ConfigFile) {
    match ask(&CtlRequest::Reload { what }) {
        Ok(_) => {}
        Err(CtlError::NotRunning) => println!("(The launcher is not running; it will use this when it starts.)"),
        Err(e) => println!("(Saved, but the launcher was not told: {e})"),
    }
}

pub fn run_doctor(args: &[String]) -> Result<(), String> {
    no_more(args, 0)?;
    let mut problems = 0;
    let mut line = |ok: bool, what: &str, detail: String| {
        if !ok {
            problems += 1;
        }
        println!("{} {what}: {detail}", if ok { "OK     " } else { "PROBLEM" });
    };

    match ask(&CtlRequest::Status) {
        Ok(r) => match r.status {
            Some(s) => line(true, "launcher", format!("running, state {:?}, {} UI restart(s)", s.state, s.ui_failures)),
            None => line(r.ok, "launcher", r.message.unwrap_or_else(|| "answered without a status".into())),
        },
        Err(e) => line(false, "launcher", e.to_string()),
    }

    match ConfigPaths::from_env() {
        None => line(false, "config folder", "APPDATA is not set".into()),
        Some(paths) => {
            match paths.load_config() {
                Ok(_) => line(true, "config.json", paths.config_file().display().to_string()),
                Err(e) => line(false, "config.json", e.to_string()),
            }
            match paths.load_apps() {
                Ok((apps, broken)) if broken.is_empty() => line(true, "apps", format!("{} app file(s)", apps.len())),
                Ok((apps, broken)) => {
                    line(false, "apps", format!("{} good, {} broken: {}", apps.len(), broken.len(), broken.join("; ")))
                }
                Err(e) => line(false, "apps", e.to_string()),
            }
            match disk_free(&paths.root) {
                Some(bytes) => line(bytes > 500 << 20, "disk", format!("{} MB free", bytes >> 20)),
                None => line(true, "disk", "free space unknown".into()),
            }
            let config = paths.load_config().unwrap_or_default();
            match &config.weather {
                None => line(true, "weather", "no place set (launcherctl weather set <place>)".into()),
                Some(place) => {
                    let url = weather::forecast_url(place, config.temperature_unit);
                    match weather::http_get(&url).and_then(|b| weather::parse_forecast(&b)) {
                        Ok(f) => line(
                            true,
                            "network and weather service",
                            format!("{} now {:.0}°", place.name, f.temperature),
                        ),
                        Err(e) => line(false, "network and weather service", e),
                    }
                }
            }
        }
    }
    if problems == 0 { Ok(()) } else { Err(format!("{problems} problem(s) found")) }
}

#[cfg(windows)]
fn disk_free(path: &std::path::Path) -> Option<u64> {
    // `fsutil` needs admin rights; `dir` prints the free bytes on its last line.
    let dir = if path.exists() { path.to_path_buf() } else { path.parent()?.to_path_buf() };
    let out = std::process::Command::new("cmd").args(["/C", "dir", "/-C"]).arg(&dir).output().ok()?;
    let text = String::from_utf8_lossy(&out.stdout);
    let last = text.lines().rev().find(|l| !l.trim().is_empty())?;
    last.split_whitespace().filter_map(|w| w.parse::<u64>().ok()).max()
}

#[cfg(not(windows))]
fn disk_free(_path: &std::path::Path) -> Option<u64> {
    None
}

fn print_message(response: CtlResponse, fallback: &str) {
    println!("{}", response.message.unwrap_or_else(|| fallback.to_string()));
}

fn no_more(args: &[String], allowed: usize) -> Result<(), String> {
    if args.len() > allowed { Err(format!("unexpected \"{}\"", args[allowed])) } else { Ok(()) }
}

/// `home`, `ok`, `play-pause`, `playPause`, `digit1`, `1` …
pub fn parse_action(word: &str) -> Result<Action, String> {
    let camel = if word.len() == 1 && word.as_bytes()[0].is_ascii_digit() {
        format!("digit{word}")
    } else {
        let mut out = String::new();
        let mut upper = false;
        for c in word.chars() {
            if c == '-' || c == '_' {
                upper = true;
            } else if upper {
                out.extend(c.to_uppercase());
                upper = false;
            } else {
                out.push(c);
            }
        }
        out
    };
    serde_json::from_value(serde_json::Value::String(camel)).map_err(|_| {
        format!(
            "\"{word}\" is not a button. Try: up, down, left, right, ok, back, home, menu, row-prev, row-next, \
             play-pause, stop, volume-up, volume-down, mute, 0-9"
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn action_words() {
        assert_eq!(parse_action("home"), Ok(Action::Home));
        assert_eq!(parse_action("play-pause"), Ok(Action::PlayPause));
        assert_eq!(parse_action("rowNext"), Ok(Action::RowNext));
        assert_eq!(parse_action("7"), Ok(Action::Digit7));
        assert_eq!(parse_action("digit0"), Ok(Action::Digit0));
        assert!(parse_action("explode").is_err());
    }

    #[test]
    fn place_arguments() {
        let args: Vec<String> =
            ["New", "York", "--country", "us", "--pick", "2"].iter().map(|s| s.to_string()).collect();
        assert_eq!(place_args(&args).unwrap(), ("New York".into(), Some("us".into()), 2));
        assert!(place_args(&["--pick".into(), "0".into(), "x".into()]).is_err());
        assert!(place_args(&[]).is_err());
    }

    #[test]
    fn bad_arguments_are_refused_before_any_connection() {
        assert!(run_inject(&[]).is_err());
        assert!(run_inject(&["explode".into()]).unwrap_err().contains("not a button"));
        assert!(run_launch(&["Bad Id".into()]).unwrap_err().contains("not an app id"));
        assert!(run_status(&["extra".into()]).is_err());
    }
}
