//! The playback engine: plays one station at a time on a background thread and
//! reports what happens as [`Event`]s.
//!
//! How a station is played (from testing the most-played stations):
//! 1. HLS goes straight to ffmpeg. So does AAC+ when ffmpeg is installed.
//! 2. Everything else tries symphonia (pure Rust) first.
//! 3. If symphonia can't read the stream (Opus, FLV, ...), ffmpeg takes over.
//! 4. If symphonia's AAC comes out at 24 kHz or less, it's really AAC+ and would sound
//!    muffled: ffmpeg takes over if it's installed.
//!
//! Only one connection to a station is open at a time: some servers refuse a second one.

use std::io::Read;
use std::num::NonZero;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use rodio::buffer::SamplesBuffer;
use termamp_core::icy::IcyReader;
use termamp_core::stream::{self, OpenStream, Opened};
use termamp_core::{Station, media};

use crate::ffmpeg::{self, FfmpegDecoder, Input, Killer};
use crate::native::{NativeDecoder, Unsupported};
use crate::spectrum::{Tap, Tapped};
use crate::{PcmFormat, output, pretty_rate};

/// rodio's queue holds chunks of about 0.1 s. 30 of them is ~3 s of audio ahead of the
/// speakers: enough to ride out network hiccups.
const MAX_QUEUED_CHUNKS: usize = 30;
const CHUNK_SECONDS: f64 = 0.1;
/// Waits before reconnecting after a stream drops: 1 s, then 2 s, then 4 s.
const RECONNECT_DELAYS: [Duration; 3] = [Duration::from_secs(1), Duration::from_secs(2), Duration::from_secs(4)];
/// Only reconnect to a station that has played at least this long: if it dies straight
/// away, retrying won't help.
const MIN_PLAY_BEFORE_RECONNECT: Duration = Duration::from_secs(5);
/// After this long without trouble, the reconnect attempts start counting from zero.
const STABLE_AFTER: Duration = Duration::from_secs(60);

/// Session id for events that aren't about a station.
const ENGINE: u64 = 0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DecoderKind {
    Native,
    Ffmpeg,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    Connecting,
    /// Sound is coming out. `format` is short, e.g. `"MP3 · 44.1 kHz · stereo"`.
    Playing {
        decoder: DecoderKind,
        format: String,
    },
    /// The song that's on now.
    Title(String),
    /// AAC+ is playing at reduced quality because ffmpeg isn't installed.
    Muffled,
    /// The station can't play without ffmpeg. `format` says why, e.g. `"HLS"`.
    NeedsFfmpeg {
        format: String,
    },
    /// Ran out of audio (`true`), or recovered (`false`).
    Buffering(bool),
    Reconnecting {
        attempt: usize,
        of: usize,
    },
    Failed(String),
    /// The station closed the stream and reconnecting didn't help.
    Ended,
    /// The audio device reported a problem.
    OutputError(String),
}

pub struct Engine {
    /// The speakers.
    output: rodio::MixerDeviceSink,
    /// Where ffmpeg is, when it's installed.
    ffmpeg: Option<PathBuf>,
    volume: f32,
    /// The station playing, if any.
    session: Option<Session>,
    /// A copy of what's playing, for the equalizer.
    tap: Arc<Tap>,
    /// Each station played gets a new id, so late events from one already left can be
    /// told apart and dropped.
    next_id: u64,
    /// Station threads send their events here, with their id; `poll` reads them.
    sender: Sender<(u64, Event)>,
    receiver: Receiver<(u64, Event)>,
}

/// The station playing now, as the engine sees it.
struct Session {
    id: u64,
    player: Arc<rodio::Player>,
    control: Arc<Mutex<Control>>,
    started: bool,
    buffering: bool,
}

/// How the engine stops a station's thread. Both share it, behind one lock.
///
/// The thread holds the lock while it queues audio. So once `stop` has set `cancelled`,
/// no more audio can be queued (rodio would restart a stopped player for it).
#[derive(Default)]
struct Control {
    cancelled: bool,
    /// The ffmpeg process, while one runs, so `stop` can end it straight away.
    ffmpeg: Option<Killer>,
}

impl Engine {
    pub fn new() -> Result<Self> {
        let (sender, receiver) = mpsc::channel();
        let errors = sender.clone();
        let output = output::open(move |message| {
            let _ = errors.send((ENGINE, Event::OutputError(message)));
        })?;
        Ok(Self {
            output,
            ffmpeg: ffmpeg::find(),
            volume: 0.6,
            session: None,
            tap: Tap::new(),
            next_id: ENGINE + 1,
            sender,
            receiver,
        })
    }

    pub fn ffmpeg(&self) -> Option<&Path> {
        self.ffmpeg.as_deref()
    }

