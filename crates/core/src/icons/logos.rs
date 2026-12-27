//! App logos (owner, 20 December 2026): Simple Icons (CC0 1.0; the brands
//! keep their trademarks), shipped with Tenfoot in one packed file so a tile's
//! picture can be an app's logo without internet.
//!
//! `resources/logos/simple-icons.tsv.gz`, made by `scripts/make_logo_pack.py`:
//! gzip text, the first line `#simple-icons <version>`, then one logo a line,
//! `slug<TAB>title<TAB>other names (commas)<TAB>path`. Every drawing is one
//! path on a 24 x 24 square. A logo is drawn in one colour on a plate
//! ([`Logo::svg`]): white on dark reads the same for every brand.

use std::io::Read;
use std::path::{Path, PathBuf};

use image::RgbaImage;

use super::picture;
use crate::skin::HexColor;

/// The pack's file inside `resources`.
pub const PACK_FILE: &str = "logos/simple-icons.tsv.gz";
/// The pack unpacked is about 4.5 MB; a broken or foreign file stops here.
const MAX_UNPACKED: u64 = 16 * 1024 * 1024;
/// A path longer than this is not a Simple Icons drawing.
const MAX_PATH: usize = 64 * 1024;
/// Shown before anything is typed: what people put on a TV most.
const FIRST: &[&str] = &[
    "netflix",
    "youtube",
    "spotify",
    "plex",
    "jellyfin",
    "kodi",
    "twitch",
    "steam",
    "primevideo",
    "crunchyroll",
    "vlcmediaplayer",
    "applemusic",
    "soundcloud",
    "tidal",
    "pluto",
    "emby",
    "retroarch",
    "googlechrome",
];

/// One logo.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Logo {
    /// Simple Icons' name for it (`netflix`): what a choice saves.
    pub slug: String,
    /// The brand as it writes itself (`Netflix`): the name under the picture.
    pub title: String,
    /// Other names it is known by (searched too).
    pub other: Vec<String>,
    /// The drawing: one SVG path on 24 x 24.
    pub path: String,
}

impl Logo {
    /// The logo in `ink` on a square `plate` (`None`: on nothing), with a
    /// sixth of the square around it so it never touches the tile's edge.
    pub fn svg(&self, ink: &HexColor, plate: Option<&HexColor>) -> String {
        let ground = plate.map_or(String::new(), |p| {
            format!(r#"<rect x="-6" y="-6" width="36" height="36" fill="{}"/>"#, &p.as_str()[..7])
        });
        format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="-6 -6 36 36">{ground}<path fill="{}" d="{}"/></svg>"#,
            &ink.as_str()[..7],
            self.path
        )
    }

    /// The logo as a tile picture: `ink` on `plate`, a full square.
    pub fn render(&self, ink: &HexColor, plate: &HexColor, size: u32) -> Result<RgbaImage, String> {
        picture::render_svg(self.svg(ink, Some(plate)).as_bytes(), size)
    }
}

/// Every logo of the pack, by slug.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LogoPack {
    /// The Simple Icons version it was made from.
    pub version: String,
    logos: Vec<Logo>,
}

impl LogoPack {
    /// The packed file's bytes.
    pub fn parse(packed: &[u8]) -> Result<LogoPack, String> {
        let mut text = String::new();
        flate2::read::GzDecoder::new(packed)
            .take(MAX_UNPACKED)
            .read_to_string(&mut text)
            .map_err(|e| format!("the app logos could not be read ({e})"))?;
        LogoPack::parse_text(&text)
    }

    /// The unpacked text. Lines that are not a logo are skipped.
    pub fn parse_text(text: &str) -> Result<LogoPack, String> {
        let mut lines = text.lines();
        let version = lines
            .next()
            .and_then(|l| l.strip_prefix("#simple-icons "))
            .ok_or("this is not Tenfoot's app logo file")?
            .trim()
            .to_string();
        let mut logos: Vec<Logo> = lines.filter_map(parse_line).collect();
        logos.sort_by(|a, b| a.slug.cmp(&b.slug));
        logos.dedup_by(|a, b| a.slug == b.slug);
        Ok(LogoPack { version, logos })
    }

    /// Reads the pack from `resources` (see [`locate`]).
    pub fn load() -> Option<LogoPack> {
        LogoPack::parse(&crate::host::read(&locate()?).ok()?).ok()
    }

    pub fn len(&self) -> usize {
        self.logos.len()
    }

    pub fn is_empty(&self) -> bool {
        self.logos.is_empty()
    }

    pub fn get(&self, slug: &str) -> Option<&Logo> {
        self.logos.binary_search_by(|l| l.slug.as_str().cmp(slug)).ok().map(|i| &self.logos[i])
    }

