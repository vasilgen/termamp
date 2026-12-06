//! Your stations and songs: favorites in your order, the stations played lately, the
//! songs you liked and the songs you've heard. Saving them is the app's job (see
//! [`crate::files`]); this keeps the lists right.

use std::collections::HashSet;
use std::sync::Arc;

use termamp_core::Station;
use termamp_core::index::{Index, StationRef};

use crate::files::Song;

const RECENT_LIMIT: usize = 50;
/// How many of the songs played the app remembers.
const PLAYED_LIMIT: usize = 100;

#[derive(Default)]
pub struct Library {
    pub favorites: Vec<StationRef>,
    favorite_ids: HashSet<String>,
    /// The stations played lately, the last first.
    pub recent: Vec<StationRef>,
    /// Songs you liked, newest first.
    pub liked: Vec<Song>,
    /// The songs you've heard, newest first, each once.
    pub played: Vec<Song>,
    /// The last favorite or liked song removed, for undo.
    removed: Option<Removed>,
}

/// Something removed, and where it was, for undo.
#[derive(Debug, Clone)]
enum Removed {
    Favorite(usize, StationRef),
    Song(usize, Song),
}

/// What [`Library::undo`] did.
#[derive(Debug, Clone, PartialEq)]
pub enum Undone {
    /// Nothing was removed.
    Nothing,
    /// It's back already (added again since).
    AlreadyBack,
    Favorite(StationRef),
    Song(Song),
}

impl Library {
    pub fn new(favorites: Vec<Station>, recent: Vec<Station>, liked: Vec<Song>, played: Vec<Song>) -> Self {
        let favorites: Vec<StationRef> = favorites.into_iter().map(Arc::new).collect();
        Self {
            favorite_ids: favorites.iter().map(|s| s.stationuuid.clone()).collect(),
            favorites,
            recent: recent.into_iter().map(Arc::new).collect(),
            liked,
            played,
            removed: None,
        }
    }

    pub fn is_favorite(&self, uuid: &str) -> bool {
        self.favorite_ids.contains(uuid)
    }

    pub fn is_liked(&self, title: &str) -> bool {
        self.liked.iter().any(|song| song.is(title))
    }

    /// Adds a station to favorites, at the end, or removes it. True when it was added.
    pub fn toggle_favorite(&mut self, station: StationRef) -> bool {
        if let Some(position) = self.favorites.iter().position(|s| s.stationuuid == station.stationuuid) {
            let removed = self.favorites.remove(position);
            self.favorite_ids.remove(&removed.stationuuid);
            self.removed = Some(Removed::Favorite(position, removed));
            false
        } else {
            self.favorite_ids.insert(station.stationuuid.clone());
            self.favorites.push(station);
            true
        }
    }

    /// Moves the favorite in row `row` by `by` rows. False if it can't go there.
    pub fn move_favorite(&mut self, row: usize, by: isize) -> bool {
        let Some(target) = row.checked_add_signed(by).filter(|&target| target < self.favorites.len()) else {
            return false;
        };
        self.favorites.swap(row, target);
        true
    }

    /// Likes a song: it goes first in the liked songs.
    pub fn like(&mut self, song: Song) {
        self.liked.insert(0, song);
    }

    /// Unlikes a song, which undo can bring back. Returns it, if it was liked.
    pub fn unlike(&mut self, title: &str) -> Option<Song> {
        let position = self.liked.iter().position(|song| song.is(title))?;
        let song = self.liked.remove(position);
        self.removed = Some(Removed::Song(position, song.clone()));
        Some(song)
    }

    /// Puts back the favorite or liked song removed last, where it was.
    pub fn undo(&mut self) -> Undone {
        match self.removed.take() {
            None => Undone::Nothing,
            Some(Removed::Song(_, song)) if self.is_liked(&song.title) => Undone::AlreadyBack,
            Some(Removed::Favorite(_, station)) if self.is_favorite(&station.stationuuid) => Undone::AlreadyBack,
            Some(Removed::Song(position, song)) => {
                self.liked.insert(position.min(self.liked.len()), song.clone());
                Undone::Song(song)
            }
            Some(Removed::Favorite(position, station)) => {
                self.favorite_ids.insert(station.stationuuid.clone());
                self.favorites.insert(position.min(self.favorites.len()), station.clone());
                Undone::Favorite(station)
            }
        }
    }

    /// A station starts playing: it goes first in Recent.
    pub fn played_station(&mut self, station: &StationRef) {
        self.recent.retain(|s| s.stationuuid != station.stationuuid);
        self.recent.insert(0, station.clone());
        self.recent.truncate(RECENT_LIMIT);
    }

    /// A new song on `station`: it goes first in the songs played. Each song is there
    /// once: one already there moves to the top instead (back on a station still playing
    /// it, or on another stream of it), and one on top stays as it is (stations repeat
    /// the title). Not the station's own name, which some send between songs. True if
    /// the list changed.
    pub fn heard(&mut self, station: &Station, title: &str, at: i64) -> bool {
        let title = title.trim();
        let on_top = self.played.first().is_some_and(|last| last.is(title));
        if title.is_empty() || on_top || title.eq_ignore_ascii_case(station.display_name().trim()) {
            return false;
        }
        self.played.retain(|song| !song.is(title));
        self.played.insert(0, Song::on(station, title, at));
        self.played.truncate(PLAYED_LIMIT);
        true
    }

    /// Stations change their stream addresses: takes favorites' from a fresh station list.
    /// True if any changed.
    pub fn refresh_favorites(&mut self, index: &Index) -> bool {
        let mut changed = false;
        for favorite in &mut self.favorites {
            if let Some(fresh) = index.find(&favorite.stationuuid)
                && (fresh.stream_url() != favorite.stream_url() || fresh.name != favorite.name)
            {
                *favorite = Arc::clone(fresh);
                changed = true;
            }
        }
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn station(name: &str) -> Station {
        Station { stationuuid: name.into(), name: name.into(), ..Default::default() }
    }

    #[test]
    fn removes_and_restores_favorites_and_songs() {
        let mut library = Library::new(vec![station("a"), station("b")], Vec::new(), Vec::new(), Vec::new());
        assert_eq!(library.undo(), Undone::Nothing);
        assert!(!library.toggle_favorite(Arc::new(station("a"))), "removed");
        assert!(!library.is_favorite("a"));
        assert!(matches!(library.undo(), Undone::Favorite(s) if s.name == "a"));
        assert_eq!(library.favorites[0].name, "a", "back where it was");

        library.like(Song::on(&station("a"), "Air - Alpha", 1));
        assert!(library.unlike("air - alpha").is_some());
        library.like(Song::on(&station("a"), "Air - Alpha", 2));
        assert_eq!(library.undo(), Undone::AlreadyBack, "liked again since");
    }

    #[test]
    fn keeps_each_song_heard_once() {
        let mut library = Library::default();
        let fip = station("FIP");
        assert!(library.heard(&fip, "Air - Alpha", 1));
        assert!(!library.heard(&fip, "air - alpha ", 2), "the same song on top stays");
        assert!(!library.heard(&fip, "FIP", 3), "not the station's own name");
        assert!(library.heard(&fip, "Clinic - Energies", 4));
        assert!(library.heard(&fip, "Air - Alpha", 5), "back to the top");
        let titles: Vec<&str> = library.played.iter().map(|song| song.title.as_str()).collect();
        assert_eq!(titles, ["Air - Alpha", "Clinic - Energies"]);
    }
}
