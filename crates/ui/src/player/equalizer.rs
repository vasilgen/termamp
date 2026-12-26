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

/// How the equalizer looks. `e` goes through them.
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
            // A different number of bars: those there were, over the new width.
            let count = input.len();
            for values in [&mut self.levels, &mut self.glows, &mut self.peaks, &mut self.hold] {
                *values = (0..count).map(|i| stretched(values, i, count)).collect();
            }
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

    /// `count` bars. If the meter has a different number (the window's size just changed),
    /// they're those it has, stretched over the new width.
    pub fn bars(&self, count: usize) -> Vec<Bar> {
        let at = |values: &[f32], i| stretched(values, i, count);
        (0..count)
            .map(|i| Bar { level: at(&self.levels, i), glow: at(&self.glows, i), peak: at(&self.peaks, i) })
            .collect()
    }
}

/// Value `i` of `count`, from as many `values` as there are: the one as far along. 0 if
/// there are none.
fn stretched(values: &[f32], i: usize, count: usize) -> f32 {
    values.get(i * values.len() / count).copied().unwrap_or_default()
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
    }

    #[test]
    fn bars_stretch_over_another_width() {
        let mut meter = Meter::default();
        assert_eq!(meter.bars(3), [Bar::default(); 3], "nothing played yet");
        meter.feed(Some(&[1.0, 0.5]), 0.03);
        let levels = |meter: &Meter, count| meter.bars(count).iter().map(|bar| bar.level).collect::<Vec<_>>();
        assert_eq!(levels(&meter, 4), [1.0, 1.0, 0.5, 0.5], "a wider window");
        assert_eq!(levels(&meter, 1), [1.0], "a narrower one");
        // The next levels are as many: the marks stay, and the bars fall from where they were.
        meter.feed(Some(&[0.0; 4]), 0.1);
        let bars = meter.bars(4);
        assert!((bars[1].level - 0.84).abs() < 1e-4 && bars[1].peak == 1.0 && bars[3].peak == 0.5, "{bars:?}");
    }

    #[test]
    fn styles_cycle() {
        assert_eq!(Style::Bar.next().next().next(), Style::Bar);
        assert_eq!(serde_json::to_string(&Style::Led).unwrap(), "\"led\"");
        assert_eq!(serde_json::from_str::<Style>("\"big\"").unwrap(), Style::Bar, "a style that's gone");
    }
}
