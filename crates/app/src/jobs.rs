//! Work that waits on the network or another program, each on a thread of its own:
//! searches, the station list, your city, the weather, towns, ffmpeg's download, and
//! opening links. What comes back arrives through [`Jobs::done`].

use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use termamp_audio::download;
use termamp_core::Station;
use termamp_core::api::{self, Query};
use termamp_core::genres::Genres;
use termamp_core::index::{Index, load_saved};
use termamp_core::town;
use termamp_core::weather::{self, Place, Units, Weather};

use crate::files::{self, Paths};
use crate::places::{TownKey, WeatherKey};

/// Results per online search.
pub const LIST_LIMIT: usize = 100;
/// Download the station list again when the saved copy is older than this.
const REFRESH_AFTER: Duration = Duration::from_secs(7 * 24 * 60 * 60);

/// Something to do in the background.
#[derive(Debug, Clone, PartialEq)]
pub enum Job {
    /// Search the directory online. An empty query means the top list; `#tag` searches
    /// tags. `generation` tells a late answer from the latest one.
    Search {
        query: String,
        generation: u64,
    },
    /// Download ffmpeg, for the stations that need it.
    GetFfmpeg,
    /// Find where a city is (for your clock and weather). Found once and remembered.
    Locate(String),
    FetchWeather {
        key: WeatherKey,
        latitude: f64,
        longitude: f64,
    },
    /// Find the town at a station's coordinates.
    FindTown {
        key: TownKey,
        latitude: f64,
        longitude: f64,
    },
    /// Tell radio-browser a station was played: it asks apps to, for its popularity list.
    CountClick(String),
    /// Look a song up: on Spotify in its app if it's installed, otherwise on the web.
    OpenSong {
        service: Service,
        query: String,
    },
}

/// What a job brings back.
pub enum Done {
    Results(u64, Result<Vec<Station>, String>),
    Located(Result<Option<Place>, String>),
    Weather(WeatherKey, Result<Weather, String>),
    Town(TownKey, Result<Option<String>, String>),
    /// The station list: stations downloaded so far, the list, or why it failed.
    IndexProgress(usize),
    Index(Box<Index>),
    IndexFailed(String),
    /// ffmpeg's download: how far in percent, then where it is or why it failed.
    FfmpegProgress(u8),
    Ffmpeg(Result<PathBuf, String>),
}

pub struct Jobs {
    sender: Sender<Done>,
    receiver: Receiver<Done>,
    home: PathBuf,
    ffmpeg: PathBuf,
    units: Units,
}

impl Jobs {
    pub fn new(paths: &Paths, units: Units) -> Self {
        let (sender, receiver) = mpsc::channel();
        Self { sender, receiver, home: paths.home.clone(), ffmpeg: paths.ffmpeg.clone(), units }
    }

    /// What has come back since the last call.
    pub fn done(&self) -> Vec<Done> {
        self.receiver.try_iter().collect()
    }

    pub fn run(&self, job: Job) {
        let sender = self.sender.clone();
        let send = move |done| _ = sender.send(done);
        match job {
            Job::Search { query, generation } => {
                _ = thread::spawn(move || {
                    send(Done::Results(generation, error_text(api::search(&Query::parse(&query), LIST_LIMIT))));
                })
            }
            Job::Locate(city) => {
                let path = self.home.clone();
                thread::spawn(move || match files::load_home(&path, &city) {
                    Some(place) => send(Done::Located(Ok(Some(place)))),
                    None => {
                        let result = error_text(weather::geocode(&city));
                        if let Ok(Some(place)) = &result {
                            let _ = files::save_home(&path, &city, place);
                        }
                        send(Done::Located(result));
                    }
                });
            }
            Job::FetchWeather { key, latitude, longitude } => {
                let units = self.units;
                thread::spawn(move || send(Done::Weather(key, error_text(weather::fetch(latitude, longitude, units)))));
            }
            Job::FindTown { key, latitude, longitude } => {
                thread::spawn(move || send(Done::Town(key, error_text(town::find(latitude, longitude)))));
            }
            Job::GetFfmpeg => {
                let folder = self.ffmpeg.clone();
                thread::spawn(move || {
                    let result = download::ffmpeg(&folder, |percent| send(Done::FfmpegProgress(percent)));
                    send(Done::Ffmpeg(error_text(result)));
                });
            }
            Job::CountClick(uuid) => _ = thread::spawn(move || api::count_click(&uuid)),
            Job::OpenSong { service, query } => _ = thread::spawn(move || open_song(service, &query)),
        }
    }

