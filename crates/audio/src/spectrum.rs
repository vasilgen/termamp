//! What the equalizer shows: a copy of the audio as it reaches the speakers, and an
//! FFT that turns the latest slice of it into bars.
//!
//! The copy is taken where the speakers pull the audio, not where it's decoded: the
//! engine decodes up to 3 s ahead, and bars that ran 3 s early would look wrong.
//!
//! - [`Tapped`] wraps a source and copies each frame (mixed down to mono) into a [`Tap`].
//! - [`Tap`] is a small lock-free ring buffer, so the audio thread never waits.
//! - [`Analyzer`] reads the latest [`WINDOW`] samples and returns band levels from 0 to 1.

use std::sync::Arc;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::time::Duration;

use rodio::{ChannelCount, Sample, SampleRate, Source};
use rustfft::num_complex::Complex;
use rustfft::{Fft, FftPlanner};

/// Samples kept, mono. A power of two, comfortably more than [`WINDOW`].
const RING: usize = 4096;
/// Samples per FFT: about 46 ms at 44.1 kHz.
pub const WINDOW: usize = 2048;
/// The bars cover this range, spaced like a piano: each bar is the same musical interval.
const LOWEST_HZ: f32 = 40.0;
const HIGHEST_HZ: f32 = 16_000.0;
/// Music is louder in the bass than in the treble. Tilting the bars up by this much per
/// octave (around 1 kHz) makes them look even, like most players' visualizers.
const TILT_DB_PER_OCTAVE: f32 = 3.0;
/// Levels in dB (relative to a full-scale sine) that map to an empty and a full bar.
const FLOOR_DB: f32 = -62.0;
const CEILING_DB: f32 = -16.0;

/// The latest audio, mono, shared between the audio thread (writing) and the UI (reading).
pub struct Tap {
    ring: Box<[AtomicU32]>,
    written: AtomicU64,
    sample_rate: AtomicU32,
}

impl Tap {
    pub fn new() -> Arc<Self> {
        Arc::new(Self {
            ring: (0..RING).map(|_| AtomicU32::new(0)).collect(),
            written: AtomicU64::new(0),
            sample_rate: AtomicU32::new(44_100),
        })
    }

    fn push(&self, sample: f32) {
        // Two sources can write for a moment while stations switch: fetch_add keeps
        // that safe. A slot read while it's being written only makes one bar flicker.
        let n = self.written.fetch_add(1, Ordering::AcqRel);
        self.ring[n as usize % RING].store(sample.to_bits(), Ordering::Relaxed);
    }

    /// How many samples have gone through so far. It stops moving when nothing plays.
    pub fn written(&self) -> u64 {
        self.written.load(Ordering::Acquire)
    }

    pub fn sample_rate(&self) -> u32 {
        self.sample_rate.load(Ordering::Relaxed)
    }

    /// Fills `out` with the latest samples, oldest first.
    pub fn latest(&self, out: &mut [f32]) {
        let end = self.written();
        let len = out.len().min(RING) as u64;
        for (i, slot) in out.iter_mut().enumerate() {
            let n = (end + i as u64).checked_sub(len);
            *slot = n.map_or(0.0, |n| f32::from_bits(self.ring[n as usize % RING].load(Ordering::Relaxed)));
        }
    }
}

/// A source that copies what it plays into a [`Tap`].
pub struct Tapped<S> {
    inner: S,
    tap: Arc<Tap>,
    channels: u16,
    channel: u16,
    sum: f32,
}

impl<S: Source> Tapped<S> {
    pub fn new(inner: S, tap: Arc<Tap>) -> Self {
        tap.sample_rate.store(inner.sample_rate().get(), Ordering::Relaxed);
        let channels = inner.channels().get();
        Self { inner, tap, channels, channel: 0, sum: 0.0 }
    }
}

impl<S: Source> Iterator for Tapped<S> {
    type Item = Sample;

    fn next(&mut self) -> Option<Sample> {
        let sample = self.inner.next()?;
        self.sum += sample;
        self.channel += 1;
        if self.channel >= self.channels {
            self.tap.push(self.sum / f32::from(self.channels));
            self.channel = 0;
            self.sum = 0.0;
        }
        Some(sample)
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        self.inner.size_hint()
    }
}

impl<S: Source> Source for Tapped<S> {
    fn current_span_len(&self) -> Option<usize> {
        self.inner.current_span_len()
    }

    fn channels(&self) -> ChannelCount {
        self.inner.channels()
    }

    fn sample_rate(&self) -> SampleRate {
        self.inner.sample_rate()
    }

    fn total_duration(&self) -> Option<Duration> {
        self.inner.total_duration()
    }
}

/// Turns the latest audio into bar levels.
pub struct Analyzer {
    fft: Arc<dyn Fft<f32>>,
    /// The Hann window: weights that fade the slice in and out, so its hard edges don't
    /// smear into every bar.
    window: Vec<f32>,
    /// The slice of audio, then the FFT's answer: how strong each frequency is.
    buffer: Vec<Complex<f32>>,
    scratch: Vec<Complex<f32>>,
    last_written: u64,
}

impl Default for Analyzer {
    fn default() -> Self {
        Self::new()
    }
}

