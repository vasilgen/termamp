//! Finder-style columns: what each column lists, and what choosing an entry opens.
//!
//! ```text
//! Library      → Countries     → Japan           → Jazz · Japan
//!   ♫ Genres       Germany        All stations      ★ Tokyo Jazz
//!   ⚑ Countries    Japan     ›    Jazz         ›      Kamakura Wave
//!   ▲ Top          ...            ...                ...
//!   # All tags
//!   ◷ Recent
//! ```
//!
//! The playlist, the songs played (or only the ones you liked) and More like this are
//! columns too, in boxes of their own.
//!
//! A column remembers its [`Source`], so it can be rebuilt when the station list
//! arrives, the playlist changes or the sort order changes.

use std::cmp::Reverse;

use ratatui::widgets::TableState;
use termamp_app::files::Song;
use termamp_core::index::{GenreRef, Index, StationRef, Streams};

/// How many stations "Top stations" lists.
pub const TOP_COUNT: usize = 500;
/// How many stations "More like this" lists.
const SIMILAR_COUNT: usize = 50;
/// How many search results to show.
pub const RESULT_LIMIT: usize = 500;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Section {
    Favorites,
    Recent,
    Liked,
    Genres,
    Countries,
    Top,
    Tags,
}

impl Section {
    /// The Library's sections, in its order. The playlist, Recent and Liked songs aren't: they have
    /// boxes of their own (Liked songs is the Played box, ticked "liked only").
    pub const ALL: [Self; 4] = [Self::Genres, Self::Countries, Self::Top, Self::Tags];

    pub fn label(self) -> &'static str {
        match self {
            Self::Favorites => "Playlist",
            Self::Recent => "Recent",
            Self::Liked => "Liked songs",
            Self::Top => "Top stations",
            Self::Countries => "Countries",
            Self::Genres => "Genres",
            Self::Tags => "All tags",
        }
    }

    pub fn icon(self) -> &'static str {
        match self {
            Self::Favorites => "★",
            Self::Recent => "◷",
            Self::Liked => "♥",
            Self::Top => "▲",
            Self::Countries => "⚑",
            Self::Genres => "♫",
            Self::Tags => "#",
        }
    }
}

/// What a column lists.
#[derive(Debug, Clone, PartialEq)]
pub enum Source {
    Library,
    Section(Section),
    /// The genres within a country.
    Country(String),
    /// The countries that have a genre (or tag).
    Genre(GenreRef),
    Stations {
        country: Option<String>,
        genre: Option<GenreRef>,
    },
    Search(String),
    /// The songs you've heard, newest first: a box over the lists.
    Played,
    /// Stations like the one playing: a box over the lists.
    Similar,
}

impl Source {
    /// The letter that gives this box the keys, underlined in its title.
    pub fn key(&self) -> Option<char> {
        match self {
            Self::Library => Some('a'),
            Self::Section(Section::Favorites) => Some('y'),
            Self::Played | Self::Section(Section::Liked) => Some('d'),
            Self::Section(Section::Recent) => Some('i'),
            Self::Similar => Some('r'),
            _ => None,
        }
    }

    pub fn is_favorites(&self) -> bool {
        *self == Self::Section(Section::Favorites)
    }

