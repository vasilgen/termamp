//! The local copy of the whole directory: every working station, with lookups for
//! browsing by country and genre, and fuzzy search by name.
//!
//! radio-browser can't answer "which countries have jazz?", and fetching a big country
//! live is slow (the USA has about 12,000 stations). So the app downloads everything
//! once (about 38 MB of CSV), keeps a slim copy on disk, and refreshes it weekly.
//!
//! Many stations are listed several times, once per stream (64k AAC, 128k MP3, FLAC…).
//! The index groups those (see [`Station::same_station_key`]) so lists can show only
//! the best stream of each station: see [`Streams`].

use std::collections::{HashMap, HashSet};
use std::fs;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::Path;
use std::sync::Arc;

use anyhow::{Context, Result};
use nucleo_matcher::pattern::{AtomKind, CaseMatching, Normalization, Pattern};
use nucleo_matcher::{Config, Matcher, Utf32Str};
use serde::{Deserialize, Serialize};

use crate::Station;
use crate::files::write_atomically;
use crate::genres::Genres;
use crate::station::short_country;
use crate::weather::Place;

/// A station, shared: lists hold these instead of copies. Cloning one only counts
/// another owner ([`Arc`]), and they can go to other threads.
pub type StationRef = Arc<Station>;

/// Which streams lists include.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Streams {
    /// Every stream, as the directory lists them.
    #[default]
    All,
    /// Only the best stream of each station (see [`Station::quality`]).
    Best,
    /// The best stream that plays without ffmpeg, where a station has one.
    BestWithoutFfmpeg,
}

/// In "More like this", a shared tag that names a genre counts this many times as
/// much as another ("80s" says more than "national")…
const GENRE_WEIGHT: f32 = 3.0;
/// …and a station in the same language counts this much more: radio is talk too.
const SAME_LANGUAGE: f32 = 1.5;

/// Local radio: stations this near your city come before the rest of the country.
const NEAR_KM: f64 = 50.0;

/// Good stations to begin with, by genre: see [`Index::recommend`].
const FIRST_STATIONS: &str = include_str!("../assets/first-stations.txt");

/// A tag, and the stations that have it (their positions).
type Tag = (String, Vec<u32>);

/// `group_of` for stations listed only once.
const SINGLE: u32 = u32::MAX;

/// A genre from the curated list, or any raw tag.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum GenreRef {
    Genre(u16),
    Tag(String),
}

/// A station recommended to a new user, and which of their wishes it's for: a genre, or
/// local radio. The number only tells the wishes apart.
#[derive(Debug, Clone)]
pub struct Suggestion {
    pub station: StationRef,
    pub wish: usize,
}

/// Where a station is, exactly or roughly.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Location {
    pub latitude: f64,
    pub longitude: f64,
    /// False when it's a guess: the middle of the stations in the same region or
    /// country that have coordinates (most stations don't).
    pub exact: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Country {
    /// ISO code, e.g. `"JP"`. Empty for stations without a country.
    pub code: String,
    pub name: String,
    pub count: usize,
}

pub struct Index {
    /// Most played first. Every list below holds positions in here, in this order, so
    /// any subset is already sorted by popularity.
    stations: Vec<StationRef>,
    genres: Genres,
    station_genres: Vec<Box<[u16]>>,
    genre_members: Vec<Vec<u32>>,
    by_country: HashMap<String, Vec<u32>>,
    countries: Vec<Country>,
    /// Tags used by at least two stations, most used first.
    tags: Vec<Tag>,
    tag_lookup: HashMap<String, usize>,
    by_uuid: HashMap<String, u32>,
    /// Stations listed more than once, one entry per stream: best first.
    groups: Vec<Box<[u32]>>,
    /// Each station's group, or [`SINGLE`].
    group_of: Vec<u32>,
    /// Each group's best stream that plays without ffmpeg (the best one if none does).
    best_without_ffmpeg: Vec<u32>,
    /// Typical coordinates for a country (`"JP"`) or a region in it (`"JP|kanagawa"`).
    regions: HashMap<String, (f64, f64)>,
    /// When the stations were downloaded (Unix seconds).
    pub fetched_at: u64,
}

impl Index {
    /// Builds the index from the whole directory (or the copy saved on disk).
    pub fn build(mut stations: Vec<Station>, genres: Genres, fetched_at: u64) -> Self {
        // Most played first: every list below holds positions in this order.
        stations.sort_by_key(|station| std::cmp::Reverse(station.clickcount));
        let by_uuid = drop_repeats(&mut stations);
        let (station_genres, genre_members) = sort_into_genres(&stations, &genres);
        let (by_country, countries) = sort_into_countries(&stations);
        let (tags, tag_lookup) = sort_into_tags(&stations);
        let (groups, group_of, best_without_ffmpeg) = group_streams(&stations);
        let regions = typical_coordinates(&stations);
        Self {
            stations: stations.into_iter().map(Arc::new).collect(),
            genres,
            station_genres,
            genre_members,
            by_country,
            countries,
            tags,
            tag_lookup,
            by_uuid,
            groups,
            group_of,
            best_without_ffmpeg,
            regions,
            fetched_at,
        }
    }

    /// Where a station is: its own coordinates, or a guess from the stations near it.
    pub fn location(&self, station: &Station) -> Option<Location> {
        if let Some((latitude, longitude)) = station.coordinates() {
            return Some(Location { latitude, longitude, exact: true });
        }
        let country = station.countrycode.trim().to_uppercase();
        let region = format!("{country}|{}", station.state.trim().to_lowercase());
        let &(latitude, longitude) = self.regions.get(&region).or_else(|| self.regions.get(&country))?;
        Some(Location { latitude, longitude, exact: false })
    }

    /// Whether lists that use `streams` include the station at `position`.
    fn shows(&self, position: u32, streams: Streams) -> bool {
        let group = self.group_of[position as usize];
        group == SINGLE
            || match streams {
                Streams::All => true,
                Streams::Best => self.groups[group as usize][0] == position,
                Streams::BestWithoutFfmpeg => self.best_without_ffmpeg[group as usize] == position,
            }
    }

