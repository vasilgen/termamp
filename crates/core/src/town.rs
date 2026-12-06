//! Town names for coordinates, from OpenStreetMap's Nominatim
//! (<https://nominatim.org>; data © OpenStreetMap contributors, ODbL).
//!
//! Its usage policy asks for at most one request a second and for answers to be kept:
//! the app asks once per place, no faster than that, and keeps what it learns.
//!
//! [`find`] asks; the rest builds the request and reads the answer.

use std::time::Duration;

use anyhow::{Context, Result};
use serde::Deserialize;

use crate::http;

pub const REVERSE_URL: &str = "https://nominatim.openstreetmap.org/reverse";

/// Query parameters for [`REVERSE_URL`]: the town (zoom 10 is about a city), its
/// name in English.
pub fn reverse_params(latitude: f64, longitude: f64) -> Vec<(&'static str, String)> {
    vec![
        ("lat", format!("{latitude:.4}")),
        ("lon", format!("{longitude:.4}")),
        ("format", "jsonv2".into()),
        ("zoom", "10".into()),
        ("layer", "address".into()),
        ("accept-language", "en".into()),
    ]
}

#[derive(Deserialize)]
struct Reply {
    #[serde(default)]
    address: Option<Address>,
}

#[derive(Deserialize, Default)]
struct Address {
    city: Option<String>,
    town: Option<String>,
    village: Option<String>,
    municipality: Option<String>,
    hamlet: Option<String>,
}

/// The town, or None for a place without one (the open sea, say).
pub fn parse_reverse(json: &str) -> Result<Option<String>> {
    let reply: Reply = serde_json::from_str(json).context("unexpected reply from OpenStreetMap")?;
    let address = reply.address.unwrap_or_default();
    Ok([address.city, address.town, address.village, address.municipality, address.hamlet]
        .into_iter()
        .flatten()
        .map(|name| name.trim().to_string())
        .find(|name| !name.is_empty()))
}

/// The town at a place. None if there's none.
pub fn find(latitude: f64, longitude: f64) -> Result<Option<String>> {
    let agent = http::agent(Duration::from_secs(10));
    let json = http::get_text(&agent, REVERSE_URL, &reverse_params(latitude, longitude))
        .context("could not reach openstreetmap.org")?;
    parse_reverse(&json)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_town() {
        let munich = r#"{"place_id":1,"lat":"48.13","lon":"11.57","name":"Munich",
            "address":{"city":"Munich","state":"Bavaria","country":"Germany","country_code":"de"}}"#;
        assert_eq!(parse_reverse(munich).unwrap().as_deref(), Some("Munich"));
        let village = r#"{"address":{"village":"Hallstatt","county":"Gmunden","country_code":"at"}}"#;
        assert_eq!(parse_reverse(village).unwrap().as_deref(), Some("Hallstatt"));
        assert_eq!(parse_reverse(r#"{"error":"Unable to geocode"}"#).unwrap(), None, "the open sea");
        assert!(parse_reverse("<html>").is_err());
    }
}