    /// Uses this ffmpeg from the next station on, or none (to test how the app copes
    /// without it).
    pub fn set_ffmpeg(&mut self, path: Option<PathBuf>) {
        self.ffmpeg = path;
    }

    pub fn volume(&self) -> f32 {
        self.volume
    }

    /// 0.0 to 1.0.
    pub fn set_volume(&mut self, volume: f32) {
        self.volume = volume.clamp(0.0, 1.0);
        if let Some(session) = &self.session {
            session.player.set_volume(self.volume);
        }
    }

    /// The audio as it reaches the speakers, for the equalizer (see [`crate::spectrum`]).
    pub fn tap(&self) -> &Tap {
        &self.tap
    }

    /// Stops whatever is playing and starts `station`.
    pub fn play(&mut self, station: &Station) {
        self.stop();
        let id = self.next_id;
        self.next_id += 1;
        let player = Arc::new(rodio::Player::connect_new(self.output.mixer()));
        player.set_volume(self.volume);
        let control = Arc::new(Mutex::new(Control::default()));
        let worker = Worker {
            id,
            station: station.clone(),
            ffmpeg: self.ffmpeg.clone(),
            player: Arc::clone(&player),
            control: Arc::clone(&control),
            events: self.sender.clone(),
            tap: Arc::clone(&self.tap),
            first_audio: None,
        };
        let spawned = thread::Builder::new().name(format!("station-{id}")).spawn(move || worker.run());
        if let Err(error) = spawned {
            let _ = self.sender.send((id, Event::Failed(format!("could not start: {error}"))));
        }
        self.session = Some(Session { id, player, control, started: false, buffering: false });
    }

    pub fn stop(&mut self) {
        let Some(session) = self.session.take() else { return };
        let mut control = session.control.lock().unwrap();
        control.cancelled = true;
        session.player.stop();
        if let Some(killer) = control.ffmpeg.take() {
            killer.kill();
        }
    }

    /// What happened since the last call. Call it regularly, e.g. every UI tick.
    pub fn poll(&mut self) -> Vec<Event> {
        let mut events = Vec::new();
        let mut finished = false;
        while let Ok((id, event)) = self.receiver.try_recv() {
            if id == ENGINE {
                events.push(event);
                continue;
            }
            let Some(session) = &mut self.session else { continue };
            if id != session.id {
                continue; // from a station we already left
            }
            match event {
                Event::Playing { .. } => session.started = true,
                // Running out of audio meanwhile is no news.
                Event::Reconnecting { .. } => session.started = false,
                Event::Failed(_) | Event::Ended | Event::NeedsFfmpeg { .. } => finished = true,
                _ => {}
            }
            events.push(event);
        }
        if finished {
            self.session = None;
        } else if let Some(session) = &mut self.session
            && session.started
        {
            let starving = session.player.empty();
            if starving != session.buffering {
                session.buffering = starving;
                events.push(Event::Buffering(starving));
            }
        }
        events
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        self.stop();
    }
}

/// How one connection to a station ended.
enum Outcome {
    Ended,
    /// It can't play without ffmpeg, and there's none. The text names the format.
    NeedsFfmpeg(String),
}

/// How playing with symphonia ended.
enum Native {
    Ended,
    /// symphonia can't play this stream, or not well: ffmpeg should. The text names the
    /// format, for when there's no ffmpeg.
    TryFfmpeg(String),
}

/// Decides whether to connect again to a station that stopped.
#[derive(Default)]
struct Retries {
    /// It has played for a while: it works, so it's worth waiting for.
    works: bool,
    /// Tries since it last played without trouble.
    tried: usize,
}

impl Retries {
    /// After a connection that played for `played_for` (zero if it failed): how long to
    /// wait before the next one. None: give up.
    fn next(&mut self, played_for: Duration) -> Option<Duration> {
        self.works |= played_for >= MIN_PLAY_BEFORE_RECONNECT;
        if played_for >= STABLE_AFTER {
            self.tried = 0;
        }
        let wait = RECONNECT_DELAYS.get(self.tried).filter(|_| self.works)?;
        self.tried += 1;
        Some(*wait)
    }
}

/// Everything a station's thread needs.
struct Worker {
    id: u64,
    station: Station,
    ffmpeg: Option<PathBuf>,
    player: Arc<rodio::Player>,
    control: Arc<Mutex<Control>>,
    events: Sender<(u64, Event)>,
    tap: Arc<Tap>,
    /// When this connection's first audio was queued. None until then.
    first_audio: Option<Instant>,
}

impl Worker {
    fn send(&self, event: Event) {
        let _ = self.events.send((self.id, event));
    }

