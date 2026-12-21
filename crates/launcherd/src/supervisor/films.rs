//! Fold the last mpv checkpoint into a short, local viewing history.
use launcher_core::config::{ConfigPaths, read_json, write_json};
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize)]
struct Stop {
    path: String,
    seconds: u64,
    date: u64,
}

fn remember(history: &mut Vec<Stop>, stop: Stop) {
    history.retain(|s| s.path != stop.path);
    if stop.seconds > 0 {
        history.insert(0, stop);
    }
    history.truncate(200);
}

pub(super) fn position(paths: &ConfigPaths, path: &str) -> std::io::Result<u64> {
    let file = paths.config_file().with_file_name("films.json");
    let last = paths.pictures_cache_dir().with_file_name("film-stop.json");
    let mut history: Vec<Stop> = read_json(&file)?.unwrap_or_default();
    if let Some(stop) = read_json::<Stop>(&last)? {
        remember(&mut history, stop);
        write_json(&file, &history)?;
        std::fs::remove_file(last)?;
    }
    Ok(history.iter().find(|s| s.path == path).map_or(0, |s| s.seconds))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn latest_per_file_and_finished_films_leave_the_list() {
        let mut history = vec![];
        let stop = |n: u64, seconds| Stop { path: n.to_string(), seconds, date: n };
        for n in 0..201 {
            remember(&mut history, stop(n, 20));
        }
        assert_eq!(history.len(), 200);
        assert_eq!(history.last().unwrap().path, "1");
        remember(&mut history, stop(9, 72));
        assert_eq!(history[0].seconds, 72);
        remember(&mut history, stop(9, 0));
        assert_eq!(history.len(), 199);
        assert!(!history.iter().any(|s| s.path == "9"));
    }
}
