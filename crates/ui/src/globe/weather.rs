//! The weather's picture under the globe: in braille dots, like the globe, two rows tall
//! and five columns wide. It moves a little when a station starts (the rain falls, the
//! sun's rays turn), then rests.

use std::time::{Duration, Instant};

/// How many times a picture goes through its frames before it rests.
const LOOPS: usize = 3;

/// The picture on screen: the station and the weather it's for, and when it began to
/// move. It moves again for another station, or when the weather changes: the temperature,
/// the words, or day to night.
#[derive(Debug)]
pub struct Showing {
    /// The station's ID; None for your city, before anything plays.
    pub station: Option<String>,
    /// The temperature and the words: `6° cloudy`.
    pub text: String,
    pub code: u8,
    pub day: bool,
    pub since: Instant,
}

impl Showing {
    /// The picture now.
    pub fn picture(&self) -> Option<Picture> {
        picture(self.code, self.day, self.since.elapsed())
    }
}

/// A picture, as it is at one moment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Picture {
    pub rows: [&'static str; 2],
    /// The sun, the moon and lightning are brighter than the rest.
    pub bright: bool,
}

type Frames = &'static [[&'static str; 2]];

const SUN: Frames = &[["⠐⣠⣭⣄⠂", "⠠⠙⣛⠋⠄"], ["⡀⣠⣶⣄⢀", "⠁⠙⠿⠋⠈"]];
/// With a star that twinkles.
const MOON: Frames =
    &[["⢠⣾⠁  ", "⠈⠻⠷⠖ "], ["⢠⣾⠁  ", "⠈⠻⠷⠖ "], ["⢠⣾⠁ ⠄", "⠈⠻⠷⠖ "], ["⢠⣾⠁⠠⡦", "⠈⠻⠷⠖ "], ["⢠⣾⠁ ⠄", "⠈⠻⠷⠖ "]];
/// The sun behind a cloud, and the moon.
const PARTLY: Frames = &[["⢀⠔⠢⣺⠷", "⠣⠤⠤⠤⠃"]];
const PARTLY_NIGHT: Frames = &[["⢀⠔⠢⣺⠥", "⠣⠤⠤⠤⠃"]];
const CLOUD: Frames = &[["⢀⠔⠒⠤⡀", "⠣⠤⠤⠤⠜"], [" ⡠⠒⠢⡄", "⠘⠤⠤⠤⠜"]];
const FOG: Frames = &[["⠐⠒⠒⠂⠒", "⢉⣈⣉⢉⣁"], ["⠒⠒⠒⠐⠂", "⣉⣁⡉⣉⣉"], ["⠒⠒⠂⠒⠐", "⣈⣉⢈⣉⣉"]];
const RAIN: Frames = &[["⣠⣶⣷⣦⣄", "⠔ ⡠ ⠔"], ["⣠⣶⣷⣦⣄", "⡠ ⠊ ⡠"], ["⣠⣶⣷⣦⣄", "⠊ ⠔ ⠊"]];
const SNOW: Frames = &[["⣠⣶⣷⣦⣄", "⠂ ⠄ ⠂"], ["⣠⣶⣷⣦⣄", "⠄ ⡀ ⠄"], ["⣠⣶⣷⣦⣄", "⡀ ⠂ ⡀"]];
/// Rain, with two flashes; it rests on the second.
const LIGHTNING: [&str; 2] = ["⣠⣶⣷⣦⣄", " ⢐⠯  "];
const STORM: Frames = &[RAIN[0], RAIN[1], RAIN[2], RAIN[0], RAIN[1], LIGHTNING, RAIN[0], LIGHTNING];

/// The picture for a WMO weather code, by `day` or by night, `clock` into its movement:
/// a few times round its frames, then at rest on the last. None for a code there's none
/// for.
fn picture(code: u8, day: bool, clock: Duration) -> Option<Picture> {
    // The frames, and how long each shows, in milliseconds.
    let (frames, each) = match code {
        0 | 1 if day => (SUN, 800),
        0 | 1 => (MOON, 500),
        2 if day => (PARTLY, 1000),
        2 => (PARTLY_NIGHT, 1000),
        3 => (CLOUD, 1000),
        45 | 48 => (FOG, 600),
        51..=67 | 80..=82 => (RAIN, 250),
        71..=77 | 85 | 86 => (SNOW, 400),
        95..=99 => (STORM, 250),
        _ => return None,
    };
    let frame = (clock.as_millis() / each) as usize;
    let rows = frames[frame.min(LOOPS * frames.len() - 1) % frames.len()];
    Some(Picture { rows, bright: code <= 1 || rows == LIGHTNING })
}

#[cfg(test)]
mod tests {
    use unicode_width::UnicodeWidthStr;

    use super::*;

    #[test]
    fn every_picture_is_as_wide_and_they_move() {
        let at = |code, day, millis| picture(code, day, Duration::from_millis(millis));
        for code in [0, 2, 3, 45, 61, 73, 95] {
            for millis in (0..6000).step_by(250) {
                for day in [true, false] {
                    let rows = at(code, day, millis).unwrap().rows;
                    assert!(rows.iter().all(|row| row.width() == 5), "{code}: {rows:?}");
                }
            }
        }
        assert_ne!(at(0, true, 0), at(0, false, 0), "the sun, the moon");
        assert_ne!(at(2, true, 0), at(2, false, 0), "behind a cloud too");
        assert_ne!(at(61, true, 0), at(61, true, 250), "the rain falls");
        assert_eq!(at(61, true, 0), at(61, true, 750), "and round again");
        assert!(!at(95, true, 0).unwrap().bright && at(95, true, 1250).unwrap().bright, "lightning");
        assert_ne!(at(61, true, 1750), at(61, true, 2000), "still falling");
        assert_eq!(at(61, true, 2000), at(61, true, 60_000), "then at rest");
        assert!(at(95, true, 60_000).unwrap().bright, "a storm rests on its lightning");
        assert_eq!(at(42, true, 0), None);
    }
}
