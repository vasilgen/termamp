//! Playing: stations, Next and Previous, pause, what the engine says, and ffmpeg.
//! What needs only the player is in `Player` (`player/state.rs`).

use std::time::Instant;

use termamp_audio::Event;
use termamp_core::index::StationRef;

use crate::lists::browse::{Section, Source};
use crate::player::state::Ffmpeg;
use crate::popups::Popup;
use crate::popups::ffmpeg::FfmpegPopup;
use crate::state::{Command, State};

impl State {
    /// n p (and the player's buttons): the previous (`by` −1) or next (1) of the playlist,
    /// round from the end to the start, wherever you are. From a station that
    /// isn't one of them, → starts at the first and ← at the last.
    pub(crate) fn step(&mut self, by: isize) -> Vec<Command> {
        let count = self.library.favorites.len();
        if count == 0 {
            self.say("Add stations to the playlist with f; then n and p go through them.".into());
            return Vec::new();
        }
        let playing = self.player.station().map(|station| station.stationuuid.clone());
        let at = self.library.favorites.iter().position(|station| Some(&station.stationuuid) == playing.as_ref());
        let next = match at {
            Some(at) => (at as isize + by).rem_euclid(count as isize) as usize,
            None if by > 0 => 0,
            None => count - 1,
        };
        self.play_favorite(next)
    }

    pub(crate) fn play(&mut self, station: StationRef) -> Vec<Command> {
        self.player.start(station.clone());
        self.library.played_station(&station);
        // Leave Recent and More like this alone while you're in them, or rows jump under
        // the cursor: you can try the stations like one, one after another. `r` in More
        // like this brings stations like the one playing.
        let in_focus = self.focused().map(|column| column.source.clone());
        self.refresh_where(|source| {
            *source == Source::Library
                || (in_focus.as_ref() != Some(source)
                    && matches!(source, Source::Similar | Source::Section(Section::Recent)))
        });
        vec![Command::Play(station), Command::SaveRecent]
    }

    /// Pause, or play the station on again. Before anything has played, the one played
    /// last, as the Play button says; with none, the station selected.
    pub(crate) fn toggle(&mut self) -> Vec<Command> {
        if self.player.pause() {
            return vec![Command::Stop];
        }
        let station = self.player.station().or(self.library.recent.first()).or(self.selected_station());
        match station.cloned() {
            Some(station) => self.play(station),
            None => Vec::new(),
        }
    }

    /// What the audio engine says. A new song title goes in the songs played.
    pub fn on_engine(&mut self, event: Event) -> Vec<Command> {
        if let Event::OutputError(error) = event {
            self.say(format!("Audio device problem: {error}"));
            return Vec::new();
        }
        if let Event::Title(title) = &event {
            let commands = self.record_played(title);
            self.on_playback(event);
            return commands;
        }
        let muffled = event == Event::Muffled;
        let needs_ffmpeg = matches!(event, Event::NeedsFfmpeg { .. });
        self.on_playback(event);
        if !muffled && !needs_ffmpeg {
            return Vec::new();
        }
        if self.player.ffmpeg == Ffmpeg::Ready {
            return self.play_again(); // ffmpeg arrived while the station was starting
        }
        let commands = self.player.get_ffmpeg();
        if muffled {
            self.say(match self.player.ffmpeg {
                Ffmpeg::Downloading(_) => {
                    "AAC+ sounds muffled until ffmpeg has downloaded. Then it plays properly.".into()
                }
                _ => "AAC+ sounds muffled without ffmpeg.".into(),
            });
        }
        commands
    }

    /// The stream's news for the player; ffmpeg's popup and the end of a stream are
    /// for the rest of the screen.
    pub(crate) fn on_playback(&mut self, event: Event) {
        let Some(station) = self.player.station().cloned() else { return };
        match &event {
            Event::NeedsFfmpeg { format } => {
                self.popup = Some(Popup::Ffmpeg(FfmpegPopup { station, format: format.clone() }));
            }
            Event::Ended => self.say("The station ended the stream.".into()),
            _ => {}
        }
        self.player.on_event(event);
    }

    /// Plays the station that's on again, from the start.
    pub(crate) fn play_again(&mut self) -> Vec<Command> {
        let Some(station) = self.player.station().cloned() else { return Vec::new() };
        self.play(station)
    }

    /// Shows a message in the hint line for a few seconds.
    pub fn say(&mut self, text: String) {
        self.message = Some((text, Instant::now()));
    }
}
