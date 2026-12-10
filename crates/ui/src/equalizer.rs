//! The equalizer's motion: bars jump up with the music and fall back slowly, leaving a
//! faint afterglow where they were, and small marks remember recent peaks for a moment.
//! The levels come from
//! [`termamp_audio::spectrum`]; this part only animates them.

use serde::{Deserialize, Serialize};

/// How far a bar falls per second, as a share of its full height.
const FALL: f32 = 1.6;
/// How long a peak mark stays put before it starts to fall, in seconds.
const PEAK_HOLD: f32 = 0.6;
const PEAK_FALL: f32 = 0.5;
/// How quickly the afterglow above a falling bar fades, in seconds: after this long a
/// bit over a third of it is left, and it's gone in about half a second.
const GLOW_FADE: f32 = 0.15;

/// Where the equalizer shows. `e` cycles through them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Style {
    /// Thin bars, side by side.
    #[default]
    #[serde(alias = "big")] // wide bars, which are gone: settings with them still load
    Bar,
    /// Bars two columns wide, in lit segments, like a hi-fi's level meter.
    Led,
    Off,
}

impl Style {
    pub fn next(self) -> Self {
        match self {
            Self::Bar => Self::Led,
            Self::Led => Self::Off,
            Self::Off => Self::Bar,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Bar => "thin",
            Self::Led => "led",
            Self::Off => "off",
        }
    }
}

/// One bar, each part from 0 (the bottom) to 1 (the top).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Bar {
    pub level: f32,
    /// The top of the afterglow above the bar: where it was a moment ago, fading.
    pub glow: f32,
    pub peak: f32,
}

#[derive(Debug, Default)]
pub struct Meter {
    levels: Vec<f32>,
    glows: Vec<f32>,
    peaks: Vec<f32>,
    /// Seconds each peak mark stays before falling.
    hold: Vec<f32>,
}

impl Meter {
    /// Moves the bars towards new levels (0 to 1). `None`: no sound, so they fall.
    /// `dt` is the seconds since the last call.
    pub fn feed(&mut self, input: Option<&[f32]>, dt: f32) {
        if let Some(input) = input
            && input.len() != self.levels.len()
        {
            // A different number of bars: start again.
            self.levels = vec![0.0; input.len()];
            self.glows = vec![0.0; input.len()];
            self.peaks = vec![0.0; input.len()];
            self.hold = vec![0.0; input.len()];
        }
        for i in 0..self.levels.len() {
            let target = input.map_or(0.0, |input| input[i]);
            let level = &mut self.levels[i];
            *level = if target >= *level { target } else { (*level - FALL * dt).max(target) };
            let glow = &mut self.glows[i];
            *glow = if *level >= *glow { *level } else { *level + (*glow - *level) * (-dt / GLOW_FADE).exp() };
            if *level >= self.peaks[i] {
                self.peaks[i] = *level;
                self.hold[i] = PEAK_HOLD;
            } else if self.hold[i] > 0.0 {
                self.hold[i] -= dt;
            } else {
                self.peaks[i] = (self.peaks[i] - PEAK_FALL * dt).max(*level);
            }
        }
    }

    /// True once everything has fallen to the bottom.
    pub fn is_still(&self) -> bool {
        self.peaks.iter().chain(&self.glows).all(|&top| top <= 0.001)
    }

    /// `count` bars: if the meter has a different number (it's about to change), they
    /// come back empty.
    pub fn bars(&self, count: usize) -> Vec<Bar> {
        if self.levels.len() != count {
            return vec![Bar::default(); count];
        }
        (0..count).map(|i| Bar { level: self.levels[i], glow: self.glows[i], peak: self.peaks[i] }).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bars_jump_up_and_fall_slowly() {
        let mut meter = Meter::default();
        meter.feed(Some(&[1.0, 0.5]), 0.03);
        let bar = |level| Bar { level, glow: level, peak: level };
        assert_eq!(meter.bars(2), [bar(1.0), bar(0.5)], "straight up");
        meter.feed(Some(&[0.0, 0.0]), 0.1);
        let bars = meter.bars(2);
        assert!((bars[0].level - 0.84).abs() < 1e-4, "falls 16% in 0.1 s: {bars:?}");
        assert_eq!(bars[0].peak, 1.0, "the peak mark stays for a moment");
        assert!(bars[0].glow > 0.9 && bars[0].glow < 1.0, "an afterglow where it was: {bars:?}");
        for _ in 0..20 {
            meter.feed(Some(&[0.5, 0.0]), 0.05);
        }
        let bars = meter.bars(2);
        assert!(bars[0].glow - bars[0].level < 0.001, "the afterglow fades once the bar stops: {bars:?}");

        for _ in 0..100 {
            meter.feed(None, 0.05); // stopped
        }
        assert!(meter.is_still());
        assert_eq!(meter.bars(3), [Bar::default(); 3], "asked for a different count");
    }

    #[test]
    fn styles_cycle() {
        assert_eq!(Style::Bar.next().next().next(), Style::Bar);
        assert_eq!(serde_json::to_string(&Style::Led).unwrap(), "\"led\"");
        assert_eq!(serde_json::from_str::<Style>("\"big\"").unwrap(), Style::Bar, "a style that's gone");
    }
}
