//! Weather cache and request (plan §4.12): Open-Meteo daily forecast, 5 days,
//! current conditions, at most every 30 minutes, last answer kept on disk in
//! `weather.json` and shown (marked as old) when the network is down.
//!
//! The UI-side shape is `launcher/ui/src/core/data/types.ts` (`Weather`, see
//! `docs/contracts.md` §6); [`UiWeather`] serialises to exactly that.
//! Parsing and the refresh rules are pure and tested with fixtures; the only
//! network call is [`http_get`], passed in as a function so tests never touch
//! the network.

use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::config::{ConfigPaths, TemperatureUnit, WeatherPlace, read_json, write_json};
use crate::protocol::{Country, Place};

/// Licence credit the card must show (CC BY 4.0, plan §4.12).
pub const ATTRIBUTION: &str = "Weather data by Open-Meteo.com";
/// How the daemon's notice for a failed town search starts; Settings shows such
/// a notice in its weather status.
pub const SEARCH_FAILED: &str = "The place could not be found";
/// Forecast requests at most this often (plan §6.4 rule 7).
pub const REFRESH_EVERY_SECS: u64 = 30 * 60;
/// Without any answer yet, a failed request is retried after this long.
pub const RETRY_WITHOUT_DATA_SECS: u64 = 5 * 60;
/// An answer older than this is shown marked as old.
pub const STALE_AFTER_SECS: u64 = 2 * REFRESH_EVERY_SECS;
pub const FORECAST_DAYS: usize = 5;
/// Two days of hours, so the next half day is there until late at night.
pub const FORECAST_HOURS: usize = 48;
const CACHE_SCHEMA: u32 = 1;

/// The kinds of weather the UI draws (`WeatherKind` in types.ts).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum WeatherKind {
    Clear,
    PartlyCloudy,
    Cloudy,
    Rain,
    Snow,
    Storm,
    Fog,
}

/// WMO weather interpretation code (Open-Meteo `weather_code`) to a kind and plain words.
pub fn describe(code: u8) -> (WeatherKind, &'static str) {
    use WeatherKind::*;
    match code {
        0 => (Clear, "Clear sky"),
        1 => (PartlyCloudy, "Mostly clear"),
        2 => (PartlyCloudy, "Partly cloudy"),
        3 => (Cloudy, "Cloudy"),
        45 | 48 => (Fog, "Fog"),
        51..=57 => (Rain, "Drizzle"),
        61 | 80 => (Rain, "Light rain"),
        63 | 81 => (Rain, "Rain"),
        65 | 82 => (Rain, "Heavy rain"),
        66 | 67 => (Rain, "Freezing rain"),
        71 | 85 => (Snow, "Light snow"),
        73 | 75 | 86 => (Snow, "Snow"),
        77 => (Snow, "Snow grains"),
        95 => (Storm, "Thunderstorm"),
        96..=99 => (Storm, "Thunderstorm with hail"),
        _ => (Cloudy, "Cloudy"),
    }
}

/// What the forecast request returned, in the cache.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Forecast {
    pub temperature: f64,
    pub code: u8,
    /// The sun is down there now.
    #[serde(default)]
    pub night: bool,
    /// What the air feels like; an older kept answer has none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub feels_like: Option<f64>,
    pub days: Vec<ForecastDay>,
    /// Hour by hour from midnight today, at most [`FORECAST_HOURS`].
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hours: Vec<ForecastHour>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ForecastHour {
    /// The place's own time, `YYYY-MM-DDTHH:MM`.
    pub time: String,
    pub code: u8,
    pub temperature: f64,
    #[serde(default)]
    pub night: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ForecastDay {
    /// Local ISO date, `YYYY-MM-DD`.
    pub date: String,
    pub code: u8,
    pub high: f64,
    pub low: f64,
}

/// `weather.json`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WeatherCache {
    pub schema: u32,
    pub place: WeatherPlace,
    pub unit: TemperatureUnit,
    /// Unix seconds of the last request, answered or not (rate limit).
    pub last_attempt: u64,
    /// Unix seconds of the last answer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fetched_at: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub forecast: Option<Forecast>,
}

