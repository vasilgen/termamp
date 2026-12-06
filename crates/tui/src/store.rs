//! Files on disk.
//!
//! - favorites, recently played and liked songs: in the data folder, as readable JSON
//!   you can edit or back up (`~/Library/Application Support/term.fm` on macOS,
//!   `~/.local/share/term.fm` on Linux)
//! - the downloaded station list and the genre list override: `stations.json` in the
//!   cache folder, `genres.toml` in the data folder
//! - settings the app remembers (theme, equalizer, volume): `settings.json`, and your
//!   own themes in `themes/`, both in the data folder
//!
//! `TERMFM_HOME` puts everything in one folder instead (handy for testing).
//!
//! The app used to be called terminus.fm, and before that terminal-radio: on the first
//! start under the new name, the latest old folders are copied to the new ones (and
//! left as they were).

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use radio_core::Station;
use radio_core::files::write_atomically;
use radio_core::index::StationRef;
use serde::{Deserialize, Serialize};

use crate::equalizer;

pub struct Paths {
    pub favorites: PathBuf,
    pub recent: PathBuf,
    /// Songs you liked, newest first (see [`Song`]).
    pub liked: PathBuf,
    /// The songs you've heard, newest first.
    pub played: PathBuf,
    pub stations: PathBuf,
    /// Optional: replaces the built-in genre list when present.
    pub genres: PathBuf,
    pub settings: PathBuf,
    /// Your own themes, as `*.toml` files.
    pub themes: PathBuf,
    /// Settings you write by hand (see [`crate::config`]).
    pub config: PathBuf,
    /// Where your city is, found once (see [`load_home`]).
    pub home: PathBuf,
    /// Towns found for stations' coordinates (see [`load_towns`]).
    pub towns: PathBuf,
    /// The folder ffmpeg is downloaded into, for people who don't have it.
    pub ffmpeg: PathBuf,
    /// Something to tell you about the folders, such as files brought over from the
    /// old name.
    pub note: Option<String>,
}

/// The folder name, in the data and cache folders, now and before (the latest first).
const FOLDER: &str = "term.fm";
const OLD_FOLDERS: [&str; 2] = ["terminus.fm", "terminal-radio"];

impl Paths {
    pub fn locate() -> Self {
        if let Some(home) = std::env::var_os("TERMFM_HOME") {
            let home = PathBuf::from(home);
            return Self::new(&home, &home);
        }
        let data_base = dirs::data_dir().unwrap_or_else(|| PathBuf::from("."));
        let data = data_base.join(FOLDER);
        let cache = dirs::cache_dir().map_or_else(|| data.clone(), |dir| dir.join(FOLDER));
        // The latest old folder there is.
        let old = OLD_FOLDERS.into_iter().find(|old| data_base.join(old).is_dir());
        let brought = old.map(|old| (old, adopt(&data_base.join(old), &data)));
        if let Some(cache_base) = dirs::cache_dir()
            && let Some(old) = OLD_FOLDERS.into_iter().find(|old| cache_base.join(old).is_dir())
        {
            let _ = adopt(&cache_base.join(old), &cache); // the station list: saves a download
        }
        let mut paths = Self::new(&data, &cache);
        paths.note = match brought {
            Some((old, Ok(true))) => Some(format!("{old} is now term.fm. Your favorites and settings came along.")),
            Some((old, Err(error))) => Some(format!("Couldn't bring your favorites over from {old}: {error:#}")),
            Some((_, Ok(false))) | None => None,
        };
        paths
    }

    fn new(data: &Path, cache: &Path) -> Self {
        Self {
            favorites: data.join("favorites.json"),
            recent: data.join("recent.json"),
            liked: data.join("liked.json"),
            played: data.join("played.json"),
            stations: cache.join("stations.json"),
            genres: data.join("genres.toml"),
            settings: data.join("settings.json"),
            themes: data.join("themes"),
            config: data.join("config.toml"),
            home: cache.join("home.json"),
            towns: cache.join("towns.json"),
            ffmpeg: data.join("ffmpeg"),
            note: None,
        }
    }
}

/// Copies the old folder to the new one, if there's an old one and no new one yet.
/// Copied rather than moved: a copy of the old version may still be running.
/// Returns true if it copied.
fn adopt(old: &Path, new: &Path) -> Result<bool> {
    if new.exists() || !old.is_dir() {
        return Ok(false);
    }
    // Into a temporary folder first, so a failure halfway leaves no half-copied folder.
    let partial = new.with_extension("partial");
    let _ = fs::remove_dir_all(&partial);
    copy_folder(old, &partial).with_context(|| format!("copying {}", old.display()))?;
    fs::rename(&partial, new)?;
    Ok(true)
}

