//! Favorites and songs: adding, removing, undo and reordering; liking songs and
//! looking them up.

use super::*;

impl State {
    pub(super) fn toggle_favorite(&mut self, station: StationRef) -> Vec<Command> {
        let name = station.display_name().to_string();
        if self.library.toggle_favorite(station) {
            let number = self.library.favorites.len();
            self.say(if number <= 9 {
                format!("★ Added “{name}”. Press {number} to play it from anywhere.")
            } else {
                format!("★ Added “{name}” to the playlist.")
            });
        } else {
            self.say(format!("Removed “{name}” from the playlist. Press u to undo."));
        }
        self.refresh_where(|source| matches!(source, Source::Library) || source.is_favorites());
        vec![Command::SaveFavorites]
    }

    pub(super) fn undo_remove(&mut self) -> Vec<Command> {
        match self.library.undo() {
            Undone::Nothing => self.say("Nothing to undo.".into()),
            Undone::AlreadyBack => {}
            Undone::Song(song) => {
                self.say(format!("♥ “{}” is back in liked songs.", song.title));
                self.refresh_liked();
                return vec![Command::SaveLiked];
            }
            Undone::Favorite(station) => {
                self.say(format!("★ “{}” is back in the playlist.", station.display_name()));
                self.refresh_where(|source| matches!(source, Source::Library) || source.is_favorites());
                return vec![Command::SaveFavorites];
            }
        }
        Vec::new()
    }

    /// Moves the selected favorite up or down the list.
    pub(super) fn move_favorite(&mut self, by: isize) -> Vec<Command> {
        let in_favorites = self.focused().is_some_and(|column| column.source.is_favorites());
        if !in_favorites || self.sort != Sort::Natural {
            self.say("Reorder in the playlist, sorted by your order (s).".into());
            return Vec::new();
        }
        let Some(row) = self.focused().and_then(Column::selected) else { return Vec::new() };
        if !self.library.move_favorite(row, by) {
            return Vec::new();
        }
        self.refresh_where(Source::is_favorites); // the cursor follows the station
        vec![Command::SaveFavorites]
    }

    /// Plays station `number` (from 0) of the playlist; its box's cursor follows.
    pub(super) fn play_favorite(&mut self, number: usize) -> Vec<Command> {
        let Some(station) = self.library.favorites.get(number).cloned() else {
            self.say(format!("There's no station {} in the playlist yet. Press f on a station to add it.", number + 1));
            return Vec::new();
        };
        if let Some(column) = self.boxes.get(MINE)
            && let Some(row) = (0..column.len())
                .find(|&row| column.station_at(row).is_some_and(|s| s.stationuuid == station.stationuuid))
        {
            self.select_in(Pane::Box(MINE), row);
        }
        self.play(station)
    }

    pub(super) fn cycle_sort(&mut self) {
        self.sort = self.sort.next();
        self.refresh_where(|source| {
            !matches!(
                source,
                Source::Library
                    | Source::Section(Section::Countries | Section::Genres | Section::Tags)
                    | Source::Country(_)
                    | Source::Genre(_)
            )
        });
        let label = self.focused().map_or("", |column| self.sort.label(&column.source));
        self.say(format!("Sorted {label}."));
    }

    /// Every stream of each station, or only the best one.
    pub(super) fn toggle_best_streams(&mut self) -> Vec<Command> {
        self.best_streams = !self.best_streams;
        self.refresh();
        if let Some(results) = &mut self.results
            && self.index.is_none()
        {
            // Online results (before the station list is ready) can't be grouped.
            results.resort(&self.online_results, self.sort);
        }
        let hidden = self.index.as_ref().map(|index| index.count(Streams::All) - index.count(self.streams()));
        self.say(match (self.best_streams, hidden) {
            (true, Some(hidden)) => {
                format!("Best stream of each station: {} extra streams hidden. b shows them all.", thousands(hidden))
            }
            (true, None) => "Best stream of each station, once the station list is ready. b shows them all.".into(),
            (false, _) => "Every stream of each station. b shows only the best.".into(),
        });
        vec![Command::SaveSettings]
    }

    pub fn is_liked(&self, title: &str) -> bool {
        self.library.is_liked(title)
    }

    /// The song on air, if the station says what it is.
    pub fn song_playing(&self) -> Option<&str> {
        let now = self.now.as_ref().filter(|now| now.playback.is_active())?;
        now.title.as_deref().map(str::trim).filter(|title| !title.is_empty())
    }

    /// The song under the cursor, in Liked songs or the songs played.
    pub(super) fn selected_song(&self) -> Option<&Song> {
        let column = self.focused()?;
        column.song_at(column.selected()?)
    }

    /// `L`: likes the song under the cursor (in Liked songs or the songs played), or
    /// else the song playing; unlikes it if it's liked already.
    pub(super) fn toggle_like(&mut self) -> Vec<Command> {
        let song = match self.selected_song() {
            Some(song) => song.clone(),
            None => {
                let (Some(title), Some(now)) = (self.song_playing(), &self.now) else {
                    self.say("No song to like: this station doesn't say what's playing.".into());
                    return Vec::new();
                };
                Song::on(&now.station, title, self.now_unix)
            }
        };
        if self.is_liked(&song.title) {
            return self.unlike(&song.title);
        }
        let title = song.title.clone();
        self.library.like(Song { at: self.now_unix, ..song });
        self.say(format!(
            "♥ Liked “{title}”. v shows only the songs you liked; o looks it up on Spotify, YouTube and others."
        ));
        self.refresh_liked();
        vec![Command::SaveLiked]
    }

