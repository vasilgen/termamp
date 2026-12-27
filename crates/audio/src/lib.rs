//! Turning a station's stream into sound.
//!
//! Two decoders produce the same thing, chunks of interleaved `f32` samples:
//! - [`native`]: symphonia, pure Rust. MP3, AAC-LC, Ogg Vorbis and FLAC. [`adts`] helps it
//!   with AAC.
//! - [`ffmpeg`]: an `ffmpeg` child process, for everything else (AAC+, HLS, Opus, FLV).
//!
//! [`engine`] picks the decoder, plays one station at a time in the background and
//! reports what happens. [`output`] opens the speakers. [`spectrum`] feeds the equalizer.
//! [`download`] gets ffmpeg for people who don't have it.

pub mod adts;
pub mod download;
pub mod engine;
pub mod ffmpeg;
pub mod native;
pub mod output;
pub mod spectrum;

pub use engine::{Engine, Event};
pub use spectrum::{Analyzer, Tap};

/// The shape of decoded audio.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PcmFormat {
    pub sample_rate: u32,
    pub channels: u16,
}

impl PcmFormat {
    /// How long `samples` interleaved samples last.
    pub fn seconds(&self, samples: usize) -> f64 {
        samples as f64 / f64::from(self.channels) / f64::from(self.sample_rate)
    }
}

/// `44100` → `"44.1 kHz"`, `48000` → `"48 kHz"`.
pub fn pretty_rate(hz: u32) -> String {
    let khz = format!("{:.1}", f64::from(hz) / 1000.0);
    format!("{} kHz", khz.trim_end_matches(".0"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_rates() {
        assert_eq!(pretty_rate(44_100), "44.1 kHz");
        assert_eq!(pretty_rate(48_000), "48 kHz");
        assert_eq!(pretty_rate(22_050), "22.1 kHz");
    }
}