impl Analyzer {
    pub fn new() -> Self {
        let fft = FftPlanner::new().plan_fft_forward(WINDOW);
        let scratch = vec![Complex::default(); fft.get_inplace_scratch_len()];
        let window =
            (0..WINDOW).map(|i| 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / (WINDOW - 1) as f32).cos()).collect();
        Self { fft, window, buffer: vec![Complex::default(); WINDOW], scratch, last_written: 0 }
    }

    /// Levels from 0 to 1 for `bands` bars, low notes first. None when no new audio
    /// arrived since the last call: stopped, connecting or buffering.
    pub fn read(&mut self, tap: &Tap, bands: usize) -> Option<Vec<f32>> {
        let written = tap.written();
        if written == self.last_written {
            return None;
        }
        self.last_written = written;
        let mut samples = [0.0; WINDOW];
        tap.latest(&mut samples);
        Some(self.levels(&samples, tap.sample_rate(), bands))
    }

    /// Levels from 0 to 1 for `bands` bars, from [`WINDOW`] samples of mono audio.
    pub fn levels(&mut self, samples: &[f32], sample_rate: u32, bands: usize) -> Vec<f32> {
        for ((slot, &sample), &weight) in self.buffer.iter_mut().zip(samples).zip(&self.window) {
            *slot = Complex::new(sample * weight, 0.0);
        }
        self.fft.process_with_scratch(&mut self.buffer, &mut self.scratch);

        let rate = sample_rate.max(1) as f32;
        let bin_hz = rate / WINDOW as f32;
        let edges = bar_edges(bands, rate, bin_hz);
        (0..bands).map(|band| self.bar_level(edges[band], edges[band + 1], bin_hz)).collect()
    }

    /// How full the bar for FFT bins `first..last` is, from 0 to 1.
    fn bar_level(&self, first: usize, last: usize, bin_hz: f32) -> f32 {
        if first >= last {
            return 0.0;
        }
        // A full-scale sine through a Hann window peaks at WINDOW / 4.
        let full_scale = WINDOW as f32 / 4.0;
        let peak = self.buffer[first..last].iter().map(|c| c.norm()).fold(0.0, f32::max);
        let centre_hz = (first as f32 * last as f32).sqrt() * bin_hz;
        let db = 20.0 * (peak / full_scale).max(1e-9).log10() + TILT_DB_PER_OCTAVE * (centre_hz / 1000.0).log2();
        ((db - FLOOR_DB) / (CEILING_DB - FLOOR_DB)).clamp(0.0, 1.0)
    }
}

/// Where each bar starts, in FFT bins, and where the last one ends: `bands + 1` edges,
/// spaced like a piano from [`LOWEST_HZ`] to [`HIGHEST_HZ`] (or as high as the sample
/// rate goes).
fn bar_edges(bands: usize, sample_rate: f32, bin_hz: f32) -> Vec<usize> {
    let highest = HIGHEST_HZ.min(sample_rate / 2.0 - bin_hz);
    let bins = WINDOW / 2;
    let mut edges: Vec<usize> = Vec::with_capacity(bands + 1);
    for k in 0..=bands {
        let hz = LOWEST_HZ * (highest / LOWEST_HZ).powf(k as f32 / bands.max(1) as f32);
        let bin = (hz / bin_hz).round() as usize;
        // The lowest notes are closer together than the bins are apart: give each bar at
        // least one bin of its own rather than showing the same bin twice.
        let lowest_allowed = edges.last().map_or(1, |&previous| previous + 1);
        edges.push(bin.max(lowest_allowed).min(bins));
    }
    edges
}

#[cfg(test)]
mod tests {
    use std::num::NonZero;

    use rodio::buffer::SamplesBuffer;

    use super::*;

    fn sine(hz: f32, rate: u32, amplitude: f32) -> Vec<f32> {
        (0..WINDOW).map(|i| amplitude * (std::f32::consts::TAU * hz * i as f32 / rate as f32).sin()).collect()
    }

    #[test]
    fn a_tone_lights_up_its_own_bar() {
        let mut analyzer = Analyzer::new();
        let bands = 24;
        for hz in [100.0, 1000.0, 8000.0] {
            let levels = analyzer.levels(&sine(hz, 44_100, 0.5), 44_100, bands);
            let loudest = levels.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1)).unwrap().0;
            // Which bar the tone falls in, on the same piano-like scale.
            let expected = ((hz / LOWEST_HZ).ln() / (HIGHEST_HZ / LOWEST_HZ).ln() * bands as f32) as usize;
            assert!(
                loudest.abs_diff(expected) <= 1,
                "{hz} Hz lit bar {loudest}, expected about {expected}: {levels:?}"
            );
            assert!(levels[loudest] > 0.6, "loud tone, tall bar");
        }
        let silence = analyzer.levels(&[0.0; WINDOW], 44_100, bands);
        assert!(silence.iter().all(|&level| level == 0.0));
    }

    #[test]
    fn the_tap_copies_what_plays_and_notices_silence() {
        let tap = Tap::new();
        let stereo: Vec<f32> = sine(1000.0, 48_000, 0.5).into_iter().flat_map(|s| [s, s]).collect();
        let source = SamplesBuffer::new(NonZero::new(2).unwrap(), NonZero::new(48_000).unwrap(), stereo);
        let played: Vec<f32> = Tapped::new(source, Arc::clone(&tap)).collect();
        assert_eq!(played.len(), WINDOW * 2, "passes the audio through untouched");
        assert_eq!(tap.written(), WINDOW as u64, "one mono sample per frame");
        assert_eq!(tap.sample_rate(), 48_000);

        let mut analyzer = Analyzer::new();
        assert!(analyzer.read(&tap, 16).is_some());
        assert!(analyzer.read(&tap, 16).is_none(), "nothing new: stopped");
    }
}
