//! Weather and local time, from Open-Meteo (<https://open-meteo.com>): free, no key,
//! data under CC BY 4.0.
//!
//! One request gives both the current weather and the place's offset from UTC
//! (`timezone=auto`), so the app needs no time-zone database for the station's clock.
//! Cities become coordinates through Open-Meteo's geocoding.
//!
//! [`fetch`] and [`geocode`] ask; the rest builds the requests and reads the answers.

use std::time::Duration;

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use crate::http;

pub const FORECAST_URL: &str = "https://api.open-meteo.com/v1/forecast";
pub const GEOCODING_URL: &str = "https://geocoding-api.open-meteo.com/v1/search";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Units {
    #[default]
    Celsius,
    Fahrenheit,
}

impl Units {
    pub fn label(self) -> &'static str {
        match self {
            Units::Celsius => "°C",
            Units::Fahrenheit => "°F",
        }
    }

    pub fn next(self) -> Self {
        match self {
            Units::Celsius => Units::Fahrenheit,
            Units::Fahrenheit => Units::Celsius,
        }
    }
}

/// The weather somewhere, right now.
#[derive(Debug, Clone, PartialEq)]
pub struct Weather {
    /// In °C.
    pub temperature: f64,
    /// WMO weather code (see [`Weather::describe`]).
    pub code: u8,
    /// The place's offset from UTC in seconds, for its local time.
    pub utc_offset: i32,
}

impl Weather {
    /// A few words: "clear", "light rain", "thunderstorm".
    pub fn describe(&self) -> &'static str {
        match self.code {
            0 => "clear",
            1 => "mostly clear",
            2 => "partly cloudy",
            3 => "cloudy",
            45 | 48 => "fog",
            51 | 53 | 55 => "drizzle",
            56 | 57 => "freezing drizzle",
            61 => "light rain",
            63 => "rain",
            65 => "heavy rain",
            66 | 67 => "freezing rain",
            71 => "light snow",
            73 => "snow",
            75 => "heavy snow",
            77 => "snow grains",
            80 | 81 => "showers",
            82 => "heavy showers",
            85 | 86 => "snow showers",
            95 => "thunderstorm",
            96 | 99 => "thunderstorm, hail",
            _ => "",
        }
    }

    /// `"6° cloudy"`, `"−3° snow"` (with a real minus sign).
    pub fn short(&self, units: Units) -> String {
        let temperature = match units {
            Units::Celsius => self.temperature,
            Units::Fahrenheit => self.temperature * 1.8 + 32.0,
        };
        // Round half away from zero; -0.4 is "0°", never "−0°".
        let degrees = temperature.round() as i64;
        let sign = if degrees < 0 { "−" } else { "" };
        let text = format!("{sign}{}° {}", degrees.abs(), self.describe());
        text.trim_end().to_string()
    }
}

/// A place found by name.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Place {
    pub name: String,
    pub country: String,
    /// `"BG"`. Empty in a cache from before it was kept.
    #[serde(default)]
    pub country_code: String,
    pub latitude: f64,
    pub longitude: f64,
}

/// Query parameters for [`FORECAST_URL`].
pub fn forecast_params(latitude: f64, longitude: f64) -> Vec<(&'static str, String)> {
    vec![
        ("latitude", format!("{latitude:.3}")),
        ("longitude", format!("{longitude:.3}")),
        ("current", "temperature_2m,weather_code".to_string()),
        ("timezone", "auto".to_string()),
    ]
}

/// Query parameters for [`GEOCODING_URL`]: the best match only.
pub fn geocoding_params(name: &str) -> Vec<(&'static str, String)> {
    vec![("name", name.trim().to_string()), ("count", "1".into()), ("language", "en".into()), ("format", "json".into())]
}

#[derive(Deserialize)]
struct ForecastReply {
    utc_offset_seconds: i32,
    current: Current,
}

#[derive(Deserialize)]
struct Current {
    temperature_2m: f64,
    weather_code: u8,
}

pub fn parse_forecast(json: &str) -> Result<Weather> {
    let reply: ForecastReply = serde_json::from_str(json).context("unexpected weather reply")?;
    Ok(Weather {
        temperature: reply.current.temperature_2m,
        code: reply.current.weather_code,
        utc_offset: reply.utc_offset_seconds,
    })
}