/// The UI's `Weather` (types.ts).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UiWeather {
    pub place: String,
    /// `"C"` or `"F"`.
    pub unit: String,
    pub now: UiNow,
    pub days: Vec<UiDay>,
    /// Hour by hour from midnight on the day of the answer; empty in an answer
    /// kept from before.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hours: Vec<UiHour>,
    pub fetched_at: String,
    pub stale: bool,
    pub attribution: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UiNow {
    pub temperature: i32,
    pub kind: WeatherKind,
    pub description: String,
    /// The sun is down there now: a moon instead of a sun (16 December 2026).
    #[serde(default)]
    pub night: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub feels_like: Option<i32>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UiHour {
    /// The place's own time, `YYYY-MM-DDTHH:MM`.
    pub time: String,
    pub kind: WeatherKind,
    pub temperature: i32,
    #[serde(default)]
    pub night: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UiDay {
    pub date: String,
    pub kind: WeatherKind,
    pub high: i32,
    pub low: i32,
}

/// One answer of the geocoding search, for "pick from a list, no typing".
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaceChoice {
    /// "Springfield, Illinois, United States".
    pub label: String,
    pub name: String,
    pub latitude: f64,
    pub longitude: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub country_code: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub population: Option<u64>,
    /// State or region (`admin1`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub region: Option<String>,
    /// Country name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub country: Option<String>,
}

impl PlaceChoice {
    pub fn to_place(&self) -> WeatherPlace {
        WeatherPlace { name: self.label.clone(), latitude: self.latitude, longitude: self.longitude }
    }

    /// The protocol's `Place` (setup wizard, settings).
    pub fn to_wire(&self) -> Place {
        Place {
            name: self.name.clone(),
            region: self.region.clone().unwrap_or_default(),
            country: self.country.clone().unwrap_or_default(),
            latitude: self.latitude,
            longitude: self.longitude,
        }
    }
}

/// The place config.json keeps for a protocol `Place`: "Name, Region, Country".
pub fn place_from_wire(place: &Place) -> WeatherPlace {
    let mut name = place.name.clone();
    for part in [&place.region, &place.country] {
        if !part.is_empty() && *part != place.name {
            name.push_str(", ");
            name.push_str(part);
        }
    }
    WeatherPlace { name, latitude: place.latitude, longitude: place.longitude }
}

// ---- Countries and towns for "pick from a list, no typing" ----

/// Countries the setup wizard lists, and their larger towns (looked up by name
/// with the geocoding service, so the list holds no coordinates). Anywhere
/// else: search by name (`weather {action: search}`).
pub const COUNTRIES: &[(&str, &str, &[&str])] = &[
    ("AR", "Argentina", &["Buenos Aires", "Córdoba", "Rosario", "Mendoza", "La Plata", "Mar del Plata"]),
    ("AU", "Australia", &["Sydney", "Melbourne", "Brisbane", "Perth", "Adelaide", "Canberra", "Hobart", "Darwin"]),
    ("AT", "Austria", &["Vienna", "Graz", "Linz", "Salzburg", "Innsbruck"]),
    ("BE", "Belgium", &["Brussels", "Antwerp", "Ghent", "Charleroi", "Liège", "Bruges"]),
    ("BR", "Brazil", &["São Paulo", "Rio de Janeiro", "Brasília", "Salvador", "Fortaleza", "Belo Horizonte"]),
    (
        "CA",
        "Canada",
        &["Toronto", "Montreal", "Vancouver", "Calgary", "Edmonton", "Ottawa", "Winnipeg", "Quebec City", "Halifax"],
    ),
    ("DK", "Denmark", &["Copenhagen", "Aarhus", "Odense", "Aalborg"]),
    ("FI", "Finland", &["Helsinki", "Espoo", "Tampere", "Turku", "Oulu"]),
    ("FR", "France", &["Paris", "Marseille", "Lyon", "Toulouse", "Nice", "Nantes", "Strasbourg", "Bordeaux", "Lille"]),
    ("DE", "Germany", &["Berlin", "Hamburg", "Munich", "Cologne", "Frankfurt", "Stuttgart", "Düsseldorf", "Leipzig"]),
    ("GR", "Greece", &["Athens", "Thessaloniki", "Patras", "Heraklion"]),
    ("IN", "India", &["Mumbai", "Delhi", "Bengaluru", "Hyderabad", "Chennai", "Kolkata", "Pune", "Ahmedabad"]),
    ("IE", "Ireland", &["Dublin", "Cork", "Limerick", "Galway", "Waterford"]),
    ("IT", "Italy", &["Rome", "Milan", "Naples", "Turin", "Palermo", "Genoa", "Bologna", "Florence"]),
    ("JP", "Japan", &["Tokyo", "Yokohama", "Osaka", "Nagoya", "Sapporo", "Fukuoka", "Kobe", "Kyoto"]),
    ("MX", "Mexico", &["Mexico City", "Guadalajara", "Monterrey", "Puebla", "Tijuana", "Mérida"]),
    ("NL", "Netherlands", &["Amsterdam", "Rotterdam", "The Hague", "Utrecht", "Eindhoven", "Groningen"]),
    ("NZ", "New Zealand", &["Auckland", "Wellington", "Christchurch", "Hamilton", "Dunedin"]),
    ("NO", "Norway", &["Oslo", "Bergen", "Trondheim", "Stavanger", "Tromsø"]),
    ("PL", "Poland", &["Warsaw", "Kraków", "Łódź", "Wrocław", "Poznań", "Gdańsk"]),
    ("PT", "Portugal", &["Lisbon", "Porto", "Braga", "Coimbra", "Faro"]),
    ("ZA", "South Africa", &["Johannesburg", "Cape Town", "Durban", "Pretoria", "Port Elizabeth"]),
    ("ES", "Spain", &["Madrid", "Barcelona", "Valencia", "Seville", "Zaragoza", "Málaga", "Bilbao"]),
    ("SE", "Sweden", &["Stockholm", "Gothenburg", "Malmö", "Uppsala", "Umeå"]),
    ("CH", "Switzerland", &["Zurich", "Geneva", "Basel", "Bern", "Lausanne", "Lugano"]),
    (
        "GB",
        "United Kingdom",
        &[
            "London",
            "Birmingham",
            "Manchester",
            "Glasgow",
            "Leeds",
            "Liverpool",
            "Edinburgh",
            "Bristol",
            "Cardiff",
            "Belfast",
        ],
    ),
    (
        "US",
        "United States",
        &[
            "New York",
            "Los Angeles",
            "Chicago",
            "Houston",
            "Phoenix",
            "Philadelphia",
            "San Antonio",
            "San Diego",
            "Dallas",
            "Jacksonville",
            "Seattle",
            "Denver",
            "Boston",
            "Atlanta",
            "Miami",
            "Minneapolis",
        ],
    ),
];

/// The country list for the wizard.
pub fn countries() -> Vec<Country> {
    COUNTRIES.iter().map(|(code, name, _)| Country { code: (*code).into(), name: (*name).into() }).collect()
}

/// The larger towns of a country (one geocoding request per town; run it off
/// the daemon's run loop), or the places matching `name` in that country.
pub fn places_in_country(
    country: &str,
    name: Option<&str>,
    fetch: impl Fn(&str) -> Result<String, String>,
) -> Result<Vec<Place>, String> {
    let code = country.to_ascii_uppercase();
    if let Some(name) = name.filter(|n| !n.trim().is_empty()) {
        return Ok(search_places(name, Some(&code), fetch)?.iter().map(PlaceChoice::to_wire).collect());
    }
    let Some((_, _, towns)) = COUNTRIES.iter().find(|(c, _, _)| *c == code) else {
        return Err(format!("there is no list of towns for {country}; search for the town by name"));
    };
    let mut out = Vec::new();
    let mut last_error = None;
    for town in *towns {
        match search_places(town, Some(&code), &fetch) {
            Ok(found) => {
                if let Some(best) = found.into_iter().find(|p| p.country_code.as_deref() == Some(code.as_str())) {
                    out.push(best.to_wire());
                }
            }
            Err(e) => last_error = Some(e),
        }
    }
    match (out.is_empty(), last_error) {
        (true, Some(e)) => Err(e),
        _ => Ok(out),
    }
}

// ---- Requests ----

pub fn forecast_url(place: &WeatherPlace, unit: TemperatureUnit) -> String {
    let unit = match unit {
        TemperatureUnit::Celsius => "celsius",
        TemperatureUnit::Fahrenheit => "fahrenheit",
    };
    format!(
        "https://api.open-meteo.com/v1/forecast?latitude={:.4}&longitude={:.4}\
         &current=temperature_2m,apparent_temperature,weather_code,is_day\
         &hourly=temperature_2m,weather_code,is_day\
         &daily=weather_code,temperature_2m_max,temperature_2m_min\
         &forecast_days={FORECAST_DAYS}&timezone=auto&temperature_unit={unit}",
        place.latitude, place.longitude
    )
}

/// Search by name; `country` is an ISO 3166-1 alpha-2 code to narrow the list.
pub fn geocode_url(name: &str, country: Option<&str>) -> String {
    let mut url = format!(
        "https://geocoding-api.open-meteo.com/v1/search?name={}&count=20&language=en&format=json",
        percent_encode(name.trim())
    );
    if let Some(cc) = country.filter(|c| c.len() == 2 && c.bytes().all(|b| b.is_ascii_alphabetic())) {
        url.push_str("&countryCode=");
        url.push_str(&cc.to_ascii_uppercase());
    }
    url
}

/// `text` as one part of a web address.
pub fn percent_encode(text: &str) -> String {
    let mut out = String::new();
    for b in text.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

// ---- Parsing ----

#[derive(Deserialize)]
struct RawForecast {
    current: RawCurrent,
    daily: RawDaily,
    #[serde(default)]
    hourly: RawHourly,
}

#[derive(Deserialize)]
struct RawCurrent {
    temperature_2m: Option<f64>,
    apparent_temperature: Option<f64>,
    weather_code: Option<u8>,
    is_day: Option<u8>,
}

#[derive(Deserialize)]
struct RawDaily {
    time: Vec<String>,
    weather_code: Vec<Option<u8>>,
    temperature_2m_max: Vec<Option<f64>>,
    temperature_2m_min: Vec<Option<f64>>,
}

/// The hours are extra: an answer without them is still a forecast.
#[derive(Default, Deserialize)]
#[serde(default)]
struct RawHourly {
    time: Vec<String>,
    temperature_2m: Vec<Option<f64>>,
    weather_code: Vec<Option<u8>>,
    is_day: Vec<Option<u8>>,
}

pub fn parse_forecast(json: &str) -> Result<Forecast, String> {
    let raw: RawForecast = serde_json::from_str(json).map_err(|e| format!("unexpected weather answer: {e}"))?;
    let temperature = raw.current.temperature_2m.ok_or("the weather answer has no temperature")?;
    let d = raw.daily;
    let days: Vec<ForecastDay> = d
        .time
        .iter()
        .enumerate()
        .filter_map(|(i, date)| {
            Some(ForecastDay {
                date: date.clone(),
                code: (*d.weather_code.get(i)?)?,
                high: (*d.temperature_2m_max.get(i)?)?,
                low: (*d.temperature_2m_min.get(i)?)?,
            })
        })
        .take(FORECAST_DAYS)
        .collect();
    if days.is_empty() {
        return Err("the weather answer has no forecast days".into());
    }
    let h = raw.hourly;
    let hours = h
        .time
        .iter()
        .enumerate()
        .filter_map(|(i, time)| {
            Some(ForecastHour {
                time: time.clone(),
                code: (*h.weather_code.get(i)?)?,
                temperature: (*h.temperature_2m.get(i)?)?,
                night: h.is_day.get(i) == Some(&Some(0)),
            })
        })
        .take(FORECAST_HOURS)
        .collect();
    Ok(Forecast {
        temperature,
        code: raw.current.weather_code.unwrap_or(3),
        night: raw.current.is_day == Some(0),
        feels_like: raw.current.apparent_temperature,
        days,
        hours,
    })
}

#[derive(Deserialize)]
struct RawPlaces {
    #[serde(default)]
    results: Vec<RawPlace>,
}

#[derive(Deserialize)]
struct RawPlace {
    name: String,
    latitude: f64,
    longitude: f64,
    country_code: Option<String>,
    country: Option<String>,
    admin1: Option<String>,
    population: Option<u64>,
}

/// The geocoding answer as a list, biggest towns first (the remote scrolls it).
pub fn parse_places(json: &str) -> Result<Vec<PlaceChoice>, String> {
    let raw: RawPlaces = serde_json::from_str(json).map_err(|e| format!("unexpected place answer: {e}"))?;
    let mut list: Vec<PlaceChoice> = raw
        .results
        .into_iter()
        .map(|p| {
            let mut label = p.name.clone();
            for part in [&p.admin1, &p.country].into_iter().flatten() {
                if !part.is_empty() && *part != p.name {
                    label.push_str(", ");
                    label.push_str(part);
                }
            }
            PlaceChoice {
                label,
                name: p.name,
                latitude: p.latitude,
                longitude: p.longitude,
                country_code: p.country_code,
                population: p.population,
                region: p.admin1,
                country: p.country,
            }
        })
        .collect();
    // Stable: equal populations keep the service's relevance order.
    list.sort_by_key(|p| std::cmp::Reverse(p.population.unwrap_or(0)));
    Ok(list)
}

// ---- Refresh rules ----

/// Should a request go out now?
pub fn is_due(cache: Option<&WeatherCache>, place: &WeatherPlace, unit: TemperatureUnit, now: u64) -> bool {
    let Some(cache) = cache else { return true };
    if cache.place != *place || cache.unit != unit {
        return true;
    }
    let since_attempt = now.saturating_sub(cache.last_attempt);
    let wait = if cache.forecast.is_some() { REFRESH_EVERY_SECS } else { RETRY_WITHOUT_DATA_SECS };
    since_attempt >= wait
}

/// The cache after a request: an answer replaces the forecast, a failure keeps the old one.
pub fn after_request(
    cache: Option<WeatherCache>,
    place: &WeatherPlace,
    unit: TemperatureUnit,
    now: u64,
    answer: Result<Forecast, String>,
) -> WeatherCache {
    let same = cache.filter(|c| c.place == *place && c.unit == unit);
    let (mut fetched_at, mut forecast) = same.map(|c| (c.fetched_at, c.forecast)).unwrap_or((None, None));
    if let Ok(f) = answer {
        fetched_at = Some(now);
        forecast = Some(f);
    }
    WeatherCache { schema: CACHE_SCHEMA, place: place.clone(), unit, last_attempt: now, fetched_at, forecast }
}

/// The cache as the UI shows it; `None` when there has never been an answer.
pub fn to_ui(cache: &WeatherCache, now: u64) -> Option<UiWeather> {
    let forecast = cache.forecast.as_ref()?;
    let fetched_at = cache.fetched_at.unwrap_or(0);
    let (kind, description) = describe(forecast.code);
    Some(UiWeather {
        place: short_place(&cache.place.name),
        unit: match cache.unit {
            TemperatureUnit::Celsius => "C",
            TemperatureUnit::Fahrenheit => "F",
        }
        .into(),
        now: UiNow {
            temperature: round(forecast.temperature),
            kind,
            description: description.into(),
            night: forecast.night,
            feels_like: forecast.feels_like.map(round),
        },
        days: forecast
            .days
            .iter()
            .map(|d| UiDay { date: d.date.clone(), kind: describe(d.code).0, high: round(d.high), low: round(d.low) })
            .collect(),
        hours: forecast
            .hours
            .iter()
            .map(|h| UiHour {
                time: h.time.clone(),
                kind: describe(h.code).0,
                temperature: round(h.temperature),
                night: h.night,
            })
            .collect(),
        fetched_at: iso_utc(fetched_at),
        stale: now.saturating_sub(fetched_at) > STALE_AFTER_SECS,
        attribution: ATTRIBUTION.into(),
    })
}

/// "Springfield, Illinois, United States" shows as "Springfield" on the card.
fn short_place(label: &str) -> String {
    label.split(',').next().unwrap_or(label).trim().to_string()
}

fn round(value: f64) -> i32 {
    value.round().clamp(i32::MIN as f64, i32::MAX as f64) as i32
}

/// Unix seconds as `YYYY-MM-DDTHH:MM:SSZ`.
pub fn iso_utc(secs: u64) -> String {
    let days = (secs / 86_400) as i64;
    let rest = secs % 86_400;
    // Howard Hinnant's civil_from_days.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z", rest / 3600, rest % 3600 / 60, rest % 60)
}

pub fn now_secs() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

// ---- With the config folder ----

pub fn load_cache(path: &Path) -> Option<WeatherCache> {
    read_json(path).ok().flatten()
}

/// Asks for a new forecast when one is due, writes `weather.json`, and returns
/// what the card shows. `Ok(None)`: no place is set or there is no answer yet.
/// `fetch` is [`http_get`] in the program and a fixture in tests.
pub fn refresh(
    paths: &ConfigPaths,
    now: u64,
    fetch: impl Fn(&str) -> Result<String, String>,
) -> Result<Option<UiWeather>, String> {
    let config = paths.load_config().map_err(|e| e.to_string())?;
    let Some(place) = config.weather else { return Ok(None) };
    let unit = config.temperature_unit;
    let file = paths.weather_file();
    let cache = load_cache(&file);
    let cache = if is_due(cache.as_ref(), &place, unit, now) {
        let answer = fetch(&forecast_url(&place, unit)).and_then(|body| parse_forecast(&body));
        let next = after_request(cache, &place, unit, now, answer);
        write_json(&file, &next).map_err(|e| e.to_string())?;
        next
    } else {
        match cache {
            Some(c) => c,
            None => return Ok(None),
        }
    };
    Ok(to_ui(&cache, now))
}

/// Looks a place up by name (launcherctl, the setup wizard's list).
pub fn search_places(
    name: &str,
    country: Option<&str>,
    fetch: impl Fn(&str) -> Result<String, String>,
) -> Result<Vec<PlaceChoice>, String> {
    if name.trim().chars().count() < 2 {
        return Err("type at least two letters of the place".into());
    }
    let found = parse_places(&fetch(&geocode_url(name, country))?)?;
    // "Columbus Ohio" or "Columbus, OH" finds nothing (the brother, 9 December
    // 2026): the town alone, preferring places whose state, region or country
    // starts with the rest.
    let Some((town, rest)) = split_town(name).filter(|_| found.is_empty()) else { return Ok(found) };
    let all = parse_places(&fetch(&geocode_url(town, country))?)?;
    let rest = rest.to_lowercase();
    let starts = |field: &Option<String>| field.as_deref().is_some_and(|f| f.to_lowercase().starts_with(&rest));
    let matching: Vec<PlaceChoice> = all.iter().filter(|p| starts(&p.region) || starts(&p.country)).cloned().collect();
    Ok(if matching.is_empty() { all } else { matching })
}

/// "Columbus, OH" → ("Columbus", "OH"); "Columbus Ohio" → ("Columbus", "Ohio");
/// one word: nothing to split.
fn split_town(name: &str) -> Option<(&str, &str)> {
    let name = name.trim();
    let (town, rest) = name.split_once(',').or_else(|| name.rsplit_once(' '))?;
    let (town, rest) = (town.trim(), rest.trim());
    (town.chars().count() >= 2 && !rest.is_empty()).then_some((town, rest))
}

/// One HTTPS GET with a short timeout, using the system's certificate store.
pub fn http_get(url: &str) -> Result<String, String> {
    http_get_within(url, 15).map_err(|e| format!("could not reach the weather service: {e}"))
}

/// One GET with a timeout in seconds (also the Jellyfin address check). The
/// error is the bare reason; callers put it in plain words.
pub fn http_get_within(url: &str, seconds: u64) -> Result<String, String> {
    http_get_as(url, seconds, "tenfoot-launcher")
}

/// Secure connections checked against the system's own certificates: Windows'
/// TLS there, rustls elsewhere.
pub fn tls() -> ureq::tls::TlsConfig {
    use ureq::tls::{RootCerts, TlsConfig, TlsProvider};
    #[cfg(windows)]
    let provider = TlsProvider::NativeTls;
    #[cfg(not(windows))]
    let provider = {
        // Refused when one is set already (the icons use the same, and say why
        // the deprecation does not matter here).
        #[allow(deprecated)]
        let _ = rustls::crypto::ring::default_provider().install_default();
        TlsProvider::Rustls
    };
    #[cfg(not(target_os = "android"))]
    let roots = RootCerts::PlatformVerifier;
    #[cfg(target_os = "android")]
    let roots: RootCerts =
        crate::android::certificates().iter().filter_map(|c| ureq::tls::Certificate::from_pem(c).ok()).into();
    TlsConfig::builder().provider(provider).root_certs(roots).build()
}

/// [`http_get_within`] with the client name the service asks for.
pub fn http_get_as(url: &str, seconds: u64, client: &str) -> Result<String, String> {
    use std::time::Duration;
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(seconds)))
        .tls_config(tls())
        .user_agent(client)
        .build()
        .into();
    let mut response = agent.get(url).call().map_err(|e| e.to_string())?;
    response.body_mut().read_to_string().map_err(|e| format!("the answer could not be read: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    const FORECAST: &str = r#"{
        "latitude": 52.52, "longitude": 13.42, "timezone": "Europe/Berlin",
        "current_units": {"temperature_2m": "°C", "weather_code": "wmo code"},
        "current": {"time": "2026-12-06T17:15", "interval": 900, "temperature_2m": 3.6, "weather_code": 61, "is_day": 0},
        "daily": {
            "time": ["2026-12-06", "2026-12-07", "2026-12-08", "2026-12-09", "2026-12-10"],
            "weather_code": [61, 3, 0, 71, 95],
            "temperature_2m_max": [5.4, 4.0, 2.5, -0.5, 7.0],
            "temperature_2m_min": [1.1, 0.2, -2.6, -4.0, 3.0]
        }
    }"#;

    const PLACES: &str = r#"{"results": [
        {"id": 1, "name": "Springfield", "latitude": 37.2, "longitude": -93.3, "country_code": "US",
         "country": "United States", "admin1": "Missouri", "population": 169176},
        {"id": 2, "name": "Springfield", "latitude": 39.8, "longitude": -89.6, "country_code": "US",
         "country": "United States", "admin1": "Illinois", "population": 114394},
        {"id": 3, "name": "Springfield", "latitude": 42.1, "longitude": -72.6, "country_code": "US",
         "country": "United States", "admin1": "Massachusetts", "population": 155929},
        {"id": 4, "name": "Berlin", "latitude": 52.5, "longitude": 13.4, "country": "Germany", "admin1": "Berlin"}
    ], "generationtime_ms": 0.5}"#;

    fn berlin() -> WeatherPlace {
        WeatherPlace { name: "Berlin, Germany".into(), latitude: 52.52, longitude: 13.41 }
    }

    #[test]
    fn a_night_sky_is_told_apart() {
        assert!(parse_forecast(FORECAST).unwrap().night);
        assert!(!parse_forecast(&FORECAST.replace("\"is_day\": 0", "\"is_day\": 1")).unwrap().night);
        let unknown = FORECAST.replace(", \"is_day\": 0", "");
        assert!(!parse_forecast(&unknown).unwrap().night, "no answer is day, as before");
    }

    /// The brother typed "Columbus Ohio" and found nothing: the town alone is
    /// searched, the places in Ohio kept; an unknown rest keeps them all.
    #[test]
    fn a_town_with_its_state_is_found() {
        const COLUMBUS: &str = r#"{"results": [
            {"id": 1, "name": "Columbus", "latitude": 39.9, "longitude": -83.0, "country_code": "US",
             "country": "United States", "admin1": "Ohio"},
            {"id": 2, "name": "Columbus", "latitude": 32.4, "longitude": -84.9, "country_code": "US",
             "country": "United States", "admin1": "Georgia"}
        ]}"#;
        let fetch =
            |url: &str| Ok(if url.contains("name=Columbus&") { COLUMBUS.to_string() } else { "{}".to_string() });
        let regions = |name: &str| -> Vec<String> {
            search_places(name, None, fetch).unwrap().into_iter().filter_map(|p| p.region).collect()
        };
        assert_eq!(regions("Columbus Ohio"), ["Ohio"]);
        assert_eq!(regions("Columbus, ohio"), ["Ohio"]);
        assert_eq!(regions("Columbus OH"), ["Ohio"], "OH starts Ohio");
        assert_eq!(regions("Columbus Nowhere"), ["Ohio", "Georgia"], "all of them");
        assert!(search_places("Nowhere", None, fetch).unwrap().is_empty(), "one word: no second try");
        assert_eq!(split_town("  New York  City "), Some(("New York", "City")));
    }

    #[test]
    fn forecast_is_parsed() {
        let f = parse_forecast(FORECAST).unwrap();
        assert_eq!(f.temperature, 3.6);
        assert_eq!(f.code, 61);
        assert_eq!(f.days.len(), 5);
        assert_eq!(f.days[3], ForecastDay { date: "2026-12-09".into(), code: 71, high: -0.5, low: -4.0 });
    }

    #[test]
    fn hours_and_feels_like_are_read_and_may_be_missing() {
        let old = parse_forecast(FORECAST).unwrap();
        assert_eq!((old.feels_like, old.hours.len()), (None, 0), "an answer without them");
        let json =
            FORECAST.replace("\"interval\": 900,", "\"interval\": 900, \"apparent_temperature\": -0.6,").replacen(
                "\"daily\": {",
                r#""hourly": {"time": ["2026-12-06T00:00", "2026-12-06T01:00", "2026-12-06T02:00"],
                "temperature_2m": [2.4, null, 1.6], "weather_code": [0, 1, 61], "is_day": [0, 0, 1]}, "daily": {"#,
                1,
            );
        let f = parse_forecast(&json).unwrap();
        assert_eq!(f.feels_like, Some(-0.6));
        let hours: Vec<_> = f.hours.iter().map(|h| (h.time.as_str(), h.temperature, h.night)).collect();
        assert_eq!(hours, [("2026-12-06T00:00", 2.4, true), ("2026-12-06T02:00", 1.6, false)], "a gap is left out");
        let cache = after_request(None, &berlin(), TemperatureUnit::Celsius, 10, Ok(f));
        let ui = to_ui(&cache, 10).unwrap();
        assert_eq!((ui.now.feels_like, ui.hours[1].kind, ui.hours[1].temperature), (Some(-1), WeatherKind::Rain, 2));
        // What an earlier version kept or sends still reads.
        let kept = serde_json::to_string(&old).unwrap();
        assert!(!kept.contains("hours") && !kept.contains("feelsLike"), "{kept}");
        assert_eq!(serde_json::from_str::<Forecast>(&kept).unwrap(), old);
    }

    #[test]
    fn forecast_skips_days_with_missing_values_and_rejects_garbage() {
        let json = FORECAST.replace("[5.4, 4.0", "[null, 4.0");
        let f = parse_forecast(&json).unwrap();
        assert_eq!(f.days.len(), 4);
        assert_eq!(f.days[0].date, "2026-12-07");
        assert!(parse_forecast("{}").is_err());
        assert!(parse_forecast("<html>").is_err());
        let empty = r#"{"current":{"temperature_2m":1,"weather_code":0},
            "daily":{"time":[],"weather_code":[],"temperature_2m_max":[],"temperature_2m_min":[]}}"#;
        assert!(parse_forecast(empty).is_err());
    }

    #[test]
    fn ui_shape_matches_types_ts() {
        let cache = after_request(None, &berlin(), TemperatureUnit::Celsius, 1_796_000_000, parse_forecast(FORECAST));
        let ui = to_ui(&cache, 1_796_000_000 + 60).unwrap();
        let json = serde_json::to_value(&ui).unwrap();
        assert_eq!(json["place"], "Berlin");
        assert_eq!(json["unit"], "C");
        assert_eq!(json["now"]["temperature"], 4);
        assert_eq!(json["now"]["kind"], "rain");
        assert_eq!(json["now"]["description"], "Light rain");
        assert_eq!(json["days"][2]["low"], -3);
        assert_eq!(json["days"][4]["kind"], "storm");
        assert_eq!(json["days"][0]["kind"], "rain");
        assert_eq!(json["stale"], false);
        assert_eq!(json["attribution"], ATTRIBUTION);
        assert_eq!(json["fetchedAt"], "2026-11-30T00:53:20Z");
        let keys: Vec<&String> = json.as_object().unwrap().keys().collect();
        assert_eq!(keys.len(), 7, "{keys:?}");
    }

    #[test]
    fn rate_limit_and_offline_keeps_last_answer() {
        let place = berlin();
        let unit = TemperatureUnit::Celsius;
        let t0 = 1_800_000_000;
        assert!(is_due(None, &place, unit, t0));
        let cache = after_request(None, &place, unit, t0, parse_forecast(FORECAST));
        assert!(!is_due(Some(&cache), &place, unit, t0 + REFRESH_EVERY_SECS - 1));
        assert!(is_due(Some(&cache), &place, unit, t0 + REFRESH_EVERY_SECS));
        // A new place or unit asks at once.
        assert!(is_due(Some(&cache), &place, TemperatureUnit::Fahrenheit, t0 + 1));
        // Offline: the old answer stays, marked as old once it is over an hour old.
        let t1 = t0 + STALE_AFTER_SECS + 1;
        let offline = after_request(Some(cache), &place, unit, t1, Err("offline".into()));
        assert_eq!(offline.fetched_at, Some(t0));
        assert!(!is_due(Some(&offline), &place, unit, t1 + 60));
        let ui = to_ui(&offline, t1).unwrap();
        assert!(ui.stale);
        assert_eq!(ui.days.len(), 5);
    }

    #[test]
    fn without_any_answer_retries_sooner() {
        let place = berlin();
        let unit = TemperatureUnit::Celsius;
        let failed = after_request(None, &place, unit, 100, Err("offline".into()));
        assert!(to_ui(&failed, 100).is_none());
        assert!(!is_due(Some(&failed), &place, unit, 100 + RETRY_WITHOUT_DATA_SECS - 1));
        assert!(is_due(Some(&failed), &place, unit, 100 + RETRY_WITHOUT_DATA_SECS));
    }

    #[test]
    fn places_biggest_first_with_labels() {
        let list = parse_places(PLACES).unwrap();
        let labels: Vec<&str> = list.iter().map(|p| p.label.as_str()).collect();
        assert_eq!(
            labels,
            [
                "Springfield, Missouri, United States",
                "Springfield, Massachusetts, United States",
                "Springfield, Illinois, United States",
                "Berlin, Germany",
            ]
        );
        assert_eq!(list[0].to_place().latitude, 37.2);
        assert!(parse_places(r#"{"generationtime_ms":0.1}"#).unwrap().is_empty());
        let wire = list[0].to_wire();
        assert_eq!((wire.region.as_str(), wire.country.as_str()), ("Missouri", "United States"));
        assert_eq!(place_from_wire(&wire).name, "Springfield, Missouri, United States");
    }

    #[test]
    fn towns_of_a_country_without_typing() {
        assert!(countries().iter().any(|c| c.code == "US" && c.name == "United States"));
        let asked = std::cell::RefCell::new(Vec::new());
        let fake = |url: &str| {
            asked.borrow_mut().push(url.to_string());
            Ok(PLACES.to_string())
        };
        let towns = places_in_country("us", None, fake).unwrap();
        let us_towns = COUNTRIES.iter().find(|c| c.0 == "US").unwrap().2.len();
        assert_eq!(asked.borrow().len(), us_towns);
        assert!(asked.borrow().iter().all(|u| u.contains("countryCode=US")));
        // The fixture answers Springfield for every town: the biggest US one each time.
        assert_eq!(towns.len(), us_towns);
        assert_eq!(towns[0].region, "Missouri");
        assert!(places_in_country("XX", None, |_: &str| Ok(PLACES.to_string())).is_err());
        let named = places_in_country("DE", Some("Berlin"), |_: &str| Ok(PLACES.to_string())).unwrap();
        assert_eq!(named.len(), 4);
        assert!(places_in_country("US", None, |_: &str| Err("offline".to_string())).is_err());
    }

    #[test]
    fn urls() {
        let url = forecast_url(&berlin(), TemperatureUnit::Fahrenheit);
        assert!(url.starts_with("https://api.open-meteo.com/v1/forecast?latitude=52.5200&longitude=13.4100"));
        assert!(url.contains("forecast_days=5") && url.contains("temperature_unit=fahrenheit"));
        assert!(url.contains("current=temperature_2m,apparent_temperature,weather_code"), "{url}");
        assert!(url.contains("&hourly=temperature_2m,weather_code,is_day"), "{url}");
        assert_eq!(
            geocode_url("São Paulo & co", Some("br")),
            "https://geocoding-api.open-meteo.com/v1/search?name=S%C3%A3o%20Paulo%20%26%20co&count=20&language=en&format=json&countryCode=BR"
        );
        assert!(!geocode_url("x", Some("../")).contains("countryCode"));
    }

    #[test]
    fn refresh_with_a_fake_network() {
        let dir = std::env::temp_dir().join(format!("tvl-weather-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let paths = ConfigPaths::new(&dir);
        // No place set: nothing to show, nothing fetched.
        assert_eq!(refresh(&paths, 1_000, |_| panic!("no request without a place")).unwrap(), None);
        let config = crate::config::Config {
            weather: Some(berlin()),
            temperature_unit: TemperatureUnit::Celsius,
            ..Default::default()
        };
        paths.save_config(&config).unwrap();
        let ui = refresh(&paths, 1_000, |_| Ok(FORECAST.into())).unwrap().unwrap();
        assert_eq!(ui.now.temperature, 4);
        // Within 30 minutes the cache answers.
        let again = refresh(&paths, 1_100, |_| panic!("rate limit broken")).unwrap().unwrap();
        assert_eq!(again, ui);
        // Offline later: the cached answer comes back, old.
        let later = 1_000 + STALE_AFTER_SECS + 5;
        let old = refresh(&paths, later, |_| Err("offline".into())).unwrap().unwrap();
        assert!(old.stale && old.days.len() == 5);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn every_code_has_words() {
        for code in 0..=99u8 {
            assert!(!describe(code).1.is_empty());
        }
        assert_eq!(iso_utc(0), "1970-01-01T00:00:00Z");
        assert_eq!(iso_utc(951_782_400), "2000-02-29T00:00:00Z");
    }

    #[test]
    #[ignore = "uses the network"]
    fn live_request() {
        let places = search_places("Berlin", Some("DE"), http_get).unwrap();
        let body = http_get(&forecast_url(&places[0].to_place(), TemperatureUnit::Celsius)).unwrap();
        println!("{:?}\n{:?}", places[0], parse_forecast(&body).unwrap());
    }
}
