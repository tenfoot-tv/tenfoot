//! The line icons (launcher/ui/src/shells/living-room/icons.tsx), as SVG text
//! that Slint rasterises at the size it draws them. One 24-unit grid, one
//! stroke weight (1.6), round joins. Weather icons carry the skin's colours;
//! the others are drawn white and tinted with `colorize`.

use std::f64::consts::PI;

use launcher_core::weather::WeatherKind;

/// Colours for the weather icons: the text colour and the shell's sun and rain tokens.
pub struct WeatherInk<'a> {
    pub text: &'a str,
    pub sun: &'a str,
    pub rain: &'a str,
}

fn svg(body: &str) -> String {
    format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#ffffff" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round">{body}</svg>"##
    )
}

/// A cloud whose flat base sits on y = `base`.
fn cloud(base: f64) -> String {
    format!("M6.6 {base}h10.6a3.6 3.6 0 0 0 .5-7.17 5.2 5.2 0 0 0-10.05-.9A4.05 4.05 0 0 0 6.6 {base}z")
}

fn rays(cx: f64, cy: f64, inner: f64, outer: f64, count: u32) -> String {
    (0..count)
        .map(|i| {
            let a = f64::from(i) * 2.0 * PI / f64::from(count);
            let p = |r: f64| format!("{:.2} {:.2}", cx + r * a.cos(), cy + r * a.sin());
            format!("M{}L{}", p(inner), p(outer))
        })
        .collect()
}

/// A crescent moon around (cx, cy).
fn moon(cx: f64, cy: f64, r: f64) -> String {
    let (x, y) = (cx + r * 0.95, cy + r * 0.31);
    let (x2, y2) = (cx - r * 0.31, cy - r * 0.95);
    format!("M{x:.2} {y:.2}A{r:.2} {r:.2} 0 1 1 {x2:.2} {y2:.2}A{q:.2} {q:.2} 0 0 0 {x:.2} {y:.2}z", q = r * 0.78)
}

