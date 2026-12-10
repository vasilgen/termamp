//! `config.toml`: settings you write by hand. The app reads it at start and never
//! changes it (what the app changes itself is in `settings.json`, see [`crate::files`]).
//! A commented example is written on first run.

use std::path::Path;

use serde::Deserialize;
use termamp_core::weather::Units;

pub const EXAMPLE: &str = r#"# termamp: settings you change by hand. Read when the app starts.

# Your city, for its weather under the map before anything plays. Left out, the
# app uses the city in your time zone's name (Europe/Sofia gives Sofia).
# city = "Sofia"

# "celsius" or "fahrenheit", until you press w in the app: it remembers your choice.
# units = "celsius"

# "24h" or "12h"
# clock = "24h"

# false: no weather or town names anywhere, and no requests to open-meteo.com
# or openstreetmap.org.
# weather = true

# true: play the station you played last as soon as termamp starts.
# autoplay = false
"#;

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    pub city: Option<String>,
    pub units: Units,
    pub clock: Clock,
    pub weather: bool,
    /// Play the station played last when the app starts.
    pub autoplay: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self { city: None, units: Units::Celsius, clock: Clock::H24, weather: true, autoplay: false }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
pub enum Clock {
    #[default]
    #[serde(rename = "24h")]
    H24,
    #[serde(rename = "12h")]
    H12,
}

/// Reads the config, writing the example if there's none. A mistake in the file means
/// the defaults, and a message saying what's wrong.
pub fn load(path: &Path) -> (Config, Option<String>) {
    match std::fs::read_to_string(path) {
        Ok(text) => match toml::from_str(&text) {
            Ok(config) => (config, None),
            Err(error) => {
                let reason = error.message().to_string();
                (Config::default(), Some(format!("{} has a mistake ({reason}); using the defaults.", path.display())))
            }
        },
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            if let Some(folder) = path.parent() {
                let _ = std::fs::create_dir_all(folder);
            }
            let _ = std::fs::write(path, EXAMPLE);
            (Config::default(), None)
        }
        Err(error) => (Config::default(), Some(format!("Couldn't read {}: {error}", path.display()))),
    }
}

/// The city in a time zone's name: `"Europe/Sofia"` → `"Sofia"`,
/// `"America/Argentina/Buenos_Aires"` → `"Buenos Aires"`. None for `"UTC"` and the like.
pub fn timezone_city(name: &str) -> Option<String> {
    let (area, city) = name.rsplit_once('/')?;
    if area.starts_with("Etc") || area.is_empty() {
        return None;
    }
    Some(city.replace('_', " "))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_example_is_the_defaults() {
        assert_eq!(toml::from_str::<Config>(EXAMPLE).unwrap(), Config::default());
        let config: Config = toml::from_str("city = \"Lyon\"\nunits = \"fahrenheit\"\nclock = \"12h\"").unwrap();
        assert_eq!((config.city.as_deref(), config.units, config.clock), (Some("Lyon"), Units::Fahrenheit, Clock::H12));
        assert!(toml::from_str::<Config>("citty = \"Lyon\"").is_err(), "typos are caught");
    }

    #[test]
    fn finds_the_city_in_a_time_zone() {
        assert_eq!(timezone_city("Europe/Sofia").as_deref(), Some("Sofia"));
        assert_eq!(timezone_city("America/Argentina/Buenos_Aires").as_deref(), Some("Buenos Aires"));
        assert_eq!(timezone_city("UTC"), None);
        assert_eq!(timezone_city("Etc/GMT+3"), None);
    }
}