    /// The logos for what was typed, best first, at most `limit`, and how
    /// many matched in all. Nothing typed: the ones people use most on a TV.
    /// A logo matches when its name, its slug or another name holds every
    /// word typed; names that start with the words come first.
    pub fn search(&self, query: &str, limit: usize) -> (Vec<&Logo>, usize) {
        let words: Vec<String> = query.split_whitespace().map(fold).filter(|w| !w.is_empty()).collect();
        if words.is_empty() {
            let first: Vec<&Logo> = FIRST.iter().filter_map(|s| self.get(s)).take(limit).collect();
            return (first, self.len());
        }
        // The apps people put on a TV first among the names that start with
        // the words ("net": Netflix before .NET), then shorter names.
        let favourite = |logo: &Logo| FIRST.iter().position(|s| *s == logo.slug);
        let mut found: Vec<(u8, usize, usize, &Logo)> = self
            .logos
            .iter()
            .filter_map(|logo| {
                let fav = favourite(logo);
                rank(logo, &words).map(|r| {
                    let r = if r <= 1 && fav.is_some() { 0 } else { r };
                    (r, fav.unwrap_or(FIRST.len()), logo.title.chars().count(), logo)
                })
            })
            .collect();
        found.sort_by(|a, b| {
            (a.0, a.1, a.2).cmp(&(b.0, b.1, b.2)).then_with(|| fold(&a.3.title).cmp(&fold(&b.3.title)))
        });
        let total = found.len();
        (found.into_iter().take(limit).map(|(.., l)| l).collect(), total)
    }
}

fn parse_line(line: &str) -> Option<Logo> {
    let mut parts = line.split('\t');
    let (slug, title, other, path) = (parts.next()?, parts.next()?, parts.next()?, parts.next()?);
    let slug_ok =
        !slug.is_empty() && slug.len() <= 64 && slug.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit());
    // A path draws, never scripts or links: SVG path letters, numbers and separators only.
    let path_ok = !path.is_empty()
        && path.len() <= MAX_PATH
        && path.bytes().all(|b| b.is_ascii_alphanumeric() || b" .,-+".contains(&b));
    (slug_ok && path_ok && !title.trim().is_empty() && parts.next().is_none()).then(|| Logo {
        slug: slug.to_string(),
        title: title.trim().to_string(),
        other: other.split(',').map(str::trim).filter(|o| !o.is_empty()).map(str::to_string).collect(),
        path: path.to_string(),
    })
}

/// A name as the search compares it: lower case letters and digits only
/// ("NetEase Cloud Music" -> "neteasecloudmusic", "Café" -> "cafe").
pub fn fold(text: &str) -> String {
    text.chars()
        .flat_map(char::to_lowercase)
        .map(|c| match c {
            'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' => 'a',
            'è' | 'é' | 'ê' | 'ë' => 'e',
            'ì' | 'í' | 'î' | 'ï' => 'i',
            'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ø' => 'o',
            'ù' | 'ú' | 'û' | 'ü' => 'u',
            'ñ' => 'n',
            'ç' => 'c',
            other => other,
        })
        .filter(char::is_ascii_alphanumeric)
        .collect()
}

/// How well a logo matches every word (lower is better), or `None`.
fn rank(logo: &Logo, words: &[String]) -> Option<u8> {
    let title = fold(&logo.title);
    let whole: String = words.concat();
    if title == whole || logo.slug == whole {
        return Some(0);
    }
    if title.starts_with(&whole) || logo.slug.starts_with(&whole) {
        return Some(1);
    }
    let title_words: Vec<String> = logo.title.split_whitespace().map(fold).collect();
    if words.iter().all(|w| title_words.iter().any(|t| t.starts_with(w.as_str()))) {
        return Some(2);
    }
    if words.iter().all(|w| title.contains(w.as_str()) || logo.slug.contains(w.as_str())) {
        return Some(3);
    }
    let others: Vec<String> = logo.other.iter().map(|o| fold(o)).collect();
    words.iter().all(|w| others.iter().any(|o| o.contains(w.as_str()))).then_some(4)
}

