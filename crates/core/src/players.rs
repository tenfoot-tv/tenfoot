//! The names of music and video players as people know them.

/// The player as people know it: `Spotify.exe` -> "Spotify", a Store app's
/// `Publisher.App_id!Spotify` -> "Spotify", `msedge` -> "Microsoft Edge".
pub fn source_name(source: &str) -> String {
    let name = source.rsplit('!').next().unwrap_or(source).trim();
    let name = match name.len().checked_sub(4).and_then(|at| name.get(at..).map(|end| (at, end))) {
        Some((at, end)) if end.eq_ignore_ascii_case(".exe") => &name[..at],
        _ => name,
    };
    // A per-user Chromium install is "<Browser>.<install code>" (Helium's is
    // "Helium.QNM4J…"): the browser is the first part, not the code.
    let name = match name.split_once('.') {
        Some((first, code)) if is_install_code(code) => first,
        _ => name.rsplit('.').next().unwrap_or(name),
    };
    match name.to_ascii_lowercase().as_str() {
        "msedge" | "microsoftedge" => "Microsoft Edge".into(),
        "chrome" => "Chrome".into(),
        "firefox" => "Firefox".into(),
        "brave" => "Brave".into(),
        "helium" => "Helium".into(),
        "librewolf" => "LibreWolf".into(),
        "waterfox" => "Waterfox".into(),
        "spotify" => "Spotify".into(),
        _ => name.to_string(),
    }
}

/// The code Chromium adds to a per-user install's app ID: 26 capitals and digits.
fn is_install_code(code: &str) -> bool {
    code.len() == 26 && code.bytes().all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn players_are_named_as_people_know_them() {
        assert_eq!(source_name("Spotify.exe"), "Spotify");
        assert_eq!(source_name("SPOTIFY.EXE"), "Spotify");
        assert_eq!(source_name("SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify"), "Spotify");
        assert_eq!(source_name("Chrome"), "Chrome");
        assert_eq!(source_name("MSEdge"), "Microsoft Edge");
        assert_eq!(source_name("Microsoft.ZuneMusic_8wekyb3d8bbwe!Microsoft.ZuneMusic"), "ZuneMusic");
        assert_eq!(source_name("vlc.exe"), "vlc");
        // Per-user Chromium installs: "<Browser>.<install code>" (Helium's real ID).
        assert_eq!(source_name("Helium.QNM4J2264EHLZR4PSRGUDLFSXA"), "Helium");
        assert_eq!(source_name("Chrome.ABCDEFGHIJKLMNOPQRSTUVWXYZ"), "Chrome");
        assert_eq!(source_name("helium.exe"), "Helium");
        assert_eq!(source_name(""), "");
        assert_eq!(source_name("é.exe"), "é", "no panic on a short name with wide letters");
        assert_eq!(source_name("éé"), "éé");
    }
}
