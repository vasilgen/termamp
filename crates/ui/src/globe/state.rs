//! The globe's state: where it faces and where it's turning, and the weather's picture
//! under it. And [`Spot`]: where the station playing is (or your city), with the time,
//! the weather and the sun there, which the globe's components and the player's get.
//! At night there, stars by the globe, and now and then one twinkles ([`Twinkle`]).
//! Where pictures can be shown, the globe in pixels ([`Painted`]).

use std::time::{Duration, Instant};

use termamp_app::config::Clock;
use termamp_core::index::Location;
use termamp_core::weather::clock;

use super::sphere::{Sphere, paint};
use super::weather::Showing;
use super::{Turn, View, is_day, subsolar};
use crate::pixels::{self, picture};
use crate::state::State;

/// How often a star twinkles, and for how long, in milliseconds: brighter for a moment,
/// brightest, then brighter again, at the end of each round.
const TWINKLE_EVERY: u128 = 9000;
const TWINKLE_FOR: u128 = 1500;
const TWINKLE_RISE: u128 = 400;

/// The star twinkling: `star`, a number the sky picks one of its stars by, and how
/// bright it is, 1 or 2.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Twinkle {
    pub star: u64,
    pub level: u8,
}

#[derive(Default)]
pub struct Globe {
    /// Where it faces and where it's turning, once it has been on screen.
    pub turn: Option<Turn>,
    /// The weather's picture under it.
    pub weather: Option<Showing>,
    /// The globe in pixels, as last painted (where pictures can be shown).
    pub painted: Option<Painted>,
}

/// The globe in pixels: what it shows, and the picture, ready for the screen.
pub struct Painted {
    pub shows: Sphere,
    pub picture: pixels::Picture,
}

/// Where the station playing is, or before anything plays your city; the time and the
/// weather there; and the dots the globe shows.
pub struct Spot {
    /// What the caption calls it: its town or region, and its country's code (`Munich`
    /// and `DE`); without a town or region, its country (`UK`) and no code. None before
    /// anything plays, if your city isn't known.
    pub place: Option<(Option<String>, String)>,
    /// The time there (`12:01`) and the weather (`1° cloudy`). They come together: the
    /// weather knows the time zone. None with the weather off, or until it comes.
    pub time: Option<String>,
    pub weather: Option<String>,
    /// The weather is on its way: `…` meanwhile.
    pub waiting: bool,
    /// The station playing and your city on the globe, as longitude and latitude.
    pub station: Option<(f64, f64)>,
    pub home: Option<(f64, f64)>,
    /// Where the sun is overhead: day and night.
    pub sun: (f64, f64),
    /// Night there: stars by the globe.
    pub night: bool,
}

impl State {
    /// Where the station playing is, exactly or roughly.
    pub fn playing_location(&self) -> Option<Location> {
        let station = self.player.station()?;
        match &self.index {
            Some(index) => index.location(station),
            None => station.coordinates().map(|(latitude, longitude)| Location { latitude, longitude, exact: true }),
        }
    }

    /// What to call where the station playing is: its town, when its coordinates are
    /// known and the town has been found; otherwise its region, if the directory has one.
    pub fn playing_place_name(&self) -> Option<String> {
        let now = self.player.now.as_ref()?;
        let town = self.playing_location().and_then(|place| self.places.town_at(place));
        town.or_else(|| now.station.region().map(str::to_string))
    }

    /// Where the caption's weather is: the station playing, or before anything plays your
    /// city. Its latitude and longitude.
    fn spot_location(&self) -> Option<(f64, f64)> {
        match &self.player.now {
            Some(_) => self.playing_location().map(|place| (place.latitude, place.longitude)),
            None => self.places.home.as_ref().map(|home| (home.latitude, home.longitude)),
        }
    }

    /// Where the station playing is, with the time and the weather there.
    pub fn spot(&self) -> Spot {
        let place = match &self.player.now {
            Some(now) => {
                let (code, country) = (now.station.countrycode.trim().to_uppercase(), now.station.short_country_name());
                Some(match self.playing_place_name() {
                    None if !country.is_empty() => (Some(country.to_string()), String::new()),
                    name => (name, code),
                })
            }
            None => {
                self.places.home.as_ref().map(|home| (Some(home.name.clone()), home.country_code.trim().to_uppercase()))
            }
        };
        let mut spot = Spot {
            place,
            time: None,
            weather: None,
            waiting: false,
            station: self.playing_location().map(|place| (place.longitude, place.latitude)),
            home: self.places.home.as_ref().map(|home| (home.longitude, home.latitude)),
            sun: subsolar(self.now_unix),
            night: self.night(),
        };
        if self.config.weather
            && let Some((latitude, longitude)) = self.spot_location()
        {
            match self.places.weather_at(latitude, longitude) {
                Some(found) => {
                    spot.time = Some(clock(self.now_unix, found.utc_offset, self.config.clock == Clock::H12));
                    spot.weather = Some(found.short(self.units()));
                }
                None => spot.waiting = !self.places.weather_failed(latitude, longitude),
            }
        }
        spot
    }