/// The weather now: after sunset a clear sky has a moon.
pub fn weather_at(kind: WeatherKind, night: bool, ink: &WeatherInk) -> String {
    let (t, sun) = (ink.text, ink.sun);
    match kind {
        WeatherKind::Clear if night => svg(&format!(r#"<path stroke="{sun}" d="{}"/>"#, moon(12.0, 12.0, 8.0))),
        WeatherKind::PartlyCloudy if night => svg(&format!(
            r#"<path stroke="{sun}" d="{}"/><path stroke="{t}" d="{}"/>"#,
            moon(8.2, 7.0, 4.4),
            cloud(20.0)
        )),
        _ => weather(kind, ink),
    }
}

pub fn weather(kind: WeatherKind, ink: &WeatherInk) -> String {
    let (t, sun, rain) = (ink.text, ink.sun, ink.rain);
    let cloud_at = |base: f64| format!(r#"<path stroke="{t}" d="{}"/>"#, cloud(base));
    let body = match kind {
        WeatherKind::Clear => {
            format!(
                r#"<g stroke="{sun}"><circle cx="12" cy="12" r="4.2"/><path d="{}"/></g>"#,
                rays(12.0, 12.0, 6.8, 9.4, 8)
            )
        }
        WeatherKind::PartlyCloudy => format!(
            r#"<g stroke="{sun}"><circle cx="8.4" cy="8" r="3"/><path d="{}"/></g>{}"#,
            rays(8.4, 8.0, 4.9, 6.6, 6),
            cloud_at(20.0)
        ),
        WeatherKind::Cloudy => cloud_at(18.5),
        WeatherKind::Rain => {
            format!(r#"{}<path stroke="{rain}" d="M8.6 18l-1 3M12.6 18l-1 3M16.6 18l-1 3"/>"#, cloud_at(15.0))
        }
        WeatherKind::Snow => format!(
            r#"{}<path stroke="{t}" stroke-width="3.2" d="M8 19.2h.01M12 21h.01M16 19.2h.01M10 22.6h.01M14 22.6h.01"/>"#,
            cloud_at(15.0)
        ),
        WeatherKind::Storm => format!(r#"{}<path stroke="{sun}" d="M12.8 16l-2.6 3.8h3.2l-2 3.4"/>"#, cloud_at(15.0)),
        WeatherKind::Fog => format!(r#"{}<path stroke="{t}" d="M4 17h16M6 20.5h12"/>"#, cloud_at(13.5)),
    };
    svg(&body)
}

/// An eight-tooth gear outline.
pub fn gear() -> String {
    let teeth = 8.0;
    let pitch = 2.0 * PI / teeth;
    let pt = |r: f64, a: f64| format!("{:.2} {:.2}", 12.0 + r * a.cos(), 12.0 + r * a.sin());
    let mut parts = Vec::new();
    for i in 0..8 {
        let a = f64::from(i) * pitch;
        parts.extend([
            pt(7.1, a - pitch * 0.3),
            pt(9.6, a - pitch * 0.17),
            pt(9.6, a + pitch * 0.17),
            pt(7.1, a + pitch * 0.3),
        ]);
    }
    svg(&format!(r#"<path d="M{}z"/><circle cx="12" cy="12" r="2.8"/>"#, parts.join("L")))
}

pub fn network() -> String {
    svg(
        r#"<path d="M2.8 9.2a13.4 13.4 0 0 1 18.4 0M6 12.6a8.8 8.8 0 0 1 12 0M9.2 16a4.2 4.2 0 0 1 5.6 0"/><path stroke-width="3.2" d="M12 19.4h.01"/>"#,
    )
}

/// The Wi-Fi arcs (largest first) and the dot, as in [`network`].
const WIFI_PARTS: [&str; 4] = [
    r#"<path stroke-width="3.2" d="M12 19.4h.01"/>"#,
    r#"<path d="M9.2 16a4.2 4.2 0 0 1 5.6 0"/>"#,
    r#"<path d="M6 12.6a8.8 8.8 0 0 1 12 0"/>"#,
    r#"<path d="M2.8 9.2a13.4 13.4 0 0 1 18.4 0"/>"#,
];

/// Wi-Fi at 0–4 bars: the dot and the arcs up to `bars` drawn full, the rest
/// faint, so the whole fan always shows.
pub fn wifi(bars: u8) -> String {
    let body: String = WIFI_PARTS
        .iter()
        .enumerate()
        .map(|(i, part)| {
            if i < usize::from(bars) {
                part.to_string()
            } else {
                part.replacen("<path ", r#"<path stroke-opacity="0.3" "#, 1)
            }
        })
        .collect();
    svg(&body)
}

/// A network cable's socket (a wall jack seen from the front), for "connected by cable".
pub fn wired() -> String {
    svg(
        r#"<path d="M4.2 5h15.6v10.4h-3.6v3.4H7.8v-3.4H4.2z"/><path d="M8.4 8.2v2.4M10.8 8.2v2.4M13.2 8.2v2.4M15.6 8.2v2.4"/>"#,
    )
}

/// Not connected: the Wi-Fi fan struck through.
pub fn offline() -> String {
    svg(&format!(r#"{}<path d="M4 3.5l16 17"/>"#, WIFI_PARTS.concat()))
}

/// A padlock (a network that needs a password).
pub fn lock() -> String {
    svg(
        r#"<rect x="5.4" y="10.6" width="13.2" height="9.6" rx="1.8"/><path d="M8.4 10.6V7.8a3.6 3.6 0 0 1 7.2 0v2.8"/>"#,
    )
}

pub fn add() -> String {
    svg(r#"<path d="M12 4.5v15M4.5 12h15"/>"#)
}

/// A new row: two rows of tiles, the lower one still short, and a small plus
/// where it will grow (the "Add a row" tile; "add" is "Add an app").
pub fn add_row() -> String {
    svg(
        r#"<rect x="3" y="4" width="18" height="6.4" rx="1.6"/><rect x="3" y="13.6" width="9" height="6.4" rx="1.6"/><path d="M18 13.4v7.2M14.4 17h7.2"/>"#,
    )
}

pub fn picture() -> String {
    svg(
        r#"<rect x="3" y="4.5" width="18" height="15" rx="2.2"/><circle cx="15.5" cy="9.5" r="1.8"/><path d="M3.5 17.5l5.2-5.4 4.3 4.4 2.2-2.2 4.8 4.6"/>"#,
    )
}

pub fn themes() -> String {
    svg(
        r#"<path d="M12 3.4c-4.9 0-8.6 3.7-8.6 8.4s3.8 8.6 8.2 8.6c1.2 0 1.8-.8 1.8-1.7 0-.5-.2-.9-.5-1.3-.3-.3-.5-.8-.5-1.3 0-1 .8-1.8 1.8-1.8h2.1c2.6 0 4.3-1.9 4.3-4.3 0-3.7-3.8-6.6-8.6-6.6z"/><circle cx="7.6" cy="11.4" r="1.2"/><circle cx="10.4" cy="7.4" r="1.2"/><circle cx="15" cy="7.6" r="1.2"/>"#,
    )
}

/// A globe: Tenfoot's website.
pub fn website() -> String {
    svg(
        r#"<circle cx="12" cy="12" r="8.8"/><path d="M3.2 12h17.6"/><path d="M12 3.2c5 5.2 5 12.4 0 17.6c-5-5.2-5-12.4 0-17.6z"/>"#,
    )
}

/// A USB stick.
pub fn usb() -> String {
    svg(
        r#"<rect x="8" y="2.8" width="8" height="5.4" rx="1"/><path d="M6.6 8.2h10.8v8.6a5.4 5.4 0 0 1-10.8 0z"/><path d="M10.4 5h.01M13.6 5h.01"/>"#,
    )
}

/// A warning triangle (notices).
pub fn warning() -> String {
    svg(r#"<path d="M12 3.6l9.4 16.4H2.6z"/><path d="M12 10v4.4"/><path stroke-width="2.6" d="M12 17.4h.01"/>"#)
}

/// A power symbol.
pub fn power() -> String {
    svg(r#"<path d="M12 3v8.4"/><path d="M7.2 6.4a7.4 7.4 0 1 0 9.6 0"/>"#)
}

/// The symbol a launcher action tile shows (`SymbolName` in types.ts).
pub fn symbol(name: &str) -> Option<String> {
    Some(match name {
        "settings" => gear(),
        "add" => add(),
        "add-row" => add_row(),
        "picture" => picture(),
        "themes" => themes(),
        "power" => power(),
        "website" => website(),
        "usb" => usb(),
        _ => return None,
    })
}

/// The condition in plain words, for screen readers.
pub fn condition(kind: WeatherKind) -> &'static str {
    match kind {
        WeatherKind::Clear => "Clear",
        WeatherKind::PartlyCloudy => "Partly cloudy",
        WeatherKind::Cloudy => "Cloudy",
        WeatherKind::Rain => "Rain",
        WeatherKind::Snow => "Snow",
        WeatherKind::Storm => "Storm",
        WeatherKind::Fog => "Fog",
    }
}

pub fn image(svg_text: &str) -> slint::Image {
    slint::Image::load_from_svg_data(svg_text.as_bytes()).unwrap_or_default()
}
