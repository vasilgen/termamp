//! Favorites and songs: adding, removing, undo and reordering; liking songs and
//! looking them up.

use termamp_app::files::Song;
use termamp_app::library::Undone;
use termamp_core::index::{StationRef, Streams};

use crate::lists::browse::{Column, Section, Sort, Source};
use crate::state::{Command, MINE, Pane, State, thousands};

impl State {
    pub(crate) fn toggle_favorite(&mut self, station: StationRef) -> Vec<Command> {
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

    pub(crate) fn undo_remove(&mut self) -> Vec<Command> {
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
    pub(crate) fn move_favorite(&mut self, by: isize) -> Vec<Command> {
        let in_favorites = self.focused().is_some_and(|column| column.source.is_favorites());
        if !in_favorites || self.lists.sort != Sort::Natural {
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
    pub(crate) fn play_favorite(&mut self, number: usize) -> Vec<Command> {
        let Some(station) = self.library.favorites.get(number).cloned() else {
            self.say(format!("There's no station {} in the playlist yet. Press f on a station to add it.", number + 1));
            return Vec::new();
        };
        if let Some(column) = self.lists.boxes.get(MINE)
            && let Some(row) = (0..column.len())
                .find(|&row| column.station_at(row).is_some_and(|s| s.stationuuid == station.stationuuid))
        {
            self.select_in(Pane::Box(MINE), row);
        }
        self.play(station)
    }

    pub(crate) fn cycle_sort(&mut self) {
        self.lists.sort = self.lists.sort.next();
        self.refresh_where(|source| {
            !matches!(
                source,
                Source::Library
                    | Source::Section(Section::Countries | Section::Genres | Section::Tags)
                    | Source::Country(_)
                    | Source::Genre(_)
            )
        });
        let label = self.focused().map_or("", |column| self.lists.sort.label(&column.source));
        self.say(format!("Sorted {label}."));
    }

    /// Every stream of each station, or only the best one.
    pub(crate) fn toggle_best_streams(&mut self) -> Vec<Command> {
        self.lists.best_streams = !self.lists.best_streams;
        self.refresh();
        if let Some(results) = &mut self.search.results
            && self.index.is_none()
        {
            // Online results (before the station list is ready) can't be grouped.
            results.resort(&self.search.online, self.lists.sort);
        }
        let hidden = self.index.as_ref().map(|index| index.count(Streams::All) - index.count(self.streams()));
        self.say(match (self.lists.best_streams, hidden) {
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

    /// The song under the cursor, in Liked songs or the songs played.
    pub(crate) fn selected_song(&self) -> Option<&Song> {
        let column = self.focused()?;
        column.song_at(column.selected()?)
    }

    /// The song on air, with its station: what the heart beside it likes.
    pub(crate) fn song_on_air(&self) -> Option<Song> {
        let station = self.player.station()?;
        self.player.song().map(|title| Song::on(station, title, self.now_unix))
    }

    /// Likes the song, or unlikes it if it's liked already.
    pub(crate) fn toggle_like(&mut self, song: Option<Song>) -> Vec<Command> {
        let Some(song) = song else {
            self.say("No song to like: this station doesn't say what's playing.".into());
            return Vec::new();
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

    pub(crate) fn unlike(&mut self, title: &str) -> Vec<Command> {
        let Some(song) = self.library.unlike(title) else { return Vec::new() };
        self.say(format!("Unliked “{}”. Press u to undo.", song.title));
        self.refresh_liked();
        vec![Command::SaveLiked]
    }

    pub(crate) fn refresh_liked(&mut self) {
        // The songs played show which are liked, with a heart.
        self.refresh_where(|source| matches!(source, Source::Library | Source::Played) || source.is_liked());
    }

    /// A new song on the station playing: it goes at the top of the songs played.
    pub(crate) fn record_played(&mut self, title: &str) -> Vec<Command> {
        let Some(now) = &self.player.now else { return Vec::new() };
        if !self.library.heard(&now.station, title, self.now_unix) {
            return Vec::new();
        }
        self.refresh_where(|source| *source == Source::Played);
        vec![Command::SavePlayed]
    }
}