/// Finds the pack: `TV_LAUNCHER_RESOURCES` first, then next to the program
/// and in the folders above it, then (a development build) the repository's
/// own `resources`.
pub fn locate() -> Option<PathBuf> {
    if cfg!(target_arch = "wasm32") {
        return Some(Path::new(crate::host::ASSETS_DIR).join(PACK_FILE));
    }
    if let Some(dir) = std::env::var_os("TV_LAUNCHER_RESOURCES") {
        let file = Path::new(&dir).join(PACK_FILE);
        if file.is_file() {
            return Some(file);
        }
    }
    #[cfg(target_os = "android")]
    let exe = crate::android::home().map(|h| h.join("resources"));
    #[cfg(not(target_os = "android"))]
    let exe = std::env::current_exe().ok();
    let near = exe.iter().flat_map(|e| e.ancestors().skip(1).take(5)).map(|d| d.join("resources").join(PACK_FILE));
    // A development build also finds the repository's copy (a release build
    // keeps no build-PC path in it).
    let built =
        cfg!(debug_assertions).then(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../../resources").join(PACK_FILE));
    near.chain(built).find(|f| f.is_file())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) const SAMPLE: &str = "#simple-icons 16.41.0
netflix\tNetflix\t\tm5.398 0 8.348 23.602c2.346.059 4.856.398 4.856.398L10.113 0H5.398z
netgear\tNETGEAR\t\tM0 0h24v24H0z
neteasecloudmusic\tNetEase Cloud Music\t网易云音乐\tM12 0a12 12 0 1 0 0 24z
youtube\tYouTube\tYT\tM23.5 6.2v11.6H.5V6.2z
spotify\tSpotify\t\tM12 0C5.4 0 0 5.4 0 12z
bad slug\tNope\t\tM0 0z
script\tScript\t\t<script>alert(1)</script>
";

    pub(crate) fn sample() -> LogoPack {
        LogoPack::parse_text(SAMPLE).unwrap()
    }

    #[test]
    fn the_pack_reads_and_skips_what_is_not_a_logo() {
        let pack = sample();
        assert_eq!(pack.version, "16.41.0");
        assert_eq!(pack.len(), 5, "the bad slug and the script are left out");
        assert_eq!(pack.get("youtube").unwrap().other, ["YT"]);
        assert!(pack.get("script").is_none());
        assert!(LogoPack::parse_text("netflix\tNetflix\t\tM0 0z").is_err(), "no version line");
    }

    #[test]
    fn a_packed_file_unpacks() {
        use std::io::Write;
        let mut e = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
        e.write_all(SAMPLE.as_bytes()).unwrap();
        assert_eq!(LogoPack::parse(&e.finish().unwrap()).unwrap(), sample());
        assert!(LogoPack::parse(b"not gzip").is_err());
    }

    #[test]
    fn search_puts_names_that_start_with_the_words_first() {
        let pack = sample();
        let titles = |q: &str| pack.search(q, 10).0.iter().map(|l| l.title.clone()).collect::<Vec<_>>();
        assert_eq!(titles("net"), ["Netflix", "NETGEAR", "NetEase Cloud Music"]);
        assert_eq!(titles("NETFLIX"), ["Netflix"]);
        assert_eq!(titles("cloud music"), ["NetEase Cloud Music"]);
        assert_eq!(titles("yt"), ["YouTube"], "another name");
        assert!(titles("zzz").is_empty());
        let (some, total) = pack.search("net", 2);
        assert_eq!((some.len(), total), (2, 3), "the count says how many matched in all");
        let (first, all) = pack.search("  ", 3);
        assert_eq!(first.iter().map(|l| l.slug.as_str()).collect::<Vec<_>>(), ["netflix", "youtube", "spotify"]);
        assert_eq!(all, 5);
    }

    #[test]
    fn a_logo_is_drawn_in_one_colour_on_its_plate() {
        let pack = sample();
        let white = HexColor::parse("#ffffff").unwrap();
        let plate = HexColor::parse("#1a1d2e").unwrap();
        let svg = pack.get("netgear").unwrap().svg(&white, Some(&plate));
        assert!(svg.contains(r##"fill="#1a1d2e""##) && svg.contains(r##"fill="#ffffff""##), "{svg}");
        let picture = pack.get("netgear").unwrap().render(&white, &plate, 72).unwrap();
        assert_eq!(picture.dimensions(), (72, 72));
        assert_eq!(picture.get_pixel(1, 1).0, [0x1a, 0x1d, 0x2e, 255], "the plate at the edge");
        assert_eq!(picture.get_pixel(36, 36).0, [255, 255, 255, 255], "the logo in the middle");
    }

    #[test]
    fn the_shipped_pack_is_simple_icons() {
        let pack = LogoPack::parse(&std::fs::read(locate().expect("resources/logos is there")).unwrap()).unwrap();
        assert!(pack.len() > 3000, "{}", pack.len());
        assert!(pack.version.starts_with("16."), "{}", pack.version);
        for slug in ["netflix", "youtube", "spotify", "plex", "kodi", "steam"] {
            assert!(pack.get(slug).is_some(), "{slug}");
        }
        assert_eq!(pack.search("", 18).0.len(), FIRST.iter().filter(|s| pack.get(s).is_some()).count());
    }

    proptest::proptest! {
        /// Whatever is typed, the search answers, within its limit, and every
        /// logo it finds holds what was typed somewhere.
        #[test]
        fn search_never_fails(query in "\\PC{0,12}", limit in 0usize..30) {
            let pack = sample();
            let (found, total) = pack.search(&query, limit);
            proptest::prop_assert!(found.len() <= limit && found.len() <= total.max(found.len()));
            let words: Vec<String> = query.split_whitespace().map(fold).filter(|w| !w.is_empty()).collect();
            for logo in found.iter().filter(|_| !words.is_empty()) {
                let all = format!("{}{}{}", fold(&logo.title), logo.slug, logo.other.iter().map(|o| fold(o)).collect::<String>());
                proptest::prop_assert!(words.iter().all(|w| all.contains(w.as_str())), "{query:?} found {}", logo.title);
            }
        }

        /// Folding is done once: folding again changes nothing.
        #[test]
        fn folding_twice_is_folding_once(text in "\\PC{0,20}") {
            proptest::prop_assert_eq!(fold(&fold(&text)), fold(&text));
        }
    }
}