    /// How many entries lists that use `streams` have in all.
    pub fn count(&self, streams: Streams) -> usize {
        match streams {
            Streams::All => self.stations.len(),
            _ => self.stations.len() - self.groups.iter().map(|group| group.len() - 1).sum::<usize>(),
        }
    }

    /// Stations like this one: those that share its tags. A shared tag counts more the
    /// fewer stations have it, and more if it names a genre; a station with many tags
    /// matches many by chance, so it counts less; and one in the same language more.
    /// The most played first among equals. Not the station itself, its other streams
    /// or others of its name, and one station per website, not this one's: other
    /// stations, not one broadcaster's channels.
    pub fn similar(&self, station: &Station, limit: usize, streams: Streams) -> Vec<StationRef> {
        // 1. Every station that shares a tag, with a score: rarer tags say more ("80s"
        // more than "music"), and genres most.
        let mut scores: HashMap<u32, f32> = HashMap::new();
        for tag in station.describing_tags() {
            let Some(&i) = self.tag_lookup.get(&tag) else { continue };
            let members = &self.tags[i].1;
            let mut weight = 1.0 / (members.len() as f32).ln_1p();
            if self.genres.has_tag(&tag) {
                weight *= GENRE_WEIGHT;
            }
            for &position in members {
                *scores.entry(position).or_default() += weight;
            }
        }

        // 2. Not the station itself or its other streams. A station with many tags
        // matches many by chance, so it counts less; one in the same language, more.
        let own = self.by_uuid.get(&station.stationuuid).copied();
        let own_group = own.map(|p| self.group_of[p as usize]).filter(|&group| group != SINGLE);
        let languages: Vec<String> = station.languages().collect();
        let mut found: Vec<(f32, u32)> = Vec::new();
        for (position, score) in scores {
            let other_stream = own_group.is_some() && Some(self.group_of[position as usize]) == own_group;
            if Some(position) == own || other_stream || !self.shows(position, streams) {
                continue;
            }
            let other = &self.stations[position as usize];
            let tags = other.tags.split(',').filter(|tag| !tag.trim().is_empty()).count().max(1);
            let mut score = score / (tags as f32).sqrt();
            if other.languages().any(|language| languages.contains(&language)) {
                score *= SAME_LANGUAGE;
            }
            found.push((score, position));
        }
        // The highest scores first; among equals the most played (positions are in
        // that order).
        found.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));

        // 3. Other stations, not one broadcaster's channels: none of the same name or
        // from its website, and one per website.
        let name = station.station_name();
        let others = found.into_iter().map(|(_, position)| position);
        let others = others.filter(|&position| self.stations[position as usize].station_name() != name);
        self.one_per_website(others, station.website(), limit)
    }

    /// The first `limit` of `positions`, one station per website, and none from `not_from`.
    fn one_per_website(
        &self,
        positions: impl Iterator<Item = u32>,
        not_from: Option<String>,
        limit: usize,
    ) -> Vec<StationRef> {
        let mut websites: HashSet<String> = not_from.into_iter().collect();
        // `insert` says false when the website is there already.
        let new = |&position: &u32| self.stations[position as usize].website().is_none_or(|site| websites.insert(site));
        self.pick(positions.filter(new).take(limit))
    }

    /// Stations to begin with, for someone who likes these `genres` (by name), and local
    /// ones from their `country` if it's given, near their `city` first if that is too: some
    /// of each, in turn. The local ones come second, so they're there however many genres
    /// there are. Those chosen by hand come first, in another order for each user, then the
    /// most played. With no wishes, or none to be found, any of them. Only stations that
    /// play without ffmpeg, so they play right away.
    pub fn recommend(
        &self,
        genres: &[&str],
        country: Option<&str>,
        city: Option<&Place>,
        limit: usize,
    ) -> Vec<Suggestion> {
        let mut lists: Vec<Vec<u32>> = Vec::new();
        let mut chosen = HashSet::new();
        for (genre, members) in self.genres.list.iter().zip(&self.genre_members) {
            if genres.contains(&genre.name.as_str()) {
                // The most played, but one with sixty tags isn't about any of them: its
                // plays count for as much as its tags are this genre's.
                let mut members = members.clone();
                members.sort_by_cached_key(|&position| {
                    let station = &self.stations[position as usize];
                    let tags: Vec<String> = station.tag_list().collect();
                    let of_genre = tags.iter().filter(|tag| genre.tags.contains(tag)).count() as i64;
                    std::cmp::Reverse(station.clickcount * 100 * of_genre / tags.len() as i64)
                });
                let mut list = self.first_stations(Some(&genre.name));
                chosen.extend(list.iter().copied());
                list.append(&mut members);
                lists.push(list);
            }
        }
        if let Some(mut local) = country.and_then(|code| self.by_country.get(code)).cloned() {
            // Near you first, and there and elsewhere the ones for the genres you like.
            local.sort_by_cached_key(|position| {
                let far = city.is_some_and(|city| !is_near(&self.stations[*position as usize], city));
                (far, !chosen.contains(position))
            });
            lists.insert(lists.len().min(1), local);
        }
        let found = self.best_in_turn(&lists, limit);
        if !found.is_empty() {
            return found;
        }
        let mut any = self.first_stations(None);
        any.extend(0..self.stations.len() as u32);
        self.best_in_turn(&[any], limit)
    }

    /// The stations chosen by hand for a genre, or for all of them, that the directory still
    /// has. Mixed by when the station list was downloaded: another order for each user, but
    /// the same one when they go back a step in the introduction.
    fn first_stations(&self, genre: Option<&str>) -> Vec<u32> {
        let lines = FIRST_STATIONS.lines().filter_map(|line| line.split_once(" | "));
        let mut found: Vec<u32> = lines
            .filter(|(of, _)| genre.is_none_or(|genre| genre == *of))
            .filter_map(|(_, station)| self.by_uuid.get(station.split(' ').next()?).copied())
            .collect();
        found.sort_by_cached_key(|position| {
            let mut hasher = DefaultHasher::new();
            (self.fetched_at, position).hash(&mut hasher);
            hasher.finish()
        });
        found
    }

    /// The first of each of `lists`, then the next of each, and so on, up to `limit`: each
    /// station once, one per website, and only those that play without ffmpeg.
    fn best_in_turn(&self, lists: &[Vec<u32>], limit: usize) -> Vec<Suggestion> {
        let mut lists: Vec<_> = lists.iter().map(|list| list.iter().copied()).collect();
        let (mut seen, mut websites) = (HashSet::new(), HashSet::new());
        let mut fits = |&position: &u32| {
            let station = &self.stations[position as usize];
            // `insert` says false when it's there already.
            !station.likely_needs_ffmpeg()
                && seen.insert(position)
                && station.website().is_none_or(|site| websites.insert(site))
        };
        let mut found = Vec::new();
        loop {
            let before = found.len();
            for (wish, list) in lists.iter_mut().enumerate() {
                let next = list.find(&mut fits).map(|position| Arc::clone(&self.stations[position as usize]));
                found.extend(next.map(|station| Suggestion { station, wish }));
            }
            if found.len() == before || found.len() >= limit {
                found.truncate(limit);
                return found;
            }
        }
    }

    pub fn genres(&self) -> &Genres {
        &self.genres
    }

    pub fn find(&self, uuid: &str) -> Option<&StationRef> {
        self.by_uuid.get(uuid).map(|&i| &self.stations[i as usize])
    }

    /// The most played stations.
    pub fn top(&self, count: usize, streams: Streams) -> Vec<StationRef> {
        self.pick((0..self.stations.len() as u32).filter(|&p| self.shows(p, streams)).take(count))
    }

    fn pick(&self, positions: impl Iterator<Item = u32>) -> Vec<StationRef> {
        positions.map(|p| Arc::clone(&self.stations[p as usize])).collect()
    }

    /// All countries, alphabetical, with how many entries each has.
    pub fn countries(&self, streams: Streams) -> Vec<Country> {
        if streams == Streams::All {
            return self.countries.clone();
        }
        self.countries
            .iter()
            .map(|country| {
                let members = self.by_country.get(&country.code).map_or(&[][..], Vec::as_slice);
                Country { count: members.iter().filter(|&&p| self.shows(p, streams)).count(), ..country.clone() }
            })
            .collect()
    }

    /// The countries `typed` finds, by a part of their name or their short name ("USA"):
    /// those that start with it first, then those with the most stations. All of them,
    /// alphabetical, when nothing is typed.
    pub fn find_countries(&self, typed: &str) -> Vec<&Country> {
        let (pattern, start) = (words_pattern(typed), typed.trim().to_lowercase());
        let mut matcher = Matcher::new(Config::DEFAULT);
        let mut buffer = Vec::new();
        let mut found: Vec<(bool, &Country)> = Vec::new();
        for country in self.countries.iter().filter(|country| !country.code.is_empty()) {
            let names = [country.name.as_str(), short_country(&country.code).unwrap_or_default()];
            if names.iter().any(|name| pattern.score(Utf32Str::new(name, &mut buffer), &mut matcher).is_some()) {
                found.push((names.iter().any(|name| name.to_lowercase().starts_with(&start)), country));
            }
        }
        if !start.is_empty() {
            found.sort_by_key(|&(starts, country)| std::cmp::Reverse((starts, country.count)));
        }
        found.into_iter().map(|(_, country)| country).collect()
    }

    pub fn country_name(&self, code: &str) -> String {
        self.countries.iter().find(|c| c.code == code).map_or_else(|| code.to_string(), |c| c.name.clone())
    }

    pub fn genre_name(&self, genre: &GenreRef) -> String {
        match genre {
            GenreRef::Genre(id) => self.genres.list.get(usize::from(*id)).map_or("?".into(), |g| g.name.clone()),
            GenreRef::Tag(tag) => tag.clone(),
        }
    }

    /// Tags used by at least two stations, with counts, most used first.
    pub fn tags(&self, streams: Streams) -> Vec<(&str, usize)> {
        self.tags
            .iter()
            .map(|(tag, members)| {
                let count = match streams {
                    Streams::All => members.len(),
                    _ => members.iter().filter(|&&p| self.shows(p, streams)).count(),
                };
                (tag.as_str(), count)
            })
            .collect()
    }

    fn members(&self, genre: &GenreRef) -> &[u32] {
        match genre {
            GenreRef::Genre(id) => self.genre_members.get(usize::from(*id)).map_or(&[], Vec::as_slice),
            GenreRef::Tag(tag) => self.tag_lookup.get(tag).map_or(&[], |&i| self.tags[i].1.as_slice()),
        }
    }

    /// Curated genres with how many stations each has, in list order. Only genres with
    /// stations. `country` limits the count to one country.
    pub fn genre_counts(&self, country: Option<&str>, streams: Streams) -> Vec<(u16, usize)> {
        let mut counts = vec![0usize; self.genres.list.len()];
        match country {
            None => {
                for (id, members) in self.genre_members.iter().enumerate() {
                    counts[id] = members.iter().filter(|&&p| self.shows(p, streams)).count();
                }
            }
            Some(code) => {
                let members = self.by_country.get(code).map_or(&[][..], Vec::as_slice);
                for &position in members.iter().filter(|&&p| self.shows(p, streams)) {
                    for &id in &self.station_genres[position as usize] {
                        counts[usize::from(id)] += 1;
                    }
                }
            }
        }
        counts.into_iter().enumerate().filter(|&(_, n)| n > 0).map(|(id, n)| (id as u16, n)).collect()
    }

    /// Countries that have stations in `genre`, alphabetical, with counts.
    pub fn countries_with(&self, genre: &GenreRef, streams: Streams) -> Vec<Country> {
        let mut counts: HashMap<String, usize> = HashMap::new();
        for &position in self.members(genre).iter().filter(|&&p| self.shows(p, streams)) {
            *counts.entry(self.stations[position as usize].countrycode.trim().to_uppercase()).or_default() += 1;
        }
        self.countries
            .iter()
            .filter_map(|country| Some(Country { count: *counts.get(&country.code)?, ..country.clone() }))
            .collect()
    }

    /// Stations in a country and/or genre, most played first.
    pub fn browse(&self, country: Option<&str>, genre: Option<&GenreRef>, streams: Streams) -> Vec<StationRef> {
        let shown = |p: &u32| self.shows(*p, streams);
        match (country, genre) {
            (None, None) => self.pick((0..self.stations.len() as u32).filter(shown)),
            (Some(code), None) => self.pick(self.by_country.get(code).into_iter().flatten().copied().filter(shown)),
            (None, Some(genre)) => self.pick(self.members(genre).iter().copied().filter(shown)),
            (Some(code), Some(genre)) => self.pick(
                self.members(genre)
                    .iter()
                    .copied()
                    .filter(shown)
                    .filter(|&p| self.stations[p as usize].countrycode.trim().eq_ignore_ascii_case(code)),
            ),
        }
    }

    /// Search on station names, best match first (popularity breaks ties): names with
    /// every word typed, or if there are none, fuzzy matches (for typos). `#text`
    /// instead finds stations with a tag containing `text`.
    pub fn search(&self, query: &str, limit: usize, streams: Streams) -> Vec<StationRef> {
        let query = query.trim();
        if let Some(tag) = query.strip_prefix('#') {
            return self.search_tags(tag, limit, streams);
        }
        if query.is_empty() {
            return Vec::new();
        }
        // The words as typed first. Fuzzy matching finds names despite typos, but on its
        // own it also finds long names that happen to have the letters in order.
        let mut scored = self.score_names(&words_pattern(query), streams);
        if scored.is_empty() {
            scored = self.score_names(&fuzzy_pattern(query), streams);
        }
        // The best matches first; among equals the most played.
        scored.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
        self.pick(scored.into_iter().take(limit).map(|(_, position)| position))
    }

    /// `#text`: stations with a tag that contains `text`, most played first.
    fn search_tags(&self, text: &str, limit: usize, streams: Streams) -> Vec<StationRef> {
        let text = text.trim().to_lowercase();
        let mut positions: Vec<u32> = Vec::new();
        for (tag, members) in &self.tags {
            if tag.contains(&text) {
                positions.extend(members);
            }
        }
        positions.sort_unstable();
        positions.dedup(); // a station with two matching tags
        self.pick(positions.into_iter().filter(|&p| self.shows(p, streams)).take(limit))
    }

    /// The stations whose names match `pattern`, with how well: (score, position).
    fn score_names(&self, pattern: &Pattern, streams: Streams) -> Vec<(u32, u32)> {
        let mut matcher = Matcher::new(Config::DEFAULT);
        let mut buffer = Vec::new(); // the matcher's scratch space, reused for each name
        let mut scored = Vec::new();
        for (position, station) in self.stations.iter().enumerate() {
            let position = position as u32;
            if !self.shows(position, streams) {
                continue;
            }
            let name = Utf32Str::new(station.display_name(), &mut buffer);
            if let Some(score) = pattern.score(name, &mut matcher) {
                scored.push((score, position));
            }
        }
        scored
    }

    /// Saves the stations to disk, safely (see [`write_atomically`]).
    pub fn save(&self, path: &Path) -> Result<()> {
        let saved = SavedRef {
            version: SAVED_VERSION,
            fetched_at: self.fetched_at,
            stations: self.stations.iter().map(AsRef::as_ref).collect(),
        };
        write_atomically(path, &serde_json::to_vec(&saved)?)
    }
}