fn copy_folder(from: &Path, to: &Path) -> Result<()> {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_folder(&entry.path(), &target)?;
        } else {
            fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

/// Reads a station list. A missing file is an empty list.
pub fn load_stations(path: &Path) -> Result<Vec<Station>> {
    match fs::read(path) {
        Ok(bytes) => serde_json::from_slice(&bytes).with_context(|| format!("{} is damaged", path.display())),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(error) => Err(error).with_context(|| format!("could not read {}", path.display())),
    }
}

/// Saves a station list as indented JSON, safely (see [`write_atomically`]).
pub fn save_stations(path: &Path, stations: &[StationRef]) -> Result<()> {
    let list: Vec<&Station> = stations.iter().map(|station| station.as_ref()).collect();
    write_atomically(path, &serde_json::to_vec_pretty(&list)?)
}

/// A song you heard or liked: its title as the station sent it (usually
/// `Artist - Title`), where you heard it, and when.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Song {
    pub title: String,
    pub station: String,
    #[serde(default)]
    pub stationuuid: String,
    /// Seconds since 1970.
    #[serde(default)]
    pub at: i64,
}

impl Song {
    /// The same song, whatever the station: titles compared without case.
    pub fn is(&self, title: &str) -> bool {
        self.title.trim().eq_ignore_ascii_case(title.trim())
    }
}

/// Each song once, the first kept: in a list newest first, the time it played last.
/// (The songs played could have a song twice before.)
pub fn once_each(songs: Vec<Song>) -> Vec<Song> {
    let mut kept: Vec<Song> = Vec::new();
    for song in songs {
        if !kept.iter().any(|seen| seen.is(&song.title)) {
            kept.push(song);
        }
    }
    kept
}

/// Reads a list of songs (the liked ones, or the ones played). A missing file is an
/// empty list.
pub fn load_songs(path: &Path) -> Result<Vec<Song>> {
    match fs::read(path) {
        Ok(bytes) => serde_json::from_slice(&bytes).with_context(|| format!("{} is damaged", path.display())),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(error) => Err(error).with_context(|| format!("could not read {}", path.display())),
    }
}

pub fn save_songs(path: &Path, songs: &[Song]) -> Result<()> {
    write_atomically(path, &serde_json::to_vec_pretty(songs)?)
}

/// Moves a damaged file out of the way, so saving doesn't overwrite what might be
/// recovered by hand. Returns where it went.
pub fn set_aside(path: &Path) -> Option<PathBuf> {
    let aside = path.with_extension("damaged.json");
    fs::rename(path, &aside).ok().map(|_| aside)
}

/// What the app remembers between runs. Changed from inside the app, so it's JSON
/// like the other files the app writes.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub theme: Option<String>,
    pub equalizer: equalizer::Style,
    pub volume: Option<f32>,
    /// Only the best stream of each station.
    pub best_streams: bool,
    pub map: crate::globe::MapStyle,
    /// A wide window's globe, folded into a bar under the player.
    pub map_folded: bool,
    /// How the station's name is drawn.
    pub title: crate::bigtext::Style,
}

/// Missing or unreadable settings are the defaults: nothing in them is precious.
pub fn load_settings(path: &Path) -> Settings {
    fs::read(path).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default()
}

pub fn save_settings(path: &Path, settings: &Settings) -> Result<()> {
    write_atomically(path, &serde_json::to_vec_pretty(settings)?)
}

/// Your city as found last time, so it's looked up once, not on every start.
#[derive(Serialize, Deserialize)]
struct Home {
    query: String,
    place: radio_core::weather::Place,
}

/// The place found for `query` before, if it was the same query.
pub fn load_home(path: &Path, query: &str) -> Option<radio_core::weather::Place> {
    let home: Home = serde_json::from_slice(&fs::read(path).ok()?).ok()?;
    home.query.eq_ignore_ascii_case(query.trim()).then_some(home.place)
}

pub fn save_home(path: &Path, query: &str, place: &radio_core::weather::Place) -> Result<()> {
    let home = Home { query: query.trim().to_string(), place: place.clone() };
    write_atomically(path, &serde_json::to_vec_pretty(&home)?)
}

/// Towns found for places, by [`crate::state::town_key`]: kept so each place is looked
/// up once (OpenStreetMap asks for that). `None`: there's no town there.
pub type Towns = std::collections::HashMap<(i32, i32), Option<String>>;

/// Reads the towns found so far. Anything wrong with the file: start over.
pub fn load_towns(path: &Path) -> Towns {
    let Ok(bytes) = fs::read(path) else { return Towns::new() };
    let saved: std::collections::BTreeMap<String, Option<String>> = serde_json::from_slice(&bytes).unwrap_or_default();
    saved
        .into_iter()
        .filter_map(|(key, town)| {
            let (latitude, longitude) = key.split_once(',')?;
            Some(((latitude.parse().ok()?, longitude.parse().ok()?), town))
        })
        .collect()
}

