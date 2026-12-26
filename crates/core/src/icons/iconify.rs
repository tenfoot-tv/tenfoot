//! Find a picture online (owner, 20 December 2026): Iconify's free public
//! search (https://iconify.design). Only icon sets whose licence asks for no
//! credit line are searched, and only the word typed is sent. Nothing here
//! runs before the person said OK once (config.json `onlinePictures`), and
//! only the daemon downloads (CONTRIBUTING.md rule 1), through a [`Fetcher`] with
//! its size limits and timeouts; the tests use a fake one.
//!
//! A search is two kinds of request: `/search` for the names, then one
//! `/<set>.json?icons=...` per set for the drawings.

use std::collections::BTreeMap;

use image::RgbaImage;
use serde::{Deserialize, Serialize};

use super::fetch::{Fetcher, MANIFEST_LIMIT};
use super::picture;
use crate::skin::HexColor;

/// Iconify's public API.
pub const API: &str = "https://api.iconify.design";
/// How many pictures one search shows (Iconify answers at least 32).
pub const SEARCH_LIMIT: usize = 48;
/// A typed word is cut to this many letters.
pub const MAX_QUERY: usize = 40;
/// One drawing larger than this is not an icon.
const MAX_BODY: usize = 64 * 1024;

/// The sets searched: `(prefix, name, licence)`. Each licence asks for no
/// credit line beside the picture (no CC BY, nothing "attribution required").
pub const SETS: &[(&str, &str, &str)] = &[
    ("mdi", "Material Design Icons", "Apache-2.0"),
    ("material-symbols", "Material Symbols", "Apache-2.0"),
    ("ph", "Phosphor", "MIT"),
    ("lucide", "Lucide", "ISC"),
    ("tabler", "Tabler Icons", "MIT"),
    ("mingcute", "MingCute", "Apache-2.0"),
    ("ri", "Remix Icon", "Apache-2.0"),
    ("carbon", "Carbon", "Apache-2.0"),
    ("heroicons", "Heroicons", "MIT"),
    ("iconoir", "Iconoir", "MIT"),
    ("fluent", "Fluent UI System Icons", "MIT"),
    ("bi", "Bootstrap Icons", "MIT"),
];
/// Licences that ask for no credit line (Iconify's `license.spdx`).
const FREE_LICENCES: &[&str] = &["CC0-1.0", "MIT", "Apache-2.0", "ISC", "Unlicense", "0BSD"];

/// One picture found.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FoundIcon {
    /// `<set>:<name>` (`mdi:film-reel`): what a choice asks for again.
    pub id: String,
    /// The name made readable ("Film reel"), shown and said aloud.
    pub name: String,
    /// The drawing, an SVG in `currentColor` (the screen draws it in its ink).
    pub svg: String,
}

/// Whether `id` is `<set>:<name>` of a set that may be searched.
pub fn allowed(id: &str) -> bool {
    id.split_once(':').is_some_and(|(set, name)| {
        SETS.iter().any(|(p, _, _)| *p == set)
            && !name.is_empty()
            && name.len() <= 80
            && name.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
    })
}

/// "film-reel" -> "Film reel".
pub fn readable(name: &str) -> String {
    let words = name.split('-').filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ");
    let mut chars = words.chars();
    chars.next().map(|c| c.to_uppercase().chain(chars).collect()).unwrap_or_default()
}

/// The word as it is sent: trimmed, at most [`MAX_QUERY`] letters.
pub fn clean_query(query: &str) -> String {
    query.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(MAX_QUERY).collect()
}

/// The search address for a word.
pub fn search_url(query: &str) -> String {
    let prefixes: Vec<&str> = SETS.iter().map(|(p, _, _)| *p).collect();
    let mut url = url::Url::parse(&format!("{API}/search")).expect("a fixed address");
    url.query_pairs_mut()
        .append_pair("query", &clean_query(query))
        .append_pair("limit", &SEARCH_LIMIT.to_string())
        .append_pair("prefixes", &prefixes.join(","));
    url.to_string()
}