    pub(super) fn unlike(&mut self, title: &str) -> Vec<Command> {
        let Some(song) = self.library.unlike(title) else { return Vec::new() };
        self.say(format!("Unliked “{}”. Press u to undo.", song.title));
        self.refresh_liked();
        vec![Command::SaveLiked]
    }

    pub(super) fn refresh_liked(&mut self) {
        // The songs played show which are liked, with a heart.
        self.refresh_where(|source| matches!(source, Source::Library | Source::Played) || source.is_liked());
    }

    /// A new song on the station playing: it goes at the top of the songs played.
    pub(super) fn record_played(&mut self, title: &str) -> Vec<Command> {
        let Some(now) = &self.now else { return Vec::new() };
        if !self.library.heard(&now.station, title, self.now_unix) {
            return Vec::new();
        }
        self.refresh_where(|source| *source == Source::Played);
        vec![Command::SavePlayed]
    }

    /// `c`: the QR picker, which takes stations from the playlist to your phone. The
    /// first [`SHARE_MOST`] are ticked.
    pub(super) fn share(&mut self) {
        let count = self.library.favorites.len();
        if count == 0 {
            self.say("The playlist is empty. Press f on a station to add it, then c.".into());
            return;
        }
        self.message = None; // the picker shows what's said while it's open
        let ticked = (0..count).map(|row| row < SHARE_MOST).collect();
        self.popup = Some(Popup::Qr(Picker { ticked, table: TableState::default().with_selected(Some(0)) }));
    }

    /// The stations ticked in the QR picker, in the playlist's order.
    pub fn shared(&self) -> Vec<&StationRef> {
        let Some(Popup::Qr(picker)) = &self.popup else { return Vec::new() };
        self.library.favorites.iter().zip(&picker.ticked).filter(|&(_, &on)| on).map(|(station, _)| station).collect()
    }

    /// A key in the QR picker: ↑↓ move, space ticks and unticks; esc closes it. Other
    /// keys do nothing while it's open.
    pub(super) fn on_picker_key(&mut self, code: KeyCode) {
        let Some(Popup::Qr(picker)) = &mut self.popup else { return };
        let (row, last) = (picker.table.selected().unwrap_or(0), picker.ticked.len().saturating_sub(1));
        let to = match code {
            KeyCode::Esc | KeyCode::Enter | KeyCode::Char('q' | 'c') => {
                self.popup = None;
                return;
            }
            KeyCode::Char(' ') => return self.tick(row),
            KeyCode::Up | KeyCode::Char('k') => row.saturating_sub(1),
            KeyCode::Down | KeyCode::Char('j') => row + 1,
            KeyCode::PageUp => row.saturating_sub(PAGE),
            KeyCode::PageDown => row + PAGE,
            KeyCode::Home | KeyCode::Char('g') => 0,
            KeyCode::End | KeyCode::Char('G') => last,
            _ => return,
        };
        picker.table.select(Some(to.min(last)));
    }

    /// Ticks the station on `row` of the QR picker, or unticks it. One more than
    /// [`SHARE_MOST`] is refused.
    pub(super) fn tick(&mut self, row: usize) {
        let Some(Popup::Qr(picker)) = &mut self.popup else { return };
        let full = picker.ticked.iter().filter(|&&on| on).count() >= SHARE_MOST;
        let Some(ticked) = picker.ticked.get_mut(row) else { return };
        if !*ticked && full {
            self.say(format!("{SHARE_MOST} at most: untick one first."));
            return;
        }
        *ticked = !*ticked;
        self.message = None;
    }

    /// `o`: asks where to look the song up (Spotify, YouTube and others): the liked song
    /// under the cursor, or the one playing.
    pub(super) fn open_song_menu(&mut self) -> Vec<Command> {
        let title = match self.selected_song() {
            Some(song) => Some(song.title.clone()),
            None => self.song_playing().map(str::to_string),
        };
        let Some(title) = title else {
            self.say("No song to look up: pick a liked song, or play a station that says what's on.".into());
            return Vec::new();
        };
        self.popup = Some(Popup::SongMenu(title));
        Vec::new()
    }

    /// A key in the menu `o` opens: a service's key looks the song up there; esc closes
    /// it. Other keys do nothing while it's open.
    pub(super) fn on_song_menu_key(&mut self, key: KeyEvent) -> Vec<Command> {
        let service = match key.code {
            KeyCode::Char(ch) => Service::ALL.into_iter().find(|service| service.key() == ch.to_ascii_lowercase()),
            _ => None,
        };
        let closes = matches!(key.code, KeyCode::Esc | KeyCode::Char('q' | 'o'));
        if service.is_none() && !closes {
            return Vec::new();
        }
        let Some(Popup::SongMenu(title)) = self.popup.take() else { return Vec::new() };
        let Some(service) = service else { return Vec::new() };
        self.say(format!("Looking up “{title}” on {}…", service.name()));
        vec![Command::Run(Job::OpenSong { service, query: song_query(&title) })]
    }
}