    fn control(&self) -> MutexGuard<'_, Control> {
        self.control.lock().unwrap()
    }

    fn is_cancelled(&self) -> bool {
        self.control().cancelled
    }

    /// Plays the station until it ends, fails or the engine moves on. When a stream
    /// that played for a while drops, connects again, up to three times.
    fn run(mut self) {
        self.send(Event::Connecting);
        let mut retries = Retries::default();
        loop {
            self.first_audio = None;
            let result = self.play_once();
            if self.is_cancelled() {
                return;
            }
            let last_event = match result {
                Ok(Outcome::NeedsFfmpeg(format)) => return self.send(Event::NeedsFfmpeg { format }),
                Ok(Outcome::Ended) => Event::Ended,
                Err(error) => Event::Failed(format!("{error:#}")),
            };
            let played_for = self.first_audio.map_or(Duration::ZERO, |start| start.elapsed());
            let Some(wait) = retries.next(played_for) else { return self.send(last_event) };
            self.send(Event::Reconnecting { attempt: retries.tried, of: RECONNECT_DELAYS.len() });
            if !self.sleep(wait) {
                return;
            }
        }
    }

    /// Sleeps unless cancelled first. False if cancelled.
    fn sleep(&self, duration: Duration) -> bool {
        let until = Instant::now() + duration;
        while Instant::now() < until {
            if self.is_cancelled() {
                return false;
            }
            thread::sleep(Duration::from_millis(50));
        }
        !self.is_cancelled()
    }

    /// Connects once, picks the decoder (see the top of this file) and plays until the
    /// stream ends, fails or is cancelled.
    fn play_once(&mut self) -> Result<Outcome> {
        let url = self.station.stream_url().to_string();
        if self.station.is_hls() {
            return self.play_hls(url);
        }
        let agent = stream::stream_agent();
        let open = match stream::open(&agent, &url)? {
            Opened::Hls { url } => return self.play_hls(url),
            Opened::Audio(open) => open,
        };
        if self.station.codec == "AAC+" && self.ffmpeg.is_some() {
            return self.play_with_ffmpeg(Input::Stream(self.icy_reader(open)));
        }
        match self.play_native(open)? {
            Native::Ended => Ok(Outcome::Ended),
            Native::TryFfmpeg(format) if self.ffmpeg.is_none() => Ok(Outcome::NeedsFfmpeg(format)),
            // Connect again: symphonia has already read the start of this connection.
            Native::TryFfmpeg(_) => match stream::open(&agent, &url)? {
                Opened::Hls { url } => self.play_hls(url),
                Opened::Audio(open) => self.play_with_ffmpeg(Input::Stream(self.icy_reader(open))),
            },
        }
    }

    /// HLS (a playlist of short audio files) only plays through ffmpeg.
    fn play_hls(&mut self, url: String) -> Result<Outcome> {
        if self.ffmpeg.is_none() {
            return Ok(Outcome::NeedsFfmpeg("HLS".into()));
        }
        self.play_with_ffmpeg(Input::Url(url))
    }

    /// Plays with symphonia, in pure Rust.
    fn play_native(&mut self, open: OpenStream) -> Result<Native> {
        let hint = media::codec_hint(&open.content_type);
        let label = format_label(&self.station, &open.content_type);
        let mut decoder = match NativeDecoder::new(self.icy_reader(open), hint) {
            Ok(decoder) => decoder,
            Err(error) if error.is::<Unsupported>() => return Ok(Native::TryFfmpeg(label)),
            Err(error) => return Err(error),
        };

        // symphonia hands over audio in small pieces (MP3: 26 ms). They're queued in
        // chunks of about CHUNK_SECONDS, all in the same format.
        let mut chunk = Vec::new();
        let mut chunk_format = None;
        let mut checked_quality = false;
        loop {
            let (format, samples) = match decoder.next_chunk() {
                Ok(Some(chunk)) => chunk,
                Ok(None) => break,
                Err(error) if error.is::<Unsupported>() => return Ok(Native::TryFfmpeg(label)),
                Err(error) => return Err(error),
            };
            let codec = decoder.codec;
            if !checked_quality {
                checked_quality = true;
                // AAC at 24 kHz or less is really AAC+, which symphonia plays muffled.
                if codec == "aac" && format.sample_rate <= 24_000 {
                    if self.ffmpeg.is_some() {
                        return Ok(Native::TryFfmpeg("AAC+".into()));
                    }
                    self.send(Event::Muffled);
                }
            }
            // The format changed (a new song on a chained Ogg stream, say): queue what we
            // have first, so it plays at its own rate.
            if let Some(old) = chunk_format
                && old != format
            {
                self.append(old, std::mem::take(&mut chunk), || describe_native(codec, old))?;
            }
            chunk_format = Some(format);
            chunk.extend(samples);
            if format.seconds(chunk.len()) >= CHUNK_SECONDS {
                self.append(format, std::mem::take(&mut chunk), || describe_native(codec, format))?;
            }
            if self.is_cancelled() {
                return Ok(Native::Ended);
            }
        }
        // The stream ended: queue what's left.
        if let Some(format) = chunk_format {
            let codec = decoder.codec;
            self.append(format, chunk, || describe_native(codec, format))?;
        }
        Ok(Native::Ended)
    }

    /// Plays through an ffmpeg process.
    fn play_with_ffmpeg(&mut self, input: Input) -> Result<Outcome> {
        let path = self.ffmpeg.clone().context("ffmpeg is not installed")?;
        let mut decoder = FfmpegDecoder::spawn(&path, input)?;
        {
            // Let `stop` end this ffmpeg, unless the engine has already moved on.
            let mut control = self.control();
            if control.cancelled {
                return Ok(Outcome::Ended);
            }
            control.ffmpeg = Some(decoder.killer());
        }
        while let Some(samples) = decoder.next_chunk()? {
            if let Some(title) = decoder.take_title() {
                self.send(Event::Title(title));
            }
            self.append(ffmpeg::OUTPUT, samples, || {
                let format =
                    decoder.input_description().map_or_else(|| "via ffmpeg".into(), |d| ffmpeg::pretty_input(&d));
                (DecoderKind::Ffmpeg, format)
            })?;
            if self.is_cancelled() {
                return Ok(Outcome::Ended);
            }
        }
        Ok(Outcome::Ended)
    }

    /// Wraps the body so ICY metadata is removed and titles become events.
    fn icy_reader(&self, open: OpenStream) -> Box<dyn Read + Send> {
        let Some(metaint) = open.metaint else { return open.body };
        let events = self.events.clone();
        let id = self.id;
        let mut last = None;
        Box::new(IcyReader::new(open.body, metaint, move |title: String| {
            if last.as_ref() != Some(&title) {
                last = Some(title.clone());
                let _ = events.send((id, Event::Title(title)));
            }
        }))
    }

    /// Queues audio for the speakers, waiting while ~3 s are already queued. The first
    /// time, also tells the app it's playing: `describe` says the decoder and format.
    fn append(
        &mut self,
        format: PcmFormat,
        samples: Vec<f32>,
        describe: impl FnOnce() -> (DecoderKind, String),
    ) -> Result<()> {
        if samples.is_empty() {
            return Ok(());
        }
        while self.player.len() >= MAX_QUEUED_CHUNKS {
            if self.is_cancelled() {
                return Ok(());
            }
            thread::sleep(Duration::from_millis(20));
        }
        let channels = NonZero::new(format.channels).context("stream has no channels")?;
        let rate = NonZero::new(format.sample_rate).context("stream has no sample rate")?;
        {
            let control = self.control();
            if control.cancelled {
                return Ok(());
            }
            self.player.append(Tapped::new(SamplesBuffer::new(channels, rate, samples), Arc::clone(&self.tap)));
        }
        if self.first_audio.is_none() {
            self.first_audio = Some(Instant::now());
            let (decoder, format) = describe();
            self.send(Event::Playing { decoder, format });
        }
        Ok(())
    }
}