/// Which character positions of `text` match the search `query`, for highlighting.
pub fn match_positions(query: &str, text: &str) -> Vec<usize> {
    let query = query.trim();
    if query.is_empty() || query.starts_with('#') {
        return Vec::new();
    }
    let mut matcher = Matcher::new(Config::DEFAULT);
    let mut buffer = Vec::new();
    let mut positions = Vec::new();
    // Same order as the search: the words as typed, otherwise fuzzy.
    if words_pattern(query).indices(Utf32Str::new(text, &mut buffer), &mut matcher, &mut positions).is_none() {
        positions.clear();
        fuzzy_pattern(query).indices(Utf32Str::new(text, &mut buffer), &mut matcher, &mut positions);
    }
    positions.sort_unstable();
    positions.dedup();
    positions.into_iter().map(|p| p as usize).collect()
}

/// The middle (median) coordinates of the stations that have them, per country and per
/// region within a country. Medians, so a few wrong coordinates don't pull it away.
fn typical_coordinates(stations: &[Station]) -> HashMap<String, (f64, f64)> {
    let mut points: HashMap<String, (Vec<f64>, Vec<f64>)> = HashMap::new();
    for station in stations {
        let Some((lat, long)) = station.coordinates() else { continue };
        let country = station.countrycode.trim().to_uppercase();
        if country.is_empty() {
            continue;
        }
        let state = station.state.trim().to_lowercase();
        let mut keys = vec![country.clone()];
        if !state.is_empty() {
            keys.push(format!("{country}|{state}"));
        }
        for key in keys {
            let (lats, longs) = points.entry(key).or_default();
            lats.push(lat);
            longs.push(long);
        }
    }
    let median = |values: &mut Vec<f64>| {
        values.sort_by(f64::total_cmp);
        values[values.len() / 2]
    };
    points
        .into_iter()
        // A region needs a few stations to go by; a country takes what there is.
        .filter(|(key, (lats, _))| !key.contains('|') || lats.len() >= 3)
        .map(|(key, (mut lats, mut longs))| (key, (median(&mut lats), median(&mut longs))))
        .collect()
}

