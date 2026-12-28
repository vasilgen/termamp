//! Where you are and where the station playing is: the weather there and the town's
//! name. This decides what to fetch and when, and keeps the answers; [`crate::jobs`]
//! fetches them.

use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

use termamp_core::index::Location;
use termamp_core::weather::{Place, Weather};

use crate::config::Config;
use crate::files::Towns;
use crate::jobs::Job;

/// Weather stays fresh this long. After a failure (offline?), try again sooner.
pub const WEATHER_FOR: Duration = Duration::from_secs(15 * 60);
pub const WEATHER_RETRY: Duration = Duration::from_secs(2 * 60);
/// OpenStreetMap asks for no more than one request a second.
const TOWN_EVERY: Duration = Duration::from_millis(1100);

/// Weather is fetched and kept per 0.1° square of the map, about 11 km.
pub type WeatherKey = (i32, i32);

pub fn weather_key(latitude: f64, longitude: f64) -> WeatherKey {
    ((latitude * 10.0).round() as i32, (longitude * 10.0).round() as i32)
}

/// Towns are looked up and kept per 0.01° square, about a kilometre.
pub type TownKey = (i32, i32);

pub fn town_key(latitude: f64, longitude: f64) -> TownKey {
    ((latitude * 100.0).round() as i32, (longitude * 100.0).round() as i32)
}

/// What's known about the weather in one square.
#[derive(Debug, Default)]
struct WeatherEntry {
    /// The latest weather. Kept when a refresh fails: a bit old beats nothing.
    weather: Option<Weather>,
    fetched: Option<Instant>,
    pending: bool,
    failed: bool,
}

#[derive(Debug, Default)]
pub struct Places {
    /// False: no weather or towns at all, and no requests (`weather = false`).
    pub enabled: bool,
    /// Where you are, once found.
    pub home: Option<Place>,
    /// The city to look for, and whether you named it (rather than the time zone).
    home_query: Option<(String, bool)>,
    home_retry: Option<Instant>,
    weather: HashMap<WeatherKey, WeatherEntry>,
    /// Towns known so far (some come with the app, the ones found are kept on disk), the
    /// ones being looked up, the ones that couldn't be (and when), and when the last
    /// request went out.
    pub towns: Towns,
    towns_pending: HashSet<TownKey>,
    towns_failed: HashMap<TownKey, Instant>,
    town_asked: Option<Instant>,
}

impl Places {
    /// Your city is the one in the config, or else the city in the time zone's name.
    /// Towns found before go in [`Places::towns`].
    pub fn new(config: &Config, timezone_city: Option<String>) -> Self {
        let named = config.city.as_ref().map(|city| city.trim().to_string()).filter(|city| !city.is_empty());
        let home_query = match named {
            Some(city) => Some((city, true)),
            None => timezone_city.map(|city| (city, false)),
        };
        Self { enabled: config.weather, home_query, ..Self::default() }
    }

    /// Finding your city, at the start.
    pub fn locate(&self) -> Option<Job> {
        let (city, _) = self.home_query.as_ref().filter(|_| self.enabled)?;
        Some(Job::Locate(city.clone()))
    }

    /// What to fetch now: your city again after a failure, the weather for you and for
    /// the station playing (at `station`), and the station's town.
    pub fn due(&mut self, now: Instant, station: Option<Location>) -> Vec<Job> {
        let mut jobs = Vec::new();
        if !self.enabled {
            return jobs;
        }
        if self.home_retry.is_some_and(|at| now >= at) {
            self.home_retry = None;
            jobs.extend(self.home_query.as_ref().map(|(city, _)| Job::Locate(city.clone())));
        }
        let wanted = self.home.iter().map(|home| (home.latitude, home.longitude));
        let wanted: Vec<(f64, f64)> = wanted.chain(station.map(|at| (at.latitude, at.longitude))).collect();
        for (latitude, longitude) in wanted {
            let key = weather_key(latitude, longitude);
            let entry = self.weather.entry(key).or_default();
            let fresh_for = if entry.failed { WEATHER_RETRY } else { WEATHER_FOR };
            if !entry.pending && entry.fetched.is_none_or(|at| now.duration_since(at) >= fresh_for) {
                entry.pending = true;
                jobs.push(Job::FetchWeather { key, latitude, longitude });
            }
        }
        jobs.extend(self.town_due(now, station));
        jobs
    }

    /// The town of the station, when its coordinates are known and it hasn't been looked
    /// up: no more than one request a second, as OpenStreetMap asks, so skipping quickly
    /// through stations doesn't flood it.
    fn town_due(&mut self, now: Instant, station: Option<Location>) -> Option<Job> {
        if self.town_asked.is_some_and(|at| now.duration_since(at) < TOWN_EVERY) {
            return None;
        }
        let place = station.filter(|place| place.exact)?;
        let key = town_key(place.latitude, place.longitude);
        let failed = self.towns_failed.get(&key).is_some_and(|at| now.duration_since(*at) < WEATHER_RETRY);
        if self.towns.contains_key(&key) || self.towns_pending.contains(&key) || failed {
            return None;
        }
        self.towns_pending.insert(key);
        self.town_asked = Some(now);
        Some(Job::FindTown { key, latitude: place.latitude, longitude: place.longitude })
    }

    /// Where your city is, or why it couldn't be found. Returns something to tell you.
    pub fn on_located(&mut self, result: Result<Option<Place>, String>, now: Instant) -> Option<String> {
        match result {
            Ok(Some(place)) => self.home = Some(place),
            Ok(None) => {
                if let Some((city, true)) = self.home_query.take() {
                    return Some(format!("Couldn't find “{city}” for the weather. Check the city in config.toml."));
                }
            }
            Err(_) => self.home_retry = Some(now + WEATHER_RETRY), // offline: try again later
        }
        None
    }

    pub fn on_weather(&mut self, key: WeatherKey, result: Result<Weather, String>, now: Instant) {
        let entry = self.weather.entry(key).or_default();
        entry.pending = false;
        entry.fetched = Some(now);
        entry.failed = result.is_err();
        if let Ok(weather) = result {
            entry.weather = Some(weather);
        }
    }

    /// The town at a place, or why it couldn't be found. True when there's something
    /// new to keep.
    pub fn on_town(&mut self, key: TownKey, result: Result<Option<String>, String>, now: Instant) -> bool {
        self.towns_pending.remove(&key);
        match result {
            Ok(town) => {
                self.towns_failed.remove(&key);
                self.towns.insert(key, town);
                true
            }
            Err(_) => {
                self.towns_failed.insert(key, now);
                false
            }
        }
    }

    pub fn weather_at(&self, latitude: f64, longitude: f64) -> Option<&Weather> {
        self.weather.get(&weather_key(latitude, longitude))?.weather.as_ref()
    }

    /// True if the weather for this place couldn't be fetched and none is known.
    pub fn weather_failed(&self, latitude: f64, longitude: f64) -> bool {
        self.weather.get(&weather_key(latitude, longitude)).is_some_and(|entry| entry.failed && entry.weather.is_none())
    }

    /// The town at a place, if it's exactly known and the town has been found. Its short
    /// name: `Westminster`, not `City of Westminster`. None with `weather = false`.
    pub fn town_at(&self, place: Location) -> Option<String> {
        let place = Some(place).filter(|place| place.exact && self.enabled)?;
        let town = self.towns.get(&town_key(place.latitude, place.longitude))?.as_deref()?;
        Some(town.strip_prefix("City of ").unwrap_or(town).to_string())
    }
}
