//! The globe by the player, which turns to each new station. Here its geometry: where
//! places are on it, turning, and where it's day or night. Its state (where it faces,
//! and where the station is) is in [`state`], its box in [`view`], and the weather's
//! pictures in [`weather`].

pub(crate) mod sphere;
pub(crate) mod state;
pub(crate) mod view;
pub(crate) mod weather;

use std::sync::LazyLock;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

/// How long the globe takes to turn to a new station.
const TURN: Duration = Duration::from_millis(1200);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MapStyle {
    /// There used to be a flat map too: settings that chose it get the globe.
    #[default]
    #[serde(alias = "flat")]
    Globe,
    Off,
}

impl MapStyle {
    pub fn next(self) -> Self {
        match self {
            Self::Globe => Self::Off,
            Self::Off => Self::Globe,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Globe => "on",
            Self::Off => "off",
        }
    }
}

/// Where the globe faces: the point in the middle of it, in degrees.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct View {
    pub longitude: f64,
    pub latitude: f64,
}

/// The globe turning from one view to another.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Turn {
    from: View,
    to: View,
    since: Instant,
}

impl Turn {
    /// Facing `view`, still.
    pub fn facing(view: View, now: Instant) -> Self {
        Self { from: view, to: view, since: now.checked_sub(TURN).unwrap_or(now) }
    }

    /// Where it's turning to.
    pub fn target(&self) -> View {
        self.to
    }

    /// Starts turning to `view` from wherever it faces now.
    pub fn turn_to(&mut self, view: View, now: Instant) {
        *self = Self { from: self.at(now), to: view, since: now };
    }

    pub fn is_turning(&self, now: Instant) -> bool {
        now.duration_since(self.since) < TURN
    }

    /// Where it faces at `now`: eased in and out, the short way round.
    pub fn at(&self, now: Instant) -> View {
        let progress = (now.duration_since(self.since).as_secs_f64() / TURN.as_secs_f64()).min(1.0);
        let eased = progress * progress * (3.0 - 2.0 * progress);
        let east = (self.to.longitude - self.from.longitude + 540.0).rem_euclid(360.0) - 180.0;
        View {
            longitude: (self.from.longitude + east * eased + 540.0).rem_euclid(360.0) - 180.0,
            latitude: self.from.latitude + (self.to.latitude - self.from.latitude) * eased,
        }
    }
}

/// The coastline points (longitude, latitude), from `assets/coastline.txt`: they run on
/// from one coast to the next.
pub fn coastline() -> &'static [(f64, f64)] {
    static POINTS: LazyLock<Vec<(f64, f64)>> = LazyLock::new(|| {
        let text = include_str!("../../assets/coastline.txt");
        let point = |line: &str| {
            let (longitude, latitude) = line.split_once(' ')?;
            Some((longitude.parse().ok()?, latitude.parse().ok()?))
        };
        text.lines().filter(|line| !line.starts_with('#')).filter_map(point).collect()
    });
    &POINTS
}

/// Where a place shows on a globe facing `view`, with the globe's radius 1 and north
/// up (an orthographic projection). None if it's on the far side.
pub fn project(view: View, longitude: f64, latitude: f64) -> Option<(f64, f64)> {
    let (lat, lat0) = (latitude.to_radians(), view.latitude.to_radians());
    let east = (longitude - view.longitude).to_radians();
    let facing = lat0.sin() * lat.sin() + lat0.cos() * lat.cos() * east.cos();
    if facing < 0.0 {
        return None;
    }
    let x = lat.cos() * east.sin();
    let y = lat0.cos() * lat.sin() - lat0.sin() * lat.cos() * east.cos();
    Some((x, y))
}

/// Where the sun is overhead `unix` seconds after 1970: (longitude, latitude) in
/// degrees. The usual low-precision formulas, good to a fraction of a degree, which
/// is plenty for shading the night side.
pub fn subsolar(unix: i64) -> (f64, f64) {
    let days = (unix as f64 - 946_728_000.0) / 86_400.0; // since 2000-01-01 12:00 UTC
    let mean_longitude = 280.460 + 0.985_647_4 * days;
    let anomaly = (357.528 + 0.985_600_3 * days).to_radians();
    let ecliptic = (mean_longitude + 1.915 * anomaly.sin() + 0.020 * (2.0 * anomaly).sin()).to_radians();
    let tilt = (23.439 - 0.000_000_4 * days).to_radians();
    let declination = (tilt.sin() * ecliptic.sin()).asin().to_degrees();
    let right_ascension = (tilt.cos() * ecliptic.sin()).atan2(ecliptic.cos()).to_degrees();
    let sidereal = 280.460_618_37 + 360.985_647_366_29 * days;
    ((right_ascension - sidereal + 540.0).rem_euclid(360.0) - 180.0, declination)
}