/// Whether a station is local radio in `city`: by its coordinates, or, as most stations have
/// none, by its region being named after the city ("Sofia (stolitsa)").
fn is_near(station: &Station, city: &Place) -> bool {
    let Some((latitude, longitude)) = station.coordinates() else {
        return station.state.to_lowercase().contains(&city.name.to_lowercase());
    };
    // The distance over a globe (the haversine formula).
    let (from, to) = (city.latitude.to_radians(), latitude.to_radians());
    let east = (longitude - city.longitude).to_radians();
    let part = ((to - from) / 2.0).sin().powi(2) + from.cos() * to.cos() * (east / 2.0).sin().powi(2);
    2.0 * 6371.0 * part.sqrt().asin() <= NEAR_KM
}

/// Every word of the query somewhere in the name, in any order.
fn words_pattern(query: &str) -> Pattern {
    Pattern::new(query, CaseMatching::Ignore, Normalization::Smart, AtomKind::Substring)
}

/// The letters of the query in order, gaps allowed (fzf's matching).
fn fuzzy_pattern(query: &str) -> Pattern {
    Pattern::parse(query, CaseMatching::Ignore, Normalization::Smart)
}

/// Keeps the first (most played) of stations listed twice under the same id, and
/// returns where each id is.
fn drop_repeats(stations: &mut Vec<Station>) -> HashMap<String, u32> {
    let mut by_uuid = HashMap::with_capacity(stations.len());
    stations.retain(|station| {
        if by_uuid.contains_key(&station.stationuuid) {
            return false;
        }
        by_uuid.insert(station.stationuuid.clone(), by_uuid.len() as u32);
        true
    });
    by_uuid
}