    /// Night where the station is (or your city, before anything plays), by where the sun
    /// is now: the stars come out at sunset itself.
    pub fn night(&self) -> bool {
        self.spot_location().is_some_and(|(latitude, longitude)| !is_day(subsolar(self.now_unix), longitude, latitude))
    }

    /// The star twinkling now, if one is: one now and then, slowly. None by day, and
    /// with motion off (the stars stay, still).
    pub fn twinkle(&self) -> Option<Twinkle> {
        if self.look.still || !self.night() {
            return None;
        }
        let elapsed = self.clock.elapsed().as_millis();
        let into = (elapsed % TWINKLE_EVERY).checked_sub(TWINKLE_EVERY - TWINKLE_FOR)?;
        let level = if (TWINKLE_RISE..TWINKLE_FOR - TWINKLE_RISE).contains(&into) { 2 } else { 1 };
        Some(Twinkle { star: (elapsed / TWINKLE_EVERY) as u64, level })
    }

    /// Where the globe turns to: the station playing, or you; not straight down at a pole.
    pub fn globe_target(&self) -> View {
        let station = self.playing_location().map(|place| (place.longitude, place.latitude));
        let home = self.places.home.as_ref().map(|home| (home.longitude, home.latitude));
        let (longitude, latitude) = station.or(home).unwrap_or((15.0, 30.0));
        View { longitude, latitude: latitude.clamp(-55.0, 55.0) }
    }

    /// Where the globe faces now, turning or not.
    pub fn globe_view(&self, now: Instant) -> View {
        self.globe.turn.map_or_else(|| self.globe_target(), |turn| turn.at(now))
    }

    /// Where pictures can be shown, the globe in pixels the size it was last drawn,
    /// painted again only when what it shows changes (it turns, the sun moves on a
    /// minute, a popup fades it, the station, your city or the theme change, or the
    /// window's size). A terminal that can't take it after all gets the globe in dots.
    pub(crate) fn paint_globe(&mut self, now: Instant) {
        let Some(pixels) = &self.pixels else { return };
        let map = self.hits.map;
        let shows = Sphere {
            cells: (map.width, map.height),
            aspect: self.cell_aspect,
            view: self.globe_view(now),
            minute: self.now_unix.div_euclid(60),
            station: self.playing_location().map(|place| (place.longitude, place.latitude)),
            home: self.places.home.as_ref().map(|home| (home.longitude, home.latitude)),
            theme: self.look.theme.name.clone(),
            faded: self.pictures_faded(),
        };
        if self.globe.painted.as_ref().is_some_and(|painted| painted.shows == shows) {
            return;
        }
        let t = self.look.theme.behind(shows.faded);
        match picture(pixels, paint(&shows, &t), shows.cells, &t) {
            Some(picture) => self.globe.painted = Some(Painted { shows, picture }),
            None => (self.pixels, self.globe.painted) = (None, None),
        }
    }

    /// Each tick, while the globe is on screen (nothing moves while it's hidden): it
    /// turns to face the station, and the weather's picture moves again when the
    /// station, the weather or day and night change there. With motion off, the globe
    /// jumps and the picture rests, even if they were moving when it was turned off.
    pub(crate) fn move_globe(&mut self, now: Instant) {
        if self.hits.map.is_empty() {
            return;
        }
        let (target, still) = (self.globe_target(), self.look.still);
        match &mut self.globe.turn {
            Some(turn) if turn.target() == target && !(still && turn.is_turning(now)) => {}
            Some(turn) if !still => turn.turn_to(target, now),
            _ => self.globe.turn = Some(Turn::facing(target, now)),
        }
        self.paint_globe(now);
        let found = self.spot_location().filter(|_| self.config.weather).and_then(|(latitude, longitude)| {
            let found = self.places.weather_at(latitude, longitude)?;
            Some((found.code, found.short(self.units()), is_day(subsolar(self.now_unix), longitude, latitude)))
        });
        let Some((code, text, day)) = found else {
            self.globe.weather = None; // on its way, or off
            return;
        };
        let station = self.player.station().map(|station| station.stationuuid.clone());
        let same = |shown: &Showing| shown.station == station && shown.text == text && shown.day == day;
        // At rest is as if it began a minute ago: a picture moves for a few seconds.
        let began = if still { now.checked_sub(Duration::from_secs(60)).unwrap_or(now) } else { now };
        match &mut self.globe.weather {
            Some(shown) if same(shown) => shown.since = shown.since.min(began),
            _ => self.globe.weather = Some(Showing { station, text, code, day, since: began }),
        }
    }
}
