//! The curated genre list (`genres.toml`) and matching stations to it.
//!
//! radio-browser's tags are free text, so one genre covers several tags:
//! "Hip Hop" = `hip hop`, `hiphop`, `hip-hop`, `rap`, ...

use std::collections::HashMap;

use anyhow::{Context, Result};
use serde::Deserialize;

use crate::Station;

/// The list that ships with the app.
pub const BUILTIN: &str = include_str!("genres.toml");

#[derive(Debug, Clone, Deserialize)]
pub struct Genre {
    pub name: String,
    pub tags: Vec<String>,
}

#[derive(Deserialize)]
struct GenreFile {
    genre: Vec<Genre>,
}

#[derive(Debug, Clone)]
pub struct Genres {
    pub list: Vec<Genre>,
    /// tag → ids (positions in `list`) of the genres that include it.
    by_tag: HashMap<String, Vec<u16>>,
}

impl Genres {
    pub fn builtin() -> Self {
        Self::from_toml(BUILTIN).expect("the built-in genres.toml is valid")
    }

    pub fn from_toml(text: &str) -> Result<Self> {
        let file: GenreFile = toml::from_str(text).context("genres file is not valid")?;
        let mut by_tag: HashMap<String, Vec<u16>> = HashMap::new();
        for (id, genre) in file.genre.iter().enumerate() {
            for tag in &genre.tags {
                by_tag.entry(tag.trim().to_lowercase()).or_default().push(id as u16);
            }
        }
        Ok(Self { list: file.genre, by_tag })
    }

    /// The genres a station belongs to, each once, in list order.
    pub fn of(&self, station: &Station) -> Vec<u16> {
        let mut ids: Vec<u16> = station.tag_list().filter_map(|tag| self.by_tag.get(&tag)).flatten().copied().collect();
        ids.sort_unstable();
        ids.dedup();
        ids
    }

    /// True if the tag names a genre ("80s", "jazz"), not a place or a kind of
    /// station ("national", "public radio").
    pub fn has_tag(&self, tag: &str) -> bool {
        self.by_tag.contains_key(tag)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtin_list_loads() {
        let genres = Genres::builtin();
        assert!(genres.list.len() >= 40);
        assert!(genres.list.iter().all(|g| !g.tags.is_empty()));
    }

    #[test]
    fn matches_stations_by_any_alias_once() {
        let genres = Genres::builtin();
        let station = Station { tags: "HipHop,rap,news".into(), ..Default::default() };
        let names: Vec<&str> = genres.of(&station).iter().map(|&id| genres.list[id as usize].name.as_str()).collect();
        assert_eq!(names, ["Hip Hop", "News"]);
    }
}