    /// Loads the saved station list, and downloads a new one if there's none or it's
    /// more than a week old.
    pub fn load_index(&self, path: PathBuf, genres: Genres) {
        let sender = self.sender.clone();
        thread::spawn(move || {
            let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
            if let Ok((stations, fetched_at)) = load_saved(&path) {
                let fresh = now.saturating_sub(fetched_at) < REFRESH_AFTER.as_secs();
                let _ = sender.send(Done::Index(Box::new(Index::build(stations, genres.clone(), fetched_at))));
                if fresh {
                    return;
                }
            }
            let progress = sender.clone();
            match api::download_all(|count| _ = progress.send(Done::IndexProgress(count))) {
                Ok(stations) => {
                    let index = Index::build(stations, genres, now);
                    let saved = index.save(&path);
                    let _ = sender.send(Done::Index(Box::new(index)));
                    if let Err(error) = saved {
                        let _ = sender.send(Done::IndexFailed(format!("couldn't save it: {error:#}")));
                    }
                }
                Err(error) => _ = sender.send(Done::IndexFailed(format!("{error:#}"))),
            }
        });
    }
}

fn error_text<T>(result: anyhow::Result<T>) -> Result<T, String> {
    result.map_err(|error| format!("{error:#}"))
}

/// Where `o` looks a song up.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Service {
    Spotify,
    AppleMusic,
    YouTube,
    YouTubeMusic,
    Bandcamp,
    SoundCloud,
}

impl Service {
    /// In the order the menu shows them.
    pub const ALL: [Service; 6] =
        [Self::Spotify, Self::AppleMusic, Self::YouTube, Self::YouTubeMusic, Self::Bandcamp, Self::SoundCloud];

    pub fn name(self) -> &'static str {
        self.about().1
    }

    /// The key that picks it in the menu `o` opens.
    pub fn key(self) -> char {
        self.about().0
    }

    /// Its key in the menu (not `o` or `q`, which close it), its name, and the start of
    /// its search link: what to search for goes on the end.
    fn about(self) -> (char, &'static str, &'static str) {
        match self {
            Self::Spotify => ('s', "Spotify", "https://open.spotify.com/search/"),
            Self::AppleMusic => ('a', "Apple Music", "https://music.apple.com/search?term="),
            Self::YouTube => ('y', "YouTube", "https://www.youtube.com/results?search_query="),
            Self::YouTubeMusic => ('m', "YouTube Music", "https://music.youtube.com/search?q="),
            Self::Bandcamp => ('b', "Bandcamp", "https://bandcamp.com/search?q="),
            Self::SoundCloud => ('c', "SoundCloud", "https://soundcloud.com/search?q="),
        }
    }
}

/// What to search for: the title without the dash between artist and song, which only
/// gets in the way of the search.
pub fn song_query(title: &str) -> String {
    title.split_whitespace().filter(|word| !matches!(*word, "-" | "–" | "—" | "|")).collect::<Vec<_>>().join(" ")
}

/// Looks a song up: Spotify in its app if it's installed (it handles `spotify:` links),
/// the rest on the web.
fn open_song(service: Service, query: &str) {
    let query = percent_encode(query);
    if service == Service::Spotify && open_link(&format!("spotify:search:{query}")) {
        return;
    }
    let (_, _, link) = service.about();
    open_link(&format!("{link}{query}"));
}

/// Opens a link with whatever the system opens it with. False if nothing could.
fn open_link(link: &str) -> bool {
    use std::process::{Command, Stdio};
    #[cfg(target_os = "macos")]
    let mut command = Command::new("open");
    #[cfg(target_os = "windows")]
    let mut command = {
        let mut command = Command::new("cmd");
        command.args(["/C", "start", ""]);
        command
    };
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    let mut command = Command::new("xdg-open");
    command
        .arg(link)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}

/// `"Daft Punk"` → `"Daft%20Punk"`: everything but letters, digits and `-_.~` as
/// `%XX` bytes, so it's safe in a link.
fn percent_encode(text: &str) -> String {
    text.bytes()
        .map(|byte| match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => char::from(byte).to_string(),
            _ => format!("%{byte:02X}"),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn makes_text_safe_in_links() {
        assert_eq!(percent_encode("Daft Punk One More Time"), "Daft%20Punk%20One%20More%20Time");
        assert_eq!(percent_encode("Björk & Jóga?"), "Bj%C3%B6rk%20%26%20J%C3%B3ga%3F");
        assert_eq!(percent_encode("a-b_c.d~e"), "a-b_c.d~e");
    }

    #[test]
    fn every_service_has_a_key_of_its_own() {
        let mut keys: Vec<char> = Service::ALL.iter().map(|service| service.key()).collect();
        assert!(!keys.contains(&'o') && !keys.contains(&'q'), "they close the menu");
        keys.sort_unstable();
        keys.dedup();
        assert_eq!(keys.len(), Service::ALL.len());
    }

    #[test]
    fn makes_song_queries() {
        assert_eq!(song_query("Daft Punk - One More Time"), "Daft Punk One More Time");
        assert_eq!(song_query("  Björk – Jóga "), "Björk Jóga");
        assert_eq!(song_query("Some Station | Live"), "Some Station Live");
    }
}