/// Saves them as `{"4814,1158": "Munich"}`: hundredths of a degree, then the town.
pub fn save_towns(path: &Path, towns: &Towns) -> Result<()> {
    let saved: std::collections::BTreeMap<String, &Option<String>> =
        towns.iter().map(|((latitude, longitude), town)| (format!("{latitude},{longitude}"), town)).collect();
    write_atomically(path, &serde_json::to_vec_pretty(&saved)?)
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;

    #[test]
    fn keeps_each_song_once() {
        let song =
            |title: &str, at: i64| Song { title: title.into(), station: "FIP".into(), stationuuid: "fip".into(), at };
        let songs = once_each(vec![song("Air - Alpha", 3), song("Clinic - Energies", 2), song("air - alpha ", 1)]);
        let kept: Vec<(&str, i64)> = songs.iter().map(|song| (song.title.as_str(), song.at)).collect();
        assert_eq!(kept, [("Air - Alpha", 3), ("Clinic - Energies", 2)], "the newest stays");
    }

    #[test]
    fn keeps_towns_and_liked_songs() {
        let dir = std::env::temp_dir().join(format!("radio-store-towns-{}", std::process::id()));
        let path = dir.join("towns.json");
        assert!(load_towns(&path).is_empty());
        let towns = Towns::from([((4814, 1158), Some("Munich".to_string())), ((-3300, -14000), None)]);
        save_towns(&path, &towns).unwrap();
        assert_eq!(load_towns(&path), towns);
        fs::write(&path, "not json").unwrap();
        assert!(load_towns(&path).is_empty(), "a damaged file starts over");

        let liked = dir.join("liked.json");
        assert!(load_songs(&liked).unwrap().is_empty());
        let song =
            Song { title: "Air - La femme d'argent".into(), station: "FIP".into(), stationuuid: "x".into(), at: 1 };
        save_songs(&liked, std::slice::from_ref(&song)).unwrap();
        assert_eq!(load_songs(&liked).unwrap(), vec![song.clone()]);
        assert!(song.is(" air - LA FEMME d'argent "), "the same song, whatever the case");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn saves_loads_and_sets_aside_files() {
        let dir = std::env::temp_dir().join(format!("radio-store-test-{}", std::process::id()));
        let path = dir.join("favorites.json");
        assert!(load_stations(&path).unwrap().is_empty(), "missing file is an empty list");

        let station = Arc::new(Station { stationuuid: "u1".into(), name: "Jazz FM".into(), ..Default::default() });
        save_stations(&path, std::slice::from_ref(&station)).unwrap();
        assert_eq!(load_stations(&path).unwrap(), vec![(*station).clone()]);

        fs::write(&path, b"{ not json").unwrap();
        assert!(load_stations(&path).is_err());
        let aside = set_aside(&path).unwrap();
        assert!(aside.exists() && !path.exists());

        let settings_path = dir.join("settings.json");
        assert_eq!(load_settings(&settings_path), Settings::default());
        let settings = Settings {
            theme: Some("Amber".into()),
            equalizer: equalizer::Style::Big,
            volume: Some(0.4),
            best_streams: true,
            map: crate::globe::MapStyle::Off,
            map_folded: true,
            title: crate::bigtext::Style::Dots,
        };
        save_settings(&settings_path, &settings).unwrap();
        assert_eq!(load_settings(&settings_path), settings);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn brings_files_over_from_the_old_name() {
        let dir = std::env::temp_dir().join(format!("radio-adopt-test-{}", std::process::id()));
        let (old, new) = (dir.join("terminus.fm"), dir.join("term.fm"));
        fs::create_dir_all(old.join("themes")).unwrap();
        fs::write(old.join("favorites.json"), b"[]").unwrap();
        fs::write(old.join("themes/mine.toml"), b"name = \"Mine\"").unwrap();
        assert!(adopt(&old, &new).unwrap());
        assert_eq!(fs::read(new.join("themes/mine.toml")).unwrap(), b"name = \"Mine\"");
        assert!(old.join("favorites.json").exists(), "the old folder stays");
        fs::write(new.join("favorites.json"), b"[1]").unwrap();
        assert!(!adopt(&old, &new).unwrap(), "only once");
        assert_eq!(fs::read(new.join("favorites.json")).unwrap(), b"[1]");
        assert!(!adopt(&dir.join("nothing"), &dir.join("other")).unwrap());
        fs::remove_dir_all(dir).unwrap();
    }
}
