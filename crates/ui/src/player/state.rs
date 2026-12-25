//! The player's state: what's playing, the volume, the equalizer and ffmpeg. What
//! needs other parts too (the playlist for Next, Recent for Play) is in `State`, which
//! calls these.

use super::title::PaintedTitle;
use std::time::{Duration, Instant};

use termamp_app::jobs::Job;
use termamp_audio::Event;
use termamp_core::index::StationRef;

use super::equalizer::{self, Meter};
use crate::state::{Command, friendly_error};

/// How much a key or a turn of the wheel changes the volume.
pub const VOLUME_STEP: f32 = 0.05;

#[derive(Debug, Clone, PartialEq)]
pub enum Playback {
    Connecting,
    Playing,
    Buffering,
    Reconnecting { attempt: usize, of: usize },
    Stopped,
    Failed(String),
}

impl Playback {
    pub fn is_active(&self) -> bool {
        matches!(self, Self::Connecting | Self::Playing | Self::Buffering | Self::Reconnecting { .. })
    }
}

pub struct NowPlaying {
    pub station: StationRef,
    pub playback: Playback,
    pub title: Option<String>,
    /// When the title last changed: long titles scroll, starting from the beginning.
    pub title_since: Instant,
    pub format: Option<String>,
    pub muffled: bool,
    /// When the sound started, and when it stopped (paused, ended or failed): how long
    /// it has played, like a classic player's display.
    pub started: Option<Instant>,
    pub paused: Option<Instant>,
}

impl NowPlaying {
    /// How long it has played: from when the sound started to now, or to when it
    /// stopped. None until the sound starts.
    pub fn elapsed(&self, now: Instant) -> Option<Duration> {
        let started = self.started?;
        Some(self.paused.unwrap_or(now).saturating_duration_since(started))
    }

    fn stop_the_clock(&mut self) {
        if self.started.is_some() && self.paused.is_none() {
            self.paused = Some(Instant::now());
        }
    }
}

/// Whether ffmpeg is there for the stations that need it.
#[derive(Debug, Clone, PartialEq)]
pub enum Ffmpeg {
    Ready,
    /// Being downloaded: how far, in percent.
    Downloading(u8),
    /// Not there, and why: not installed, or the download failed.
    Missing(String),
}

pub struct Player {
    /// The station on, playing or not. None until something has played.
    pub now: Option<NowPlaying>,
    /// From 0 to 1.
    pub volume: f32,
    pub ffmpeg: Ffmpeg,
    pub eq_style: equalizer::Style,
    pub meter: Meter,
    /// How many bars the equalizer has room for, as last drawn.
    pub eq_bars: usize,
    /// The station's name in pixels, as last painted (where the terminal shows images).
    pub title: Option<PaintedTitle>,
}

impl Player {
    pub fn new(volume: f32, ffmpeg_found: bool) -> Self {
        Self {
            now: None,
            volume,
            ffmpeg: if ffmpeg_found { Ffmpeg::Ready } else { Ffmpeg::Missing("not installed".into()) },
            eq_style: equalizer::Style::default(),
            meter: Meter::default(),
            eq_bars: 20,
            title: None,
        }
    }

    /// The station on, playing or not.
    pub fn station(&self) -> Option<&StationRef> {
        self.now.as_ref().map(|now| &now.station)
    }

    /// True if this station is playing (or connecting).
    pub fn is_playing(&self, uuid: &str) -> bool {
        self.now.as_ref().is_some_and(|now| now.playback.is_active() && now.station.stationuuid == uuid)
    }

    /// The song on air, if the station says what it is.
    pub fn song(&self) -> Option<&str> {
        let now = self.now.as_ref().filter(|now| now.playback.is_active())?;
        now.title.as_deref().map(str::trim).filter(|title| !title.is_empty())
    }

    /// A station starts: connecting.
    pub fn start(&mut self, station: StationRef) {
        self.now = Some(NowPlaying {
            station,
            playback: Playback::Connecting,
            title: None,
            title_since: Instant::now(),
            format: None,
            muffled: false,
            started: None,
            paused: None,
        });
    }

    /// Stops the sound, if there's any: true if there was.
    pub fn pause(&mut self) -> bool {
        let Some(now) = self.now.as_mut().filter(|now| now.playback.is_active()) else { return false };
        now.playback = Playback::Stopped;
        now.stop_the_clock();
        true
    }

    /// What the audio engine says about the stream.
    pub fn on_event(&mut self, event: Event) {
        let Some(now) = &mut self.now else { return };
        match event {
            Event::Connecting => now.playback = Playback::Connecting,
            Event::Playing { format, .. } => {
                now.playback = Playback::Playing;
                now.format = Some(format);
                now.started.get_or_insert_with(Instant::now);
            }
            Event::Title(title) => {
                if now.title.as_ref() != Some(&title) {
                    now.title_since = Instant::now();
                }
                now.title = Some(title);
            }
            Event::Muffled => now.muffled = true,
            Event::NeedsFfmpeg { .. } | Event::Ended => {
                now.playback = Playback::Stopped;
                now.stop_the_clock();
            }
            Event::Buffering(true) => now.playback = Playback::Buffering,
            Event::Buffering(false) => now.playback = Playback::Playing,
            Event::Reconnecting { attempt, of } => now.playback = Playback::Reconnecting { attempt, of },
            Event::Failed(error) => {
                now.playback = Playback::Failed(friendly_error(&error));
                now.stop_the_clock();
            }
            Event::OutputError(_) => {}
        }
    }

    /// `+` and `-`, and the wheel over the player.
    pub fn change_volume(&mut self, by: f32) -> Vec<Command> {
        // Round to whole steps so repeated presses land on 0% and 100% exactly.
        let volume = ((self.volume + by) / VOLUME_STEP).round() * VOLUME_STEP;
        self.set_volume(volume)
    }

    /// The volume, from 0 to 1: a click on its line sets it.
    pub fn set_volume(&mut self, volume: f32) -> Vec<Command> {
        self.volume = volume.clamp(0.0, 1.0);
        vec![Command::SetVolume(self.volume), Command::SaveSettings]
    }

    /// Starts downloading ffmpeg, unless it's there or on its way, or there's no
    /// download for this computer.
    pub fn get_ffmpeg(&mut self) -> Vec<Command> {
        if !matches!(self.ffmpeg, Ffmpeg::Missing(_)) || !termamp_audio::download::available() {
            return Vec::new();
        }
        self.ffmpeg = Ffmpeg::Downloading(0);
        vec![Command::Run(Job::GetFfmpeg)]
    }

    /// True while something in it moves: a station plays or connects, or the bars are
    /// still falling (off, they stay where they were, out of sight).
    pub fn is_moving(&self) -> bool {
        let falling = self.eq_style != equalizer::Style::Off && !self.meter.is_still();
        self.now.as_ref().is_some_and(|now| now.playback.is_active()) || falling
    }

    /// True when the equalizer needs fresh levels: it's on, and music plays or the
    /// bars are still falling.
    pub fn wants_spectrum(&self) -> bool {
        self.eq_style != equalizer::Style::Off && self.is_moving()
    }
}