    pub fn is_liked(&self) -> bool {
        *self == Self::Section(Section::Liked)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Sort {
    /// The list's own order: popularity, best match, recency or your order.
    #[default]
    Natural,
    /// By name, and each station's streams best first.
    Name,
    /// Best stream quality first (see [`termamp_core::Station::quality`]).
    Quality,
}

impl Sort {
    pub fn next(self) -> Self {
        match self {
            Self::Natural => Self::Name,
            Self::Name => Self::Quality,
            Self::Quality => Self::Natural,
        }
    }

    /// How a list of this source is ordered.
    pub fn label(self, source: &Source) -> &'static str {
        match (self, source) {
            (Self::Name, _) => "by name",
            (Self::Quality, _) => "by quality",
            (Self::Natural, Source::Section(Section::Favorites)) => "your order",
            (Self::Natural, Source::Section(Section::Recent | Section::Liked) | Source::Played) => "latest first",
            (Self::Natural, Source::Similar) => "most alike",
            (Self::Natural, Source::Search(_)) => "best match",
            (Self::Natural, _) => "most played",
        }
    }
}

/// What a search that finds nothing says, and what to try instead.
pub fn no_match(query: &str) -> String {
    match query.strip_prefix('#') {
        Some(tag) => format!("No stations are tagged “{tag}”. Without the #, it searches their names."),
        None => format!("No stations match “{query}”. Try fewer letters, or a tag: #jazz."),
    }
}

pub fn sorted(mut stations: Vec<StationRef>, sort: Sort) -> Vec<StationRef> {
    match sort {
        Sort::Natural => {}
        Sort::Name => stations.sort_by_cached_key(|station| {
            // A station's streams side by side, best first.
            (station.station_name(), station.countrycode.clone(), Reverse(station.quality()), station.sort_name())
        }),
        // Stable: stations of the same quality stay in their natural order.
        Sort::Quality => stations.sort_by_key(|station| Reverse(station.quality())),
    }
    stations
}

#[derive(Debug, Clone, PartialEq)]
pub struct MenuItem {
    pub icon: &'static str,
    pub label: String,
    pub count: Option<usize>,
    pub opens: Source,
}

#[derive(Debug, Clone)]
pub enum Entries {
    Menu(Vec<MenuItem>),
    Stations(Vec<StationRef>),
    Songs(Vec<Song>),
}

/// Everything columns are built from.
pub struct Context<'a> {
    pub index: Option<&'a Index>,
    pub favorites: &'a [StationRef],
    pub recent: &'a [StationRef],
    pub liked: &'a [Song],
    pub played: &'a [Song],
    /// The station playing, which "More like this" goes by.
    pub playing: Option<&'a StationRef>,
    /// Most played stations from the API, until the station list is ready.
    pub api_top: &'a [StationRef],
    pub sort: Sort,
    /// Every stream, or the best of each station. Favorites and Recent list everything.
    pub streams: Streams,
    /// The middle row is on screen, with Recent: otherwise the Library lists it last.
    pub middle_row: bool,
    /// The lists are on screen: a very short window has only the player and My
    /// stations, whose empty text then doesn't point to the Library.
    pub lists: bool,
    /// Shown in columns that need the station list while it's on its way.
    pub waiting: &'a str,
}

#[derive(Debug)]
pub struct Column {
    pub source: Source,
    pub title: String,
    pub entries: Entries,
    /// Shown instead of an empty list.
    pub empty: String,
    /// Selection and scroll position.
    pub table: TableState,
}

impl Column {
    pub fn new(source: Source, context: &Context) -> Self {
        let (title, entries, empty) = build(&source, context);
        Self { source, title, entries, empty, table: TableState::default() }
    }