#[derive(Deserialize)]
struct SearchReply {
    #[serde(default)]
    icons: Vec<String>,
    #[serde(default)]
    collections: BTreeMap<String, Collection>,
}

#[derive(Deserialize)]
struct Collection {
    #[serde(default)]
    license: Option<Licence>,
}

#[derive(Deserialize)]
struct Licence {
    #[serde(default)]
    spdx: Option<String>,
}

#[derive(Deserialize)]
struct SetReply {
    #[serde(default)]
    icons: BTreeMap<String, IconData>,
    #[serde(default)]
    aliases: BTreeMap<String, Alias>,
    #[serde(default)]
    width: Option<f32>,
    #[serde(default)]
    height: Option<f32>,
}

#[derive(Deserialize)]
struct IconData {
    body: String,
    #[serde(default)]
    left: Option<f32>,
    #[serde(default)]
    top: Option<f32>,
    #[serde(default)]
    width: Option<f32>,
    #[serde(default)]
    height: Option<f32>,
}

#[derive(Deserialize)]
struct Alias {
    parent: String,
}

/// The names a search answer lists, in its order: only allowed sets, and
/// none whose set says a licence that asks for a credit line.
fn names_of(reply: &[u8]) -> Result<Vec<String>, String> {
    let reply: SearchReply =
        serde_json::from_slice(reply).map_err(|_| "Iconify's answer could not be read".to_string())?;
    let refused = |set: &str| {
        reply
            .collections
            .get(set)
            .and_then(|c| c.license.as_ref())
            .and_then(|l| l.spdx.as_deref())
            .is_some_and(|spdx| !FREE_LICENCES.contains(&spdx))
    };
    Ok(reply
        .icons
        .into_iter()
        .filter(|id| allowed(id) && !id.split_once(':').is_some_and(|(set, _)| refused(set)))
        .take(SEARCH_LIMIT)
        .collect())
}

/// A drawing that only draws: no scripts, no pictures from elsewhere, no
/// links outside itself.
fn safe_body(body: &str) -> bool {
    // Without spaces, so `href = "..."` or `< image` can't slip past the words below.
    let lower: String = body.chars().filter(|c| !c.is_whitespace()).collect::<String>().to_ascii_lowercase();
    body.len() <= MAX_BODY
        && !["<script", "<image", "<feimage", "<foreignobject", "<iframe", "javascript:", "url(", "<style", "@import"]
            .iter()
            .any(|bad| lower.contains(bad))
        && lower.match_indices("href=").all(|(at, _)| lower[at + 5..].trim_start_matches(['"', '\'']).starts_with('#'))
}