#[derive(Deserialize)]
struct GeocodingReply {
    /// Missing when nothing matched.
    #[serde(default)]
    results: Vec<GeocodingResult>,
}

#[derive(Deserialize)]
struct GeocodingResult {
    name: String,
    #[serde(default)]
    country: String,
    #[serde(default)]
    country_code: String,
    latitude: f64,
    longitude: f64,
}

/// The best match, or None if the name matched nothing.
pub fn parse_geocoding(json: &str) -> Result<Option<Place>> {
    let reply: GeocodingReply = serde_json::from_str(json).context("unexpected geocoding reply")?;
    Ok(reply.results.into_iter().next().map(|r| Place {
        name: r.name,
        country: r.country,
        country_code: r.country_code,
        latitude: r.latitude,
        longitude: r.longitude,
    }))
}

/// The time at a place `utc_offset` seconds from UTC, `unix` seconds after 1970:
/// `"21:32"`, or `"9:32 pm"` with `twelve_hour`.
pub fn clock(unix: i64, utc_offset: i32, twelve_hour: bool) -> String {
    let minutes = (unix + i64::from(utc_offset)).div_euclid(60).rem_euclid(24 * 60);
    let (hour, minute) = (minutes / 60, minutes % 60);
    if twelve_hour {
        let suffix = if hour < 12 { "am" } else { "pm" };
        let hour = if hour % 12 == 0 { 12 } else { hour % 12 };
        format!("{hour}:{minute:02} {suffix}")
    } else {
        format!("{hour:02}:{minute:02}")
    }
}

/// The weather now at a place.
pub fn fetch(latitude: f64, longitude: f64) -> Result<Weather> {
    parse_forecast(&get(FORECAST_URL, &forecast_params(latitude, longitude))?)
}

/// Where a city is. None if Open-Meteo doesn't know the name.
pub fn geocode(name: &str) -> Result<Option<Place>> {
    parse_geocoding(&get(GEOCODING_URL, &geocoding_params(name))?)
}

fn get(url: &str, params: &[(&str, String)]) -> Result<String> {
    let agent = http::agent(Duration::from_secs(10));
    http::get_text(&agent, url, params).context("could not reach open-meteo.com")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_weather() {
        let json = r#"{"latitude":52.5,"longitude":13.4,"utc_offset_seconds":3600,"timezone":"Europe/Berlin",
            "current":{"time":"2026-12-04T08:15","interval":900,"temperature_2m":-0.4,"weather_code":51}}"#;
        let weather = parse_forecast(json).unwrap();
        assert_eq!(weather.utc_offset, 3600);
        assert_eq!(weather.short(Units::Celsius), "0° drizzle", "no minus zero");
        assert_eq!(weather.short(Units::Fahrenheit), "31° drizzle");
        assert_eq!(Weather { temperature: -2.6, ..weather.clone() }.short(Units::Celsius), "−3° drizzle");
        assert!(parse_forecast("{}").is_err());
    }

    #[test]
    fn reads_places() {
        let json = r#"{"results":[{"id":1,"name":"Berlin","latitude":52.52,"longitude":13.41,"country":"Germany","country_code":"DE"}]}"#;
        let berlin = parse_geocoding(json).unwrap().unwrap();
        assert_eq!((berlin.name.as_str(), berlin.country_code.as_str()), ("Berlin", "DE"));
        assert_eq!(parse_geocoding(r#"{"generationtime_ms":0.05}"#).unwrap(), None, "nothing found");
    }

    #[test]
    fn tells_the_time_anywhere() {
        let noon_utc = 1_764_849_600; // 2025-12-04 12:00 UTC
        assert_eq!(clock(noon_utc, 0, false), "12:00");
        assert_eq!(clock(noon_utc, 9 * 3600, false), "21:00");
        assert_eq!(clock(noon_utc, -5 * 3600 - 1800, false), "06:30");
        assert_eq!(clock(noon_utc, 9 * 3600, true), "9:00 pm");
        assert_eq!(clock(noon_utc - 12 * 3600, 0, true), "12:00 am");
    }
}
