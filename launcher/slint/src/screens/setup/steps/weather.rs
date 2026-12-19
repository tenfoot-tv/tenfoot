//! Step 4: the weather place, picked from lists (country, then town). No
//! typing: the daemon fetches the towns of a country (setup/steps/Weather.tsx).

use launcher_core::protocol::{Country, Place, SetupRequest};
use serde_json::Value;

use super::{GOOD, Show, Step, WARNING, line};
use crate::SetupChoice;
use crate::screens::setup::progress::Progress;
use crate::screens::setup::wiz::{Wiz, model, parse, strings};

/// "Try again" after the list of countries did not load.
const RETRY: &str = "weather-retry";

fn place_id(p: &Place) -> String {
    format!("place-{}-{}", p.name, p.region)
}

#[derive(Default)]
pub struct Weather {
    countries: Option<Vec<Country>>,
    country: Option<Country>,
    places: Option<Vec<Place>>,
    error: Option<String>,
}

impl Step for Weather {
    fn start(&mut self, w: &mut Wiz) {
        w.request(SetupRequest::WeatherCountries);
    }

    fn select(&mut self, w: &mut Wiz, item: &str) {
        if item == RETRY {
            self.error = None;
            w.request(SetupRequest::WeatherCountries);
        } else if item == "weather-countries" {
            self.country = None;
        } else if let Some(code) = item.strip_prefix("country-") {
            if let Some(c) = self.countries.iter().flatten().find(|c| c.code == code).cloned() {
                self.places = None;
                w.request(SetupRequest::WeatherPlaces { country: c.code.clone(), name: None });
                self.country = Some(c);
            }
        } else if item.starts_with("place-")
            && let Some(place) = self.places.iter().flatten().find(|p| place_id(p) == item).cloned()
        {
            w.request(SetupRequest::SetWeatherPlace { place: place.clone() });
            w.update(|p| p.weather = Some(place));
            self.country = None;
        }
    }

    fn reply(&mut self, w: &mut Wiz, request: &SetupRequest, result: Result<Value, String>) {
        match request {
            SetupRequest::WeatherCountries => match parse::<Vec<Country>>(result) {
                Ok(list) => {
                    if let Some(first) = list.first() {
                        w.soft_focus(&format!("country-{}", first.code));
                    }
                    self.countries = Some(list);
                }
                Err(_) => {
                    self.error = Some(
                        "The list of countries did not load. Check the internet connection, then choose Try again."
                            .into(),
                    )
                }
            },
            SetupRequest::WeatherPlaces { country, .. } => {
                if self.country.as_ref().is_none_or(|c| &c.code != country) {
                    return;
                }
                match parse::<Vec<Place>>(result) {
                    Ok(list) => {
                        if let Some(first) = list.first() {
                            w.soft_focus(&place_id(first));
                        }
                        self.places = Some(list);
                    }
                    Err(_) => {
                        self.error = Some("The list of towns did not load. Check the internet connection.".into())
                    }
                }
            }
            _ => {}
        }
    }

    // Back from the town list goes to the country list.
    fn back(&mut self, _w: &mut Wiz) -> bool {
        self.country.take().is_some()
    }

    fn can_next(&self, p: &Progress) -> bool {
        p.weather.is_some() && self.country.is_none()
    }

    fn show(&self, s: &Show) {
        s.state.set_intro(strings(&["Choose the town nearest to you. The home screen shows its weather.".into()]));
        let chosen = s.progress.weather.as_ref();
        let mut lines = Vec::new();
        if let (Some(c), None) = (chosen, &self.country) {
            lines.push(line(format!("Weather for {}, {}.", c.name, c.region), GOOD));
        }
        if let Some(e) = &self.error {
            lines.push(line(e.clone(), WARNING));
        }
        s.state.set_lines(model(lines));
        match &self.country {
            None => {
                let heading = if chosen.is_some() { "Choose a different country" } else { "Choose your country" };
                s.state.set_heading(heading.into());
                if self.countries.is_none() && self.error.is_none() {
                    s.state.set_text("Loading…".into());
                }
                let choices = self
                    .countries
                    .iter()
                    .flatten()
                    .map(|c| SetupChoice {
                        id: format!("country-{}", c.code).into(),
                        name: c.name.clone().into(),
                        preview: -1,
                        ..SetupChoice::default()
                    })
                    .collect();
                s.state.set_choices(model(choices));
                // The countries did not come: ask again.
                if self.countries.is_none() && self.error.is_some() {
                    s.state.set_extra_id(RETRY.into());
                    s.state.set_extra_text("Try again".into());
                }
            }
            Some(country) => {
                s.state.set_heading(format!("Choose your town in {}", country.name).into());
                if self.places.is_none() && self.error.is_none() {
                    s.state.set_text("Loading towns…".into());
                }
                let choices = self
                    .places
                    .iter()
                    .flatten()
                    .map(|p| SetupChoice {
                        id: place_id(p).into(),
                        name: p.name.clone().into(),
                        detail: p.region.clone().into(),
                        pressed: chosen.is_some_and(|c| c.name == p.name && c.region == p.region),
                        preview: -1,
                        ..SetupChoice::default()
                    })
                    .collect();
                s.state.set_choices(model(choices));
                s.state.set_extra_id("weather-countries".into());
                s.state.set_extra_text("Back to countries".into());
            }
        }
    }
}