/// True where the sun is up, with the sun overhead at `sun` (from [`subsolar`]).
pub fn is_day(sun: (f64, f64), longitude: f64, latitude: f64) -> bool {
    let (lat, sun_lat) = (latitude.to_radians(), sun.1.to_radians());
    lat.sin() * sun_lat.sin() + lat.cos() * sun_lat.cos() * (longitude - sun.0).to_radians().cos() > 0.0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: (f64, f64), b: (f64, f64)) -> bool {
        (a.0 - b.0).abs() < 1e-9 && (a.1 - b.1).abs() < 1e-9
    }

    #[test]
    fn settings_that_chose_the_flat_map_get_the_globe() {
        assert_eq!(serde_json::from_str::<MapStyle>("\"flat\"").unwrap(), MapStyle::Globe);
        assert_eq!(serde_json::to_string(&MapStyle::Globe).unwrap(), "\"globe\"");
        assert_eq!(MapStyle::Globe.next().next(), MapStyle::Globe, "on and off");
    }

    #[test]
    fn reads_the_coastlines() {
        let points = coastline();
        assert_eq!(points.len(), 5125);
        assert_eq!(points[0], (-163.7128, -78.5956));
        assert!(points.iter().all(|(lon, lat)| lon.abs() <= 180.0 && lat.abs() <= 90.0));
    }

    #[test]
    fn projects_the_near_side_only() {
        let tokyo = View { longitude: 139.7, latitude: 35.7 };
        assert!(near(project(tokyo, 139.7, 35.7).unwrap(), (0.0, 0.0)), "the middle");
        assert_eq!(project(tokyo, 139.7 - 180.0, -35.7), None, "the other side of the world");
        let (x, _) = project(View { longitude: 0.0, latitude: 0.0 }, 90.0, 0.0).unwrap();
        assert!((x - 1.0).abs() < 1e-9, "90° east is the right edge");
        let (_, y) = project(View { longitude: 0.0, latitude: 0.0 }, 0.0, 90.0).unwrap();
        assert!((y - 1.0).abs() < 1e-9, "north is up");
    }

    #[test]
    fn knows_where_the_sun_is() {
        let june = subsolar(1_750_507_200); // 2025-06-21 12:00 UTC
        assert!((june.1 - 23.44).abs() < 0.2 && june.0.abs() < 2.0, "{june:?}");
        let december = subsolar(1_766_318_400); // 2025-12-21 12:00 UTC
        assert!((december.1 + 23.44).abs() < 0.2 && december.0.abs() < 2.0, "{december:?}");
        let midnight = subsolar(1_766_318_400 - 12 * 3600);
        assert!(midnight.0.abs() > 178.0, "over the Pacific at midnight UTC: {midnight:?}");
        assert!(is_day(june, 0.0, 51.5) && !is_day(june, 180.0, 0.0));
        assert!(is_day(june, 100.0, 80.0), "the midnight sun");
    }

    #[test]
    fn turns_smoothly_the_short_way() {
        let start = Instant::now();
        let mut turn = Turn::facing(View { longitude: 170.0, latitude: 0.0 }, start);
        assert!(!turn.is_turning(start));
        turn.turn_to(View { longitude: -170.0, latitude: 40.0 }, start);
        let halfway = turn.at(start + TURN / 2);
        assert!((halfway.longitude.abs() - 180.0).abs() < 1e-6, "across the date line, not round the world");
        assert!((halfway.latitude - 20.0).abs() < 1e-6);
        assert!(turn.is_turning(start + TURN / 2) && !turn.is_turning(start + TURN));
        assert_eq!(turn.at(start + TURN * 2), View { longitude: -170.0, latitude: 40.0 });
    }
}