    pub fn len(&self) -> usize {
        match &self.entries {
            Entries::Menu(items) => items.len(),
            Entries::Stations(stations) => stations.len(),
            Entries::Songs(songs) => songs.len(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn lists_stations(&self) -> bool {
        matches!(self.entries, Entries::Stations(_))
    }

    pub fn selected(&self) -> Option<usize> {
        self.table.selected().filter(|&row| row < self.len())
    }

    pub fn station_at(&self, row: usize) -> Option<&StationRef> {
        match &self.entries {
            Entries::Stations(stations) => stations.get(row),
            Entries::Menu(_) | Entries::Songs(_) => None,
        }
    }

    pub fn song_at(&self, row: usize) -> Option<&Song> {
        match &self.entries {
            Entries::Songs(songs) => songs.get(row),
            Entries::Menu(_) | Entries::Stations(_) => None,
        }
    }

    pub fn selected_station(&self) -> Option<&StationRef> {
        self.station_at(self.selected()?)
    }

    pub fn selected_item(&self) -> Option<&MenuItem> {
        match &self.entries {
            Entries::Menu(items) => items.get(self.selected()?),
            Entries::Stations(_) | Entries::Songs(_) => None,
        }
    }

    /// Identifies an entry across rebuilds: the station id or the menu label.
    fn key(&self, row: usize) -> Option<&str> {
        match &self.entries {
            Entries::Menu(items) => items.get(row).map(|item| item.label.as_str()),
            Entries::Stations(stations) => stations.get(row).map(|station| station.stationuuid.as_str()),
            Entries::Songs(songs) => songs.get(row).map(|song| song.title.as_str()),
        }
    }

    fn position(&self, key: &str) -> Option<usize> {
        (0..self.len()).find(|&row| self.key(row) == Some(key))
    }

    /// Rebuilds from the source. The selection stays on the same entry if it's still
    /// there, otherwise on the same row.
    pub fn rebuild(&mut self, context: &Context) {
        let (title, entries, empty) = build(&self.source, context);
        self.set_entries(entries);
        self.title = title;
        self.empty = empty;
    }

    /// Replaces the entries, keeping the selection like [`Column::rebuild`].
    pub fn set_entries(&mut self, entries: Entries) {
        let old_row = self.table.selected();
        let old_key = old_row.and_then(|row| self.key(row)).map(str::to_string);
        self.entries = entries;
        if let Some(old_row) = old_row {
            let row = old_key.and_then(|key| self.position(&key)).unwrap_or(old_row);
            self.table.select((!self.is_empty()).then(|| row.min(self.len() - 1)));
        }
    }

    /// Re-sorts a station list in place (for lists that can't be rebuilt, like API
    /// search results).
    pub fn resort(&mut self, natural: &[StationRef], sort: Sort) {
        self.set_entries(Entries::Stations(sorted(natural.to_vec(), sort)));
    }
}

fn build(source: &Source, context: &Context) -> (String, Entries, String) {
    let index = context.index;
    let streams = context.streams;
    let stations = |list: Vec<StationRef>| Entries::Stations(sorted(list, context.sort));
    let waiting = || (Entries::Menu(Vec::new()), context.waiting.to_string());
    let (title, (entries, empty)) = match source {
        Source::Library => ("Library".to_string(), (Entries::Menu(library(context)), String::new())),
        Source::Section(Section::Favorites) => (
            "Playlist".to_string(),
            (
                stations(context.favorites.to_vec()),
                if context.lists {
                    "Nothing here yet. Press / to search, or browse the Library (↑↓ move, → open, ⏎ play). Press f on a station to keep it here."
                } else {
                    "Nothing here yet. Press / to search, or make the window taller to browse. Press f on a station to keep it here."
                }
                .to_string(),
            ),
        ),
        Source::Section(Section::Recent) => {
            ("Recent stations".to_string(), (stations(context.recent.to_vec()), "Stations you play show up here.".to_string()))
        }
        Source::Section(Section::Liked) => (
            "Liked songs".to_string(),
            (
                Entries::Songs(context.liked.to_vec()),
                "No liked songs yet. While a song plays, press L or click the ♡ beside it.".to_string(),
            ),
        ),
        Source::Section(Section::Top) => {
            let list = index.map_or_else(|| context.api_top.to_vec(), |index| index.top(TOP_COUNT, streams));
            ("Top stations".to_string(), (stations(list), "Loading the most played stations…".to_string()))
        }
        Source::Section(Section::Countries) => (
            "Countries".to_string(),
            match index {
                Some(index) => (
                    Entries::Menu(
                        index
                            .countries(streams)
                            .into_iter()
                            .map(|country| MenuItem {
                                icon: "",
                                label: country.name,
                                count: Some(country.count),
                                opens: Source::Country(country.code),
                            })
                            .collect(),
                    ),
                    String::new(),
                ),
                None => waiting(),
            },
        ),
        Source::Section(Section::Genres) => (
            "Genres".to_string(),
            match index {
                Some(index) => (Entries::Menu(genre_items(index, None, streams)), String::new()),
                None => waiting(),
            },
        ),
        Source::Section(Section::Tags) => (
            "All tags".to_string(),
            match index {
                Some(index) => (
                    Entries::Menu(
                        index
                            .tags(streams)
                            .into_iter()
                            .map(|(tag, count)| MenuItem {
                                icon: "",
                                label: tag.to_string(),
                                count: Some(count),
                                opens: Source::Genre(GenreRef::Tag(tag.to_string())),
                            })
                            .collect(),
                    ),
                    String::new(),
                ),
                None => waiting(),
            },
        ),
        Source::Country(code) => match index {
            Some(index) => {
                let all = index.countries(streams).into_iter().find(|c| &c.code == code).map(|c| c.count);
                let mut items = vec![MenuItem {
                    icon: "",
                    label: "All stations".to_string(),
                    count: all,
                    opens: Source::Stations { country: Some(code.clone()), genre: None },
                }];
                items.extend(genre_items(index, Some(code), streams));
                (format!("{} by genre", index.country_name(code)), (Entries::Menu(items), String::new()))
            }
            None => (code.clone(), waiting()),
        },
        Source::Genre(genre) => match index {
            Some(index) => {
                let countries = index.countries_with(genre, streams);
                let mut items = vec![MenuItem {
                    icon: "",
                    label: "All countries".to_string(),
                    count: Some(countries.iter().map(|c| c.count).sum()),
                    opens: Source::Stations { country: None, genre: Some(genre.clone()) },
                }];
                items.extend(countries.into_iter().map(|country| MenuItem {
                    icon: "",
                    label: country.name,
                    count: Some(country.count),
                    opens: Source::Stations { country: Some(country.code), genre: Some(genre.clone()) },
                }));
                (format!("{} by country", index.genre_name(genre)), (Entries::Menu(items), String::new()))
            }
            None => (String::new(), waiting()),
        },
        Source::Stations { country, genre } => match index {
            Some(index) => {
                let title = match (country, genre) {
                    (Some(code), Some(genre)) => format!("{} · {}", index.genre_name(genre), index.country_name(code)),
                    (Some(code), None) => index.country_name(code),
                    (None, Some(genre)) => index.genre_name(genre),
                    (None, None) => "All stations".to_string(),
                };
                let list = index.browse(country.as_deref(), genre.as_ref(), streams);
                (title, (stations(list), "No stations here.".to_string()))
            }
            None => (String::new(), (Entries::Stations(Vec::new()), context.waiting.to_string())),
        },
        Source::Search(query) => {
            let list = index.map(|index| index.search(query, RESULT_LIMIT, streams)).unwrap_or_default();
            (format!("“{query}”"), (stations(list), no_match(query)))
        }
        Source::Played => (
            "Played songs".to_string(),
            (Entries::Songs(context.played.to_vec()), "The songs you hear show here, newest first.".to_string()),
        ),
        Source::Similar => match (context.playing, index) {
            (None, _) => (
                "More like this".to_string(),
                (stations(Vec::new()), "Play a station to see more like it.".to_string()),
            ),
            (Some(playing), None) => (format!("More like {}", playing.display_name()), waiting()),
            (Some(playing), Some(index)) => (
                format!("More like {}", playing.display_name()),
                (
                    stations(index.similar(playing, SIMILAR_COUNT, streams)),
                    "No other stations share its tags.".to_string(),
                ),
            ),
        },
    };
    (title, entries, empty)
}

fn library(context: &Context) -> Vec<MenuItem> {
    let index = context.index;
    Section::ALL
        .into_iter()
        .chain((!context.middle_row).then_some(Section::Recent))
        .map(|section| MenuItem {
            icon: section.icon(),
            label: section.label().to_string(),
            count: match section {
                Section::Favorites | Section::Liked => None,
                Section::Recent => Some(context.recent.len()),
                Section::Top => match index {
                    Some(index) => Some(index.count(context.streams).min(TOP_COUNT)),
                    None => (!context.api_top.is_empty()).then_some(context.api_top.len()),
                },
                Section::Countries => index.map(|index| index.countries(context.streams).len()),
                Section::Genres => index.map(|index| index.genre_counts(None, context.streams).len()),
                Section::Tags => index.map(|index| index.tags(context.streams).len()),
            },
            opens: Source::Section(section),
        })
        .collect()
}

fn genre_items(index: &Index, country: Option<&str>, streams: Streams) -> Vec<MenuItem> {
    index
        .genre_counts(country, streams)
        .into_iter()
        .map(|(id, count)| {
            let genre = GenreRef::Genre(id);
            MenuItem {
                icon: "",
                label: index.genre_name(&genre),
                count: Some(count),
                // From Genres: which countries have it. From a country: its stations.
                opens: match country {
                    None => Source::Genre(genre),
                    Some(code) => Source::Stations { country: Some(code.to_string()), genre: Some(genre) },
                },
            }
        })
        .collect()
}
