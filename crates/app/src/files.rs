//! Files on disk.
//!
//! - favorites, recently played, liked songs and the songs played: in the data folder,
//!   as readable JSON you can edit or back up (`~/Library/Application Support/termamp`
//!   on macOS, `~/.local/share/termamp` on Linux)
//! - the downloaded station list and other caches in the cache folder; the genre list
//!   override (`genres.toml`) in the data folder
//! - settings the app remembers (`settings.json`), and your own themes in `themes/`,
//!   both in the data folder
//!
//! `TERMAMP_HOME` puts everything in one folder instead (handy for testing).
//!
//! The app used to be called term.fm: on the first start under the new name, its
//! folders are copied to the new ones (and left as they were).

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use termamp_core::Station;
use termamp_core::files::write_atomically;
use termamp_core::index::StationRef;
use termamp_core::weather::Place;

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

/// The folder name, in the data and cache folders, now and before.
const FOLDER: &str = "termamp";
const OLD_FOLDER: &str = "term.fm";

impl Paths {
    pub fn locate() -> Self {
        if let Some(home) = std::env::var_os("TERMAMP_HOME") {
            let home = PathBuf::from(home);
            return Self::new(&home, &home);
        }
        let data_base = dirs::data_dir().unwrap_or_else(|| PathBuf::from("."));
        let data = data_base.join(FOLDER);
        let cache = dirs::cache_dir().map_or_else(|| data.clone(), |dir| dir.join(FOLDER));
        let brought = adopt(&data_base.join(OLD_FOLDER), &data);
        if let Some(cache_base) = dirs::cache_dir() {
            let _ = adopt(&cache_base.join(OLD_FOLDER), &cache); // the station list: saves a download
        }
        let mut paths = Self::new(&data, &cache);
        paths.note = match brought {
            Ok(true) => Some(format!("{OLD_FOLDER} is now termamp. Your favorites and settings came along.")),
            Err(error) => Some(format!("Couldn't bring your favorites over from {OLD_FOLDER}: {error:#}")),
            Ok(false) => None,
        };
        paths
    }

    pub fn new(data: &Path, cache: &Path) -> Self {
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

/// Reads a list (stations or songs). A missing file is an empty list.
pub fn load_list<T: DeserializeOwned>(path: &Path) -> Result<Vec<T>> {
    match fs::read(path) {
        Ok(bytes) => serde_json::from_slice(&bytes).with_context(|| format!("{} is damaged", path.display())),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(error) => Err(error).with_context(|| format!("could not read {}", path.display())),
    }
}

/// Saves a station list as indented JSON, safely (see [`write_atomically`]).
pub fn save_stations(path: &Path, stations: &[StationRef]) -> Result<()> {
    let list: Vec<&Station> = stations.iter().map(|station| station.as_ref()).collect();
    save_json(path, &list)
}

/// Reads JSON the app writes itself, such as its settings: when it's missing or can't be
/// read, the default, as nothing in it is precious.
pub fn load_json<T: DeserializeOwned + Default>(path: &Path) -> T {
    fs::read(path).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default()
}

pub fn save_json(path: &Path, value: &impl Serialize) -> Result<()> {
    write_atomically(path, &serde_json::to_vec_pretty(value)?)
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
    /// A song heard on `station` at `at`.
    pub fn on(station: &Station, title: &str, at: i64) -> Self {
        Self {
            title: title.to_string(),
            station: station.display_name().to_string(),
            stationuuid: station.stationuuid.clone(),
            at,
        }
    }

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

/// Moves a damaged file out of the way, so saving doesn't overwrite what might be
/// recovered by hand. Returns where it went.
pub fn set_aside(path: &Path) -> Option<PathBuf> {
    let aside = path.with_extension("damaged.json");
    fs::rename(path, &aside).ok().map(|_| aside)
}

/// Your city as found last time, so it's looked up once, not on every start.
#[derive(Serialize, Deserialize)]
struct Home {
    query: String,
    place: Place,
}

/// The place found for `query` before, if it was the same query.
pub fn load_home(path: &Path, query: &str) -> Option<Place> {
    let home: Home = serde_json::from_slice(&fs::read(path).ok()?).ok()?;
    home.query.eq_ignore_ascii_case(query.trim()).then_some(home.place)
}

pub fn save_home(path: &Path, query: &str, place: &Place) -> Result<()> {
    save_json(path, &Home { query: query.trim().to_string(), place: place.clone() })
}

/// Towns found for places, by [`crate::places::town_key`]: kept so each place is looked
/// up once (OpenStreetMap asks for that). `None`: there's no town there.
pub type Towns = std::collections::HashMap<(i32, i32), Option<String>>;

/// Reads the towns found so far. Anything wrong with the file: start over.
pub fn load_towns(path: &Path) -> Towns {
    let saved: std::collections::BTreeMap<String, Option<String>> = load_json(path);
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
    save_json(path, &saved)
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
        let dir = std::env::temp_dir().join(format!("termamp-files-towns-{}", std::process::id()));
        let path = dir.join("towns.json");
        assert!(load_towns(&path).is_empty());
        let towns = Towns::from([((4814, 1158), Some("Munich".to_string())), ((-3300, -14000), None)]);
        save_towns(&path, &towns).unwrap();
        assert_eq!(load_towns(&path), towns);
        fs::write(&path, "not json").unwrap();
        assert!(load_towns(&path).is_empty(), "a damaged file starts over");

        let liked = dir.join("liked.json");
        assert!(load_list::<Song>(&liked).unwrap().is_empty());
        let song =
            Song { title: "Air - La femme d'argent".into(), station: "FIP".into(), stationuuid: "x".into(), at: 1 };
        save_json(&liked, &[&song]).unwrap();
        assert_eq!(load_list::<Song>(&liked).unwrap(), vec![song.clone()]);
        assert!(song.is(" air - LA FEMME d'argent "), "the same song, whatever the case");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn saves_loads_and_sets_aside_files() {
        let dir = std::env::temp_dir().join(format!("termamp-files-test-{}", std::process::id()));
        let path = dir.join("favorites.json");
        assert!(load_list::<Station>(&path).unwrap().is_empty(), "missing file is an empty list");

        let station = Arc::new(Station { stationuuid: "u1".into(), name: "Jazz FM".into(), ..Default::default() });
        save_stations(&path, std::slice::from_ref(&station)).unwrap();
        assert_eq!(load_list::<Station>(&path).unwrap(), vec![(*station).clone()]);

        fs::write(&path, b"{ not json").unwrap();
        assert!(load_list::<Station>(&path).is_err());
        let aside = set_aside(&path).unwrap();
        assert!(aside.exists() && !path.exists());
        assert_eq!(load_json::<Vec<String>>(&dir.join("missing.json")), Vec::<String>::new());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn brings_files_over_from_the_old_name() {
        let dir = std::env::temp_dir().join(format!("termamp-adopt-test-{}", std::process::id()));
        let (old, new) = (dir.join("term.fm"), dir.join("termamp"));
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