/// The drawings a set answer holds, as SVGs, by name (an alias by its own name).
fn drawings_of(reply: &[u8]) -> Result<BTreeMap<String, String>, String> {
    let reply: SetReply =
        serde_json::from_slice(reply).map_err(|_| "Iconify's answer could not be read".to_string())?;
    let (w, h) = (reply.width.unwrap_or(16.0), reply.height.unwrap_or(16.0));
    let svg = |data: &IconData| {
        let (left, top) = (data.left.unwrap_or(0.0), data.top.unwrap_or(0.0));
        let (w, h) = (data.width.unwrap_or(w), data.height.unwrap_or(h));
        safe_body(&data.body).then(|| {
            format!(r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="{left} {top} {w} {h}">{}</svg>"#, data.body)
        })
    };
    let mut out: BTreeMap<String, String> =
        reply.icons.iter().filter_map(|(name, data)| Some((name.clone(), svg(data)?))).collect();
    for (name, alias) in &reply.aliases {
        if let Some(data) = reply.icons.get(&alias.parent)
            && let Some(drawn) = svg(data)
        {
            out.insert(name.clone(), drawn);
        }
    }
    Ok(out)
}

fn set_url(set: &str, names: &[&str]) -> String {
    format!("{API}/{set}.json?icons={}", names.join(","))
}

/// Searches Iconify for a word: the pictures in the answer's order. An
/// empty word finds nothing and sends nothing.
pub fn search(fetcher: &dyn Fetcher, query: &str) -> Result<Vec<FoundIcon>, String> {
    if clean_query(query).is_empty() {
        return Ok(Vec::new());
    }
    let names = names_of(&fetcher.get(&search_url(query), MANIFEST_LIMIT)?.body)?;
    let mut by_set: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for id in &names {
        if let Some((set, name)) = id.split_once(':') {
            by_set.entry(set).or_default().push(name);
        }
    }
    let mut drawn: BTreeMap<String, String> = BTreeMap::new();
    for (set, list) in by_set {
        let reply = fetcher.get(&set_url(set, &list), MANIFEST_LIMIT)?;
        for (name, svg) in drawings_of(&reply.body)? {
            drawn.insert(format!("{set}:{name}"), svg);
        }
    }
    Ok(names
        .into_iter()
        .filter_map(|id| {
            let svg = drawn.remove(&id)?;
            let name = readable(id.split_once(':').map_or("", |(_, n)| n));
            Some(FoundIcon { id, name, svg })
        })
        .collect())
}

/// One picture by its id, drawn in `ink` on a square `plate` (a tile picture).
pub fn fetch(
    fetcher: &dyn Fetcher,
    id: &str,
    ink: &HexColor,
    plate: &HexColor,
    size: u32,
) -> Result<RgbaImage, String> {
    if !allowed(id) {
        return Err("that picture is not one Tenfoot may use".into());
    }
    let (set, name) = id.split_once(':').unwrap_or_default();
    let reply = fetcher.get(&set_url(set, &[name]), MANIFEST_LIMIT)?;
    let svg = drawings_of(&reply.body)?.remove(name).ok_or("that picture is no longer on Iconify")?;
    picture::render_svg(on_plate(&svg, ink, Some(plate)).as_bytes(), size)
}

/// A found drawing in `ink`, a sixth of the square around it, on `plate`
/// (`None`: on nothing, as the results grid draws it over its own plate).
pub fn on_plate(svg: &str, ink: &HexColor, plate: Option<&HexColor>) -> String {
    let inner = svg.replace("currentColor", &ink.as_str()[..7]);
    let ground =
        plate.map_or(String::new(), |p| format!(r#"<rect width="36" height="36" fill="{}"/>"#, &p.as_str()[..7]));
    format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 36 36">{ground}<svg x="6" y="6" width="24" height="24" {}</svg>"#,
        inner.trim_start_matches("<svg ")
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::icons::fetch::tests::FakeFetcher;

    const FILM: &str = r#"{"icons":["mdi:film","lucide:film","mdi:film-reel","solar:film-bold","cc:film","mdi:FILM"],"total":6,"collections":{"mdi":{"license":{"spdx":"Apache-2.0"}},"lucide":{"license":{"spdx":"ISC"}}}}"#;
    const MDI: &str = r#"{"prefix":"mdi","width":24,"height":24,"aliases":{"film-reel":{"parent":"movie-roll"}},"icons":{"film":{"body":"<path fill=\"currentColor\" d=\"M0 0h24v24H0z\"/>"},"movie-roll":{"body":"<circle fill=\"currentColor\" cx=\"12\" cy=\"12\" r=\"10\"/>"}}}"#;
    const LUCIDE: &str = r#"{"prefix":"lucide","width":24,"height":24,"icons":{"film":{"body":"<image href=\"file:///c:/secret.png\"/>"}}}"#;

    fn fake() -> FakeFetcher {
        FakeFetcher::default()
            .serve(&search_url("film"), FILM)
            .serve(&set_url("mdi", &["film", "film-reel"]), MDI)
            .serve(&set_url("lucide", &["film"]), LUCIDE)
            .serve(&set_url("mdi", &["film"]), MDI)
    }

    #[test]
    fn only_sets_that_need_no_credit_line_are_searched() {
        for (prefix, _, licence) in SETS {
            assert!(FREE_LICENCES.contains(licence), "{prefix}: {licence}");
        }
        let url = search_url("film");
        assert!(url.starts_with("https://api.iconify.design/search?query=film&limit=48&prefixes=mdi%2C"), "{url}");
        assert!(!url.contains("solar"), "Solar asks for a credit line (CC BY 4.0)");
        assert!(allowed("mdi:film-reel") && !allowed("solar:film") && !allowed("mdi:") && !allowed("mdi:../x"));
    }

    #[test]
    fn a_search_finds_drawings_with_readable_names() {
        let fetcher = fake();
        let found = search(&fetcher, " film ").unwrap();
        let names: Vec<(&str, &str)> = found.iter().map(|f| (f.id.as_str(), f.name.as_str())).collect();
        // Solar, an unknown set, an upper-case name and an unsafe drawing (Lucide's) are left out.
        assert_eq!(names, [("mdi:film", "Film"), ("mdi:film-reel", "Film reel")]);
        assert!(found[1].svg.contains("<circle"), "an alias draws its parent: {}", found[1].svg);
        assert!(found[0].svg.starts_with(r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24">"#));
        let asked = fetcher.asked.borrow();
        assert_eq!(asked.len(), 3, "one search, one request per set: {asked:?}");
        assert!(asked.iter().all(|u| u.starts_with(API)), "{asked:?}");
    }

    #[test]
    fn nothing_typed_sends_nothing() {
        let fetcher = FakeFetcher::default();
        assert_eq!(search(&fetcher, "   "), Ok(Vec::new()));
        assert!(fetcher.asked.borrow().is_empty());
    }

    #[test]
    fn no_network_is_an_answer_not_a_crash() {
        assert!(search(&FakeFetcher::default(), "film").is_err());
        let broken = FakeFetcher::default().serve(&search_url("film"), "<html>");
        assert!(search(&broken, "film").is_err());
    }

    #[test]
    fn a_chosen_picture_is_drawn_on_its_plate() {
        let ink = HexColor::parse("#ffffff").unwrap();
        let plate = HexColor::parse("#1a1d2e").unwrap();
        let picture = fetch(&fake(), "mdi:film", &ink, &plate, 72).unwrap();
        assert_eq!(picture.dimensions(), (72, 72));
        assert_eq!(picture.get_pixel(1, 1).0, [0x1a, 0x1d, 0x2e, 255]);
        assert_eq!(picture.get_pixel(36, 36).0, [255, 255, 255, 255]);
        assert!(fetch(&fake(), "solar:film", &ink, &plate, 72).is_err());
        assert!(fetch(&fake(), "lucide:film", &ink, &plate, 72).is_err(), "an unsafe drawing is refused");
    }

    #[test]
    fn unsafe_drawings_are_refused() {
        assert!(safe_body(r##"<use href="#a"/><path id="a" d="M0 0"/>"##));
        assert!(!safe_body(r#"<use href="http://x/a.svg#a"/>"#));
        assert!(!safe_body(r#"<image xlink:href="data:x"/>"#));
        assert!(!safe_body(r#"<script>alert(1)</script>"#));
        assert!(!safe_body(r#"<use href = "\\host\x.svg#a"/>"#));
        assert!(!safe_body(r#"<filter><feImage href="c:/secret.png"/></filter>"#));
        assert!(!safe_body(r#"<path fill="url( file:///c:/x )"/>"#));
        assert!(!safe_body(&"a".repeat(MAX_BODY + 1)));
    }

    proptest::proptest! {
        /// Whatever is typed, the address stays Iconify's search with the
        /// allowed sets, and the word is cut to its limit.
        #[test]
        fn any_word_makes_a_safe_address(query in "\\PC{0,80}") {
            let url = url::Url::parse(&search_url(&query)).unwrap();
            proptest::prop_assert_eq!(url.host_str(), Some("api.iconify.design"));
            proptest::prop_assert_eq!(url.path(), "/search");
            let sent = url.query_pairs().find(|(k, _)| k == "query").map(|(_, v)| v.into_owned()).unwrap();
            proptest::prop_assert!(sent.chars().count() <= MAX_QUERY);
            proptest::prop_assert_eq!(url.query_pairs().count(), 3);
        }

        #[test]
        fn readable_names_have_no_dashes(name in "[a-z0-9-]{0,30}") {
            proptest::prop_assert!(!readable(&name).contains('-'));
        }
    }
}