/// Each station's genres, and each genre's stations.
fn sort_into_genres(stations: &[Station], genres: &Genres) -> (Vec<Box<[u16]>>, Vec<Vec<u32>>) {
    let mut station_genres = Vec::with_capacity(stations.len());
    let mut genre_members = vec![Vec::new(); genres.list.len()];
    for (position, station) in stations.iter().enumerate() {
        let ids = genres.of(station);
        for &id in &ids {
            genre_members[usize::from(id)].push(position as u32);
        }
        station_genres.push(ids.into_boxed_slice());
    }
    (station_genres, genre_members)
}

/// Each country's stations; and the countries, alphabetical, with their names and how
/// many stations each has.
fn sort_into_countries(stations: &[Station]) -> (HashMap<String, Vec<u32>>, Vec<Country>) {
    let mut by_country: HashMap<String, Vec<u32>> = HashMap::new();
    let mut names: HashMap<String, String> = HashMap::new();
    for (position, station) in stations.iter().enumerate() {
        let code = station.countrycode.trim().to_uppercase();
        names.entry(code.clone()).or_insert_with(|| station.country_name().to_string());
        by_country.entry(code).or_default().push(position as u32);
    }
    let mut countries: Vec<Country> = Vec::new();
    for (code, members) in &by_country {
        // The name the most played station gives; or the code; or neither.
        let name = match names[code].as_str() {
            "" if code.is_empty() => "Unknown country".to_string(),
            "" => code.clone(),
            name => name.to_string(),
        };
        countries.push(Country { code: code.clone(), name, count: members.len() });
    }
    countries.sort_by_key(|country| country.name.to_lowercase());
    (by_country, countries)
}

/// The tags at least two stations use, most used first, each with its stations; and
/// where each tag is in that list.
fn sort_into_tags(stations: &[Station]) -> (Vec<Tag>, HashMap<String, usize>) {
    let mut members: HashMap<String, Vec<u32>> = HashMap::new();
    for (position, station) in stations.iter().enumerate() {
        let position = position as u32;
        for tag in station.tag_list() {
            let list = members.entry(tag).or_default();
            if list.last() != Some(&position) {
                list.push(position); // a station that lists a tag twice counts once
            }
        }
    }
    let mut tags: Vec<Tag> = members.into_iter().filter(|(_, list)| list.len() >= 2).collect();
    tags.sort_by(|a, b| b.1.len().cmp(&a.1.len()).then_with(|| a.0.cmp(&b.0)));
    let lookup = tags.iter().enumerate().map(|(i, (tag, _))| (tag.clone(), i)).collect();
    (tags, lookup)
}

/// Finds stations listed more than once, one entry per stream. Returns the groups
/// (best stream first, then the more played), each station's group, and each
/// group's best stream that plays without ffmpeg.
fn group_streams(stations: &[Station]) -> (Vec<Box<[u32]>>, Vec<u32>, Vec<u32>) {
    let mut by_key: HashMap<String, Vec<u32>> = HashMap::new();
    for (position, station) in stations.iter().enumerate() {
        if let Some(key) = station.same_station_key() {
            by_key.entry(key).or_default().push(position as u32);
        }
    }
    let mut found: Vec<Vec<u32>> = by_key.into_values().filter(|members| members.len() > 1).collect();
    found.sort_unstable_by_key(|members| members[0]); // the same order every time
    let mut group_of = vec![SINGLE; stations.len()];
    let mut groups = Vec::with_capacity(found.len());
    let mut best_without_ffmpeg = Vec::with_capacity(found.len());
    for mut members in found {
        members.sort_by_key(|&p| (std::cmp::Reverse(stations[p as usize].quality()), p));
        for &p in &members {
            group_of[p as usize] = groups.len() as u32;
        }
        let native = members.iter().copied().find(|&p| !stations[p as usize].likely_needs_ffmpeg());
        best_without_ffmpeg.push(native.unwrap_or(members[0]));
        groups.push(members.into_boxed_slice());
    }
    (groups, group_of, best_without_ffmpeg)
}

/// The saved station list's format. A list in another one is downloaded again.
const SAVED_VERSION: u32 = 1;

/// The saved station list, for writing: it borrows the stations rather than copy
/// 67,000 of them. [`Saved`] is the same for reading, which owns what it reads.
#[derive(Serialize)]
struct SavedRef<'a> {
    version: u32,
    fetched_at: u64,
    stations: Vec<&'a Station>,
}

#[derive(Deserialize)]
struct Saved {
    version: u32,
    fetched_at: u64,
    stations: Vec<Station>,
}

