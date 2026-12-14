//! Playing: stations, Next and Previous, pause, the volume, what the engine says,
//! and ffmpeg.

use super::*;

impl State {
    /// n p (and the player's buttons): the previous (`by` −1) or next (1) of the playlist,
    /// round from the end to the start, wherever you are. From a station that
    /// isn't one of them, → starts at the first and ← at the last.
    pub(super) fn step(&mut self, by: isize) -> Vec<Command> {
        let count = self.library.favorites.len();
        if count == 0 {
            self.say("Add stations to the playlist with f; then n and p go through them.".into());
            return Vec::new();
        }
        let playing = self.now.as_ref().map(|now| now.station.stationuuid.clone());
        let at = self.library.favorites.iter().position(|station| Some(&station.stationuuid) == playing.as_ref());
        let next = match at {
            Some(at) => (at as isize + by).rem_euclid(count as isize) as usize,
            None if by > 0 => 0,
            None => count - 1,
        };
        self.play_favorite(next)
    }

    pub(super) fn play(&mut self, station: StationRef) -> Vec<Command> {
        self.now = Some(NowPlaying {
            station: station.clone(),
            playback: Playback::Connecting,
            title: None,
            title_since: Instant::now(),
            format: None,
            muffled: false,
            started: None,
            paused: None,
        });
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

    pub(super) fn toggle(&mut self) -> Vec<Command> {
        match &mut self.now {
            Some(now) if now.playback.is_active() => {
                now.playback = Playback::Stopped;
                now.stop_the_clock();
                vec![Command::Stop]
            }
            Some(now) => {
                let station = now.station.clone();
                self.play(station)
            }
            // Nothing played yet: the one played last, as the Play button says; with none,
            // the station selected.
            None => match self.library.recent.first().or(self.selected_station()).cloned() {
                Some(station) => self.play(station),
                None => Vec::new(),
            },
        }
    }

    pub(super) fn change_volume(&mut self, by: f32) -> Vec<Command> {
        // Round to whole steps so repeated presses land on 0% and 100% exactly.
        self.volume = ((self.volume + by) / VOLUME_STEP).round() * VOLUME_STEP;
        self.volume = self.volume.clamp(0.0, 1.0);
        vec![Command::SetVolume(self.volume), Command::SaveSettings]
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
        if self.ffmpeg == Ffmpeg::Ready {
            return self.play_again(); // ffmpeg arrived while the station was starting
        }
        let commands = self.get_ffmpeg();
        if muffled {
            self.say(match self.ffmpeg {
                Ffmpeg::Downloading(_) => {
                    "AAC+ sounds muffled until ffmpeg has downloaded. Then it plays properly.".into()
                }
                _ => "AAC+ sounds muffled without ffmpeg.".into(),
            });
        }
        commands
    }

    pub(super) fn on_playback(&mut self, event: Event) {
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
            Event::NeedsFfmpeg { format } => {
                now.playback = Playback::Stopped;
                now.stop_the_clock();
                self.popup = Some(Popup::Ffmpeg(FfmpegPopup { station: now.station.clone(), format }));
            }
            Event::Buffering(true) => now.playback = Playback::Buffering,
            Event::Buffering(false) => now.playback = Playback::Playing,
            Event::Reconnecting { attempt, of } => now.playback = Playback::Reconnecting { attempt, of },
            Event::Failed(error) => {
                now.playback = Playback::Failed(friendly_error(&error));
                now.stop_the_clock();
            }
            Event::Ended => {
                now.playback = Playback::Stopped;
                now.stop_the_clock();
                self.say("The station ended the stream.".into());
            }
            Event::OutputError(_) => {}
        }
    }

    /// News about ffmpeg: how the download is going, or that it's ready, or failed.
    pub fn on_ffmpeg(&mut self, status: Ffmpeg) -> Vec<Command> {
        let was_ready = self.ffmpeg == Ffmpeg::Ready;
        self.ffmpeg = status;
        let ready = self.ffmpeg == Ffmpeg::Ready;
        if ready == was_ready {
            return Vec::new();
        }
        if self.best_streams {
            self.refresh(); // the best stream can be one that needs ffmpeg now, or not
        }
        if !ready {
            return Vec::new();
        }
        // Play what was waiting for ffmpeg, or the muffled station again, properly.
        if matches!(self.popup, Some(Popup::Ffmpeg(_))) {
            let Some(Popup::Ffmpeg(popup)) = self.popup.take() else { unreachable!() };
            return self.play(popup.station);
        }
        if self.now.as_ref().is_some_and(|now| now.muffled && now.playback.is_active()) {
            return self.play_again();
        }
        Vec::new()
    }

    /// Starts downloading ffmpeg, unless it's there or on its way, or there's no
    /// download for this computer.
    pub(super) fn get_ffmpeg(&mut self) -> Vec<Command> {
        if !matches!(self.ffmpeg, Ffmpeg::Missing(_)) || !termamp_audio::download::available() {
            return Vec::new();
        }
        self.ffmpeg = Ffmpeg::Downloading(0);
        vec![Command::Run(Job::GetFfmpeg)]
    }

    /// Plays the station that's on again, from the start.
    pub(super) fn play_again(&mut self) -> Vec<Command> {
        let Some(now) = &self.now else { return Vec::new() };
        self.play(now.station.clone())
    }

    /// Shows a message in the hint line for a few seconds.
    pub fn say(&mut self, text: String) {
        self.message = Some((text, Instant::now()));
    }
}
