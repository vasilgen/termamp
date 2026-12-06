//! Playing: stations, Next and Previous, pause, the volume, what the engine says,
//! and ffmpeg.

use super::*;

impl State {
    /// Plays the station in row `row` of a column, remembering that list for Next and
    /// Previous.
    pub(super) fn play_from(&mut self, pane: Pane, row: usize, station: StationRef) -> Vec<Command> {
        self.queue = self.column(pane).and_then(|column| match &column.entries {
            Entries::Stations(stations) => {
                Some(Queue { source: column.source.clone(), stations: stations.clone(), at: row })
            }
            Entries::Menu(_) | Entries::Songs(_) => None,
        });
        self.play(station)
    }

    /// The next (`by` 1) or previous (−1) station in the list the one playing came
    /// from, round from the end to the start. The list's cursor follows, if it's open.
    pub(super) fn step(&mut self, by: isize) -> Vec<Command> {
        let Some(queue) = &mut self.queue else {
            self.say("Play a station from a list first; then n and p go through that list.".into());
            return Vec::new();
        };
        let count = queue.stations.len();
        if count < 2 {
            self.say("It's the only station in that list.".into());
            return Vec::new();
        }
        queue.at = (queue.at as isize + by).rem_euclid(count as isize) as usize;
        let (station, source) = (queue.stations[queue.at].clone(), queue.source.clone());
        let lists = (0..self.view().len()).map(Pane::List);
        let pane = lists
            .chain([Pane::Box(SIMILAR)])
            .find(|&pane| self.column(pane).is_some_and(|column| column.source == source));
        if let Some(pane) = pane
            && let Some(column) = self.column(pane)
        {
            let row = (0..column.len())
                .find(|&row| column.station_at(row).is_some_and(|s| s.stationuuid == station.stationuuid));
            if let Some(row) = row {
                self.select_in(pane, row);
            }
        }
        self.play(station)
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
        // Leave the Recent column alone while you're in it, or rows jump under the cursor.
        let in_recent = self.focused().is_some_and(|c| c.source == Source::Section(Section::Recent));
        self.refresh_where(|source| {
            matches!(source, Source::Library | Source::Similar)
                || (!in_recent && *source == Source::Section(Section::Recent))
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
            // Nothing played yet: the station selected, or the one played last.
            None => match self.selected_station().or(self.library.recent.first()).cloned() {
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
                self.popup = Some(FfmpegPopup { station: now.station.clone(), format });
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
        if let Some(popup) = self.popup.take() {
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