/// Loads stations saved by [`Index::save`]: the stations and when they were fetched.
pub fn load_saved(path: &Path) -> Result<(Vec<Station>, u64)> {
    let bytes = fs::read(path).with_context(|| format!("could not read {}", path.display()))?;
    let saved: Saved = serde_json::from_slice(&bytes).context("saved station list is damaged")?;
    anyhow::ensure!(saved.version == SAVED_VERSION, "saved station list is from another version");
    Ok((saved.stations, saved.fetched_at))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn station(uuid: &str, name: &str, cc: &str, tags: &str, clicks: i64) -> Station {
        Station {
            stationuuid: uuid.into(),
            name: name.into(),
            countrycode: cc.into(),
            country: match cc {
                "JP" => "Japan".into(),
                "DE" => "Germany".into(),
                _ => String::new(),
            },
            tags: tags.into(),
            clickcount: clicks,
            ..Default::default()
        }
    }

    fn index() -> Index {
        Index::build(
            vec![
                station("1", "Tokyo Jazz", "JP", "jazz,smooth jazz", 50),
                station("2", "Berlin Jazz Radio", "DE", "jazz", 90),
                station("3", "Kamakura Wave", "JP", "ambient,chill", 70),
                station("4", "Nowhere FM", "", "pop", 10),
                station("2", "Duplicate", "DE", "jazz", 1),
            ],
            Genres::builtin(),
            0,
        )
    }

    fn names(stations: &[StationRef]) -> Vec<&str> {
        stations.iter().map(|s| s.name.as_str()).collect()
    }

    #[test]
    fn sorts_by_popularity_and_drops_duplicates() {
        let index = index();
        assert_eq!(names(&index.stations), ["Berlin Jazz Radio", "Kamakura Wave", "Tokyo Jazz", "Nowhere FM"]);
    }

    #[test]
    fn browses_by_country_and_genre() {
        let index = index();
        let jazz = GenreRef::Genre(index.genres().list.iter().position(|g| g.name == "Jazz").unwrap() as u16);
        let all = Streams::All;
        assert_eq!(names(&index.browse(Some("JP"), None, all)), ["Kamakura Wave", "Tokyo Jazz"]);
        assert_eq!(names(&index.browse(None, Some(&jazz), all)), ["Berlin Jazz Radio", "Tokyo Jazz"]);
        assert_eq!(names(&index.browse(Some("JP"), Some(&jazz), all)), ["Tokyo Jazz"]);
        let countries: Vec<(String, usize)> =
            index.countries_with(&jazz, all).into_iter().map(|c| (c.name, c.count)).collect();
        assert_eq!(countries, [("Germany".to_string(), 1), ("Japan".to_string(), 1)]);
        let in_japan: Vec<String> =
            index.genre_counts(Some("JP"), all).iter().map(|&(id, _)| index.genre_name(&GenreRef::Genre(id))).collect();
        assert_eq!(in_japan, ["Jazz", "Ambient & Chill"]);
    }

    #[test]
    fn lists_countries_including_unknown() {
        let names: Vec<String> = index().countries(Streams::All).iter().map(|c| c.name.clone()).collect();
        assert_eq!(names, ["Germany", "Japan", "Unknown country"]);
    }

    #[test]
    fn searches_fuzzily_and_by_tag() {
        let index = index();
        let all = Streams::All;
        assert_eq!(names(&index.search("kmkra", 10, all)), ["Kamakura Wave"], "typos: fuzzy");
        assert_eq!(names(&index.search("wave kama", 10, all)), ["Kamakura Wave"], "words in any order");
        assert_eq!(names(&index.search("radio", 10, all)), ["Berlin Jazz Radio"], "no fuzzy extras when words match");
        assert_eq!(match_positions("wave", "Kamakura Wave"), [9, 10, 11, 12]);
        assert_eq!(names(&index.search("jazz", 10, all))[..2], ["Berlin Jazz Radio", "Tokyo Jazz"]);
        assert_eq!(names(&index.search("#smooth", 10, all)), Vec::<&str>::new(), "single-station tags are not indexed");
        assert_eq!(names(&index.search("#jaz", 10, all)), ["Berlin Jazz Radio", "Tokyo Jazz"]);
        assert_eq!(match_positions("kwav", "Kamakura Wave"), [0, 9, 10, 11]);
    }

    #[test]
    fn finds_stations_like_one() {
        let index = Index::build(
            vec![
                station("a", "80s Drive", "US", "80s,national,music", 90),
                station("b", "National", "GB", "national,music", 80),
                station("c", "Eighties", "GB", "80s", 70),
                station("d", "Many Tags", "US", "national,music,a,b,c,d,e,f", 60),
                station("e", "Some Music", "US", "music", 50),
                station("f", "Music Too", "US", "music", 40),
                station("g", "80s Drive", "DE", "80s,national,music", 30),
            ],
            Genres::builtin(),
            0,
        );
        let drive = Arc::clone(index.find("a").unwrap());
        let similar: Vec<String> = index.similar(&drive, 10, Streams::All).iter().map(|s| s.name.clone()).collect();
        assert_eq!(similar[..2], ["Eighties", "National"], "the genre counts most: {similar:?}");
        assert_eq!(similar[2..], ["Some Music", "Music Too", "Many Tags"], "most played first; many tags count less");
        assert!(!similar.contains(&"80s Drive".to_string()), "not another of its name");
        assert_eq!(index.similar(&drive, 2, Streams::All).len(), 2);

        // The same language counts more.
        let speaks = |uuid: &str, name: &str, language: &str| Station {
            language: language.into(),
            ..station(uuid, name, "FR", "news", 50)
        };
        let index = Index::build(
            vec![
                speaks("a", "Info", "french"),
                speaks("b", "News", "english"),
                speaks("c", "Nouvelles", "French,breton"),
            ],
            Genres::builtin(),
            0,
        );
        let info = Arc::clone(index.find("a").unwrap());
        let similar: Vec<String> = index.similar(&info, 10, Streams::All).iter().map(|s| s.name.clone()).collect();
        assert_eq!(similar, ["Nouvelles", "News"]);
    }

    #[test]
    fn finds_other_stations_not_other_channels() {
        let on = |uuid: &str, name: &str, tags: &str, clicks: i64, homepage: &str| Station {
            homepage: homepage.into(),
            ..station(uuid, name, "US", tags, clicks)
        };
        let index = Index::build(
            vec![
                on("a", "Paradise Main", "eclectic,paradise", 90, "https://radioparadise.com/"),
                on("b", "Paradise Main (EU)", "eclectic,paradise", 80, "http://www.RadioParadise.com/player"),
                on("c", "Eclectic One", "eclectic", 70, "https://one.example/listen?x=1"),
                on("d", "Eclectic One Too", "eclectic", 60, "one.example"),
                on("e", "Eclectic Two", "eclectic", 50, ""),
                on("f", "Eclectic Three", "eclectic", 40, ""),
            ],
            Genres::builtin(),
            0,
        );
        let main = Arc::clone(index.find("a").unwrap());
        let similar: Vec<String> = index.similar(&main, 10, Streams::All).iter().map(|s| s.name.clone()).collect();
        assert_eq!(similar, ["Eclectic One", "Eclectic Two", "Eclectic Three"], "one per website, none of its own");
    }

    #[test]
    fn recommends_the_best_of_each_genre_in_turn() {
        let on = |uuid: &str, cc: &str, tags: &str, clicks: i64, homepage: &str| Station {
            homepage: homepage.into(),
            codec: "MP3".into(),
            ..station(uuid, uuid, cc, tags, clicks)
        };
        let index = Index::build(
            vec![
                on("Everything", "DE", "jazz,rock,pop,dance,house,hits,club,disco,rap,trance", 900, ""),
                on("Jazz One", "US", "jazz", 300, "https://jazz.example"),
                on("Jazz One Lounge", "US", "jazz", 250, "https://www.jazz.example/lounge"),
                on("Jazz Two", "FR", "jazz,smooth jazz", 200, ""),
                on("Rock One", "GB", "rock", 100, ""),
                on("Sofia", "BG", "news", 10, ""),
                Station { hls: 1, ..on("Needs ffmpeg", "BG", "rock", 800, "") },
                Station { hls: 1, ..on("Needs it too", "AD", "news", 5, "") },
            ],
            Genres::builtin(),
            0,
        );
        let picks = |genres: &[&str], country, limit| -> Vec<String> {
            index.recommend(genres, country, None, limit).iter().map(|found| found.station.name.clone()).collect()
        };
        assert_eq!(
            picks(&["Jazz", "Rock"], None, 4),
            ["Rock One", "Jazz One", "Everything", "Jazz Two"],
            "in turn; many tags count less; one per website; none that need ffmpeg"
        );
        assert_eq!(picks(&["Jazz", "Rock"], Some("BG"), 3), ["Rock One", "Sofia", "Jazz One"], "a local one second");
        assert_eq!(picks(&["Rock"], Some("GB"), 9), ["Rock One", "Everything"], "each once");
        assert_eq!(picks(&[], None, 2), ["Everything", "Jazz One"], "no wishes: the most played");
        assert_eq!(picks(&["No such genre"], Some("XX"), 1), ["Everything"]);
        let wishes: Vec<usize> =
            index.recommend(&["Jazz", "Rock"], Some("BG"), None, 9).iter().map(|found| found.wish).collect();
        assert_eq!(wishes, [0, 1, 2, 0, 2], "rock, local, jazz, rock, jazz: what each is for");
        assert_eq!(picks(&[], Some("AD"), 1), ["Everything"], "none there that plays without ffmpeg");
    }

    #[test]
    fn the_chosen_stations_have_a_genre_and_an_id() {
        let genres = Genres::builtin();
        let mut seen = HashSet::new();
        for line in FIRST_STATIONS.lines().filter(|line| !line.starts_with('#')) {
            let [genre, id, name] = line.splitn(3, " | ").collect::<Vec<_>>()[..] else { panic!("{line}") };
            assert!(genres.list.iter().any(|known| known.name == genre), "no such genre: {line}");
            assert!(id.len() == 36 && !name.is_empty() && seen.insert((genre, id)), "{line}");
        }
    }

    #[test]
    fn recommends_the_chosen_stations_first_in_another_order_for_each_user() {
        let chosen = |genre: &str| -> Vec<&str> {
            let lines = FIRST_STATIONS.lines().filter_map(|line| line.strip_prefix(genre)?.strip_prefix(" | "));
            lines.map(|line| &line[..36]).collect()
        };
        let (rock, jazz) = (chosen("Rock"), chosen("Jazz"));
        let mut stations = vec![
            station("played", "Most Played", "JP", "rock", 9000),
            station("local", "Local News", "JP", "news", 8000),
            station(jazz[0], "Chosen Jazz", "JP", "", 1),
        ];
        stations.extend(rock[..20].iter().map(|id| station(id, id, "DE", "", 1)));
        let picks = |downloaded, genres: &[&str], country, limit| -> Vec<String> {
            let index = Index::build(stations.clone(), Genres::builtin(), downloaded);
            let found = index.recommend(genres, country, None, limit);
            found.into_iter().map(|found| found.station.stationuuid.clone()).collect()
        };
        let mine = picks(1, &["Rock"], None, 21);
        assert!(mine[..20].iter().all(|id| rock.contains(&id.as_str())), "before the most played");
        assert_eq!(mine[20], "played");
        assert_eq!(mine, picks(1, &["Rock"], None, 21), "the same ones for one user");
        assert_ne!(mine[..10], picks(2, &["Rock"], None, 10), "others for another");
        assert_eq!(picks(1, &["Jazz"], Some("JP"), 2), [jazz[0], "played"], "a local one is another one");
        assert_eq!(picks(1, &["Jazz", "Rock"], Some("JP"), 2)[1], jazz[0], "local: of the genres you like first");
        assert!(!picks(1, &[], None, 21).contains(&"played".to_string()), "no wishes: any of the chosen");
    }

    #[test]
    fn local_radio_is_near_your_city_first() {
        let on = |name: &str, state: &str, clicks: i64, coordinates: Option<(f64, f64)>| Station {
            state: state.into(),
            geo_lat: coordinates.map(|c| c.0),
            geo_long: coordinates.map(|c| c.1),
            ..station(name, name, "BG", "news", clicks)
        };
        let index = Index::build(
            vec![
                on("Varna", "Varna", 90, Some((43.2, 27.9))),
                on("Somewhere", "", 80, None),
                on("Sofia Region", "Sofia (stolitsa)", 70, None),
                on("Pernik", "", 60, Some((42.6, 23.03))),
                on("Sofia but in Burgas", "Sofia", 50, Some((42.5, 27.5))),
            ],
            Genres::builtin(),
            0,
        );
        let sofia = Place {
            name: "Sofia".into(),
            country: "Bulgaria".into(),
            country_code: "BG".into(),
            latitude: 42.7,
            longitude: 23.32,
        };
        let near = |city, limit| -> Vec<StationRef> {
            index.recommend(&[], Some("BG"), city, limit).into_iter().map(|found| found.station).collect()
        };
        assert_eq!(
            names(&near(Some(&sofia), 9)),
            ["Sofia Region", "Pernik", "Varna", "Somewhere", "Sofia but in Burgas"],
            "by region or by distance, then the rest of the country; the most played first in both"
        );
        assert_eq!(names(&near(None, 2)), ["Varna", "Somewhere"], "anywhere in it");
    }

    #[test]
    fn finds_countries_as_you_type() {
        let from = |uuid: &str, country: &str, code: &str| Station {
            country: country.into(),
            ..station(uuid, uuid, code, "", 1)
        };
        let index = Index::build(
            vec![
                from("1", "The United States Minor Outlying Islands", "UM"),
                from("2", "The United States Of America", "US"),
                from("3", "The United States Of America", "US"),
                from("4", "The United Kingdom Of Great Britain And Northern Ireland", "GB"),
                from("5", "Türkiye", "TR"),
                from("6", "Romania", "RO"),
                from("7", "Romania", "RO"),
                from("8", "Oman", "OM"),
                from("9", "", ""),
            ],
            Genres::builtin(),
            0,
        );
        let found = |typed: &str| -> Vec<&str> {
            index.find_countries(typed).iter().map(|country| country.code.as_str()).collect()
        };
        assert_eq!(found(""), ["OM", "RO", "TR", "GB", "UM", "US"], "all of them, by name; not the unknown one");
        assert_eq!(found("united states"), ["US", "UM"], "the one with the most stations first");
        assert_eq!(found("oman"), ["OM", "RO"], "but first the one that starts with it");
        assert_eq!((found("usa"), found("uk"), found("turk")), (vec!["US"], vec!["GB"], vec!["TR"]));
        assert!(found("atlantis").is_empty());
    }

    #[test]
    fn shows_the_best_stream_of_each_station() {
        let stream = |uuid: &str, name: &str, codec: &str, bitrate, clicks| Station {
            codec: codec.into(),
            bitrate,
            ..station(uuid, name, "US", "jazz", clicks)
        };
        let index = Index::build(
            vec![
                stream("a", "Groove Salad (128k MP3)", "MP3", 128, 90),
                stream("b", "Groove Salad (64k AAC)", "AAC", 64, 50),
                stream("c", "Groove Salad (HLS FLAC)", "MP4", 0, 10),
                stream("d", "Other FM", "MP3", 128, 70),
            ],
            Genres::builtin(),
            0,
        );
        assert_eq!(names(&index.top(10, Streams::All)).len(), 4);
        assert_eq!(names(&index.top(10, Streams::Best)), ["Other FM", "Groove Salad (HLS FLAC)"], "lossless wins");
        assert_eq!(
            names(&index.top(10, Streams::BestWithoutFfmpeg)),
            ["Groove Salad (128k MP3)", "Other FM"],
            "without ffmpeg: the best that plays"
        );
        assert_eq!((index.count(Streams::All), index.count(Streams::Best)), (4, 2));
        assert_eq!(names(&index.search("groove", 10, Streams::Best)), ["Groove Salad (HLS FLAC)"]);
        let jazz = index.tags(Streams::Best).into_iter().find(|(tag, _)| *tag == "jazz");
        assert_eq!(jazz, Some(("jazz", 2)), "counts follow");
        assert_eq!(index.countries(Streams::Best)[0].count, 2);
    }

    #[test]
    fn locates_stations_exactly_or_roughly() {
        let at = |uuid: &str, state: &str, coordinates: Option<(f64, f64)>| Station {
            state: state.into(),
            geo_lat: coordinates.map(|c| c.0),
            geo_long: coordinates.map(|c| c.1),
            ..station(uuid, uuid, "JP", "", 1)
        };
        let index = Index::build(
            vec![
                at("tokyo1", "Tokyo", Some((35.7, 139.7))),
                at("tokyo2", "Tokyo", Some((35.6, 139.8))),
                at("tokyo3", "Tokyo", Some((35.8, 139.6))),
                at("osaka", "Osaka", Some((34.7, 135.5))),
                at("nowhere", "", Some((0.0, 0.0))),
            ],
            Genres::builtin(),
            0,
        );
        let exact = index.location(&at("x", "", Some((1.0, 2.0)))).unwrap();
        assert!(exact.exact && exact.latitude == 1.0);
        let in_tokyo = index.location(&at("y", " tokyo ", None)).unwrap();
        assert_eq!(
            (in_tokyo.latitude, in_tokyo.longitude, in_tokyo.exact),
            (35.7, 139.7, false),
            "the region's middle"
        );
        let in_japan = index.location(&at("z", "Osaka", None)).unwrap();
        assert_eq!((in_japan.latitude, in_japan.longitude), (35.7, 139.7), "too few in Osaka: the country's middle");
        assert_eq!(index.location(&station("w", "w", "FR", "", 1)), None, "nothing to go by");
    }

    #[test]
    fn saves_and_loads() {
        let dir = std::env::temp_dir().join(format!("radio-index-test-{}", std::process::id()));
        let path = dir.join("stations.json");
        let index = index();
        index.save(&path).unwrap();
        let (stations, fetched_at) = load_saved(&path).unwrap();
        assert_eq!(stations.len(), 4);
        assert_eq!(fetched_at, 0);
        fs::remove_dir_all(dir).unwrap();
    }
}