fn describe_native(codec: &str, format: PcmFormat) -> (DecoderKind, String) {
    let channels = match format.channels {
        1 => "mono".to_string(),
        2 => "stereo".to_string(),
        n => format!("{n} ch"),
    };
    let text = format!("{} · {} · {channels}", codec.to_ascii_uppercase(), pretty_rate(format.sample_rate));
    (DecoderKind::Native, text)
}

/// A name for a format symphonia couldn't read, for the "needs ffmpeg" message.
fn format_label(station: &Station, content_type: &str) -> String {
    match media::base_type(content_type).as_str() {
        "audio/ogg" | "application/ogg" | "audio/opus" => "Ogg/Opus".into(),
        "video/x-flv" | "audio/x-flv" => "FLV".into(),
        _ if !station.codec.is_empty() && station.codec != "UNKNOWN" => station.codec.clone(),
        _ => "this format".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tries_three_times_to_get_a_station_back() {
        let seconds = Duration::from_secs;
        // It played, dropped, and can't be reached for a while.
        let mut retries = Retries::default();
        let waits: Vec<_> = [600, 0, 0, 0].map(|played| retries.next(seconds(played))).into();
        assert_eq!(waits, [Some(seconds(1)), Some(seconds(2)), Some(seconds(4)), None]);

        // Back for over a minute, the count starts again; for less, it doesn't.
        let mut retries = Retries::default();
        let waits: Vec<_> = [600, 0, 90, 10, 10, 10].map(|played| retries.next(seconds(played))).into();
        assert_eq!(waits, [1, 2, 1, 2, 4, 0].map(|wait| Some(seconds(wait)).filter(|wait| !wait.is_zero())));

        // One that never played properly isn't tried again.
        assert_eq!(Retries::default().next(seconds(0)), None);
        assert_eq!(Retries::default().next(seconds(3)), None);
    }
}
