//! The main loop: reads keys and clicks, runs [`Command`]s, feeds engine events,
//! search results, the station list and ffmpeg's download back into [`State`], and
//! redraws.

use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use anyhow::Result;
use radio_audio::{Analyzer, Engine, download};
use radio_core::Station;
use radio_core::api::{self, Query};
use radio_core::genres::Genres;
use radio_core::index::{Index, load_saved};
use radio_core::town;
use radio_core::weather::{self, Place, Weather};
use ratatui::DefaultTerminal;
use ratatui::crossterm::event::{self, Event as TermEvent, KeyEventKind, MouseEventKind};
use ratatui::layout::Position;

use crate::config;
use crate::state::{Command, Ffmpeg, LIST_LIMIT, Service, State, TownKey, WeatherKey};
use crate::store::{self, Paths};
use crate::theme::{self, Depth};
use crate::ui;

/// How often the loop wakes up when nothing happens. Also the animation frame rate:
/// about 30 a second, and only while something moves.
const TICK: Duration = Duration::from_millis(33);
/// Download the station list again when the saved copy is older than this.
const REFRESH_AFTER: Duration = Duration::from_secs(7 * 24 * 60 * 60);

type SearchResult = (u64, Result<Vec<Station>, String>);

/// Answers from open-meteo.com and openstreetmap.org, fetched on their own threads.
enum Forecast {
    Located { query: String, result: Result<Option<Place>, String> },
    Weather { key: WeatherKey, result: Result<Weather, String> },
    Town { key: TownKey, result: Result<Option<String>, String> },
}

/// News from the thread that loads (and downloads) the station list.
enum Loaded {
    Progress(usize),
    Ready(Box<Index>),
    Failed(String),
}

/// News from the thread that downloads ffmpeg.
enum GettingFfmpeg {
    /// How far, in percent.
    Progress(u8),
    /// Where it is now, or why it failed.
    Done(Result<PathBuf, String>),
}

pub struct App {
    state: State,
    engine: Engine,
    paths: Paths,
    results: (Sender<SearchResult>, Receiver<SearchResult>),
    index: Receiver<Loaded>,
    analyzer: Analyzer,
    forecasts: (Sender<Forecast>, Receiver<Forecast>),
    ffmpeg: (Sender<GettingFfmpeg>, Receiver<GettingFfmpeg>),
    timezone: jiff::tz::TimeZone,
}

impl App {
    pub fn new(mut engine: Engine, paths: Paths, depth: Depth) -> Self {
        let mut problems: Vec<String> = paths.note.iter().cloned().collect();
        let mut load = |path: &std::path::Path, what: &str| match store::load_stations(path) {
            Ok(stations) => stations,
            Err(error) => {
                let kept =
                    store::set_aside(path).map(|p| format!(" It was kept as {}.", p.display())).unwrap_or_default();
                problems.push(format!("Couldn't read your {what}: {error:#}.{kept}"));
                Vec::new()
            }
        };
        let favorites = load(&paths.favorites, "favorites");
        let recent = load(&paths.recent, "recently played list");
        let liked = store::load_songs(&paths.liked).unwrap_or_else(|error| {
            let kept =
                store::set_aside(&paths.liked).map(|p| format!(" It was kept as {}.", p.display())).unwrap_or_default();
            problems.push(format!("Couldn't read your liked songs: {error:#}.{kept}"));
            Vec::new()
        });
        // Only a list of what played: if it can't be read, start a new one.
        let played = store::once_each(store::load_songs(&paths.played).unwrap_or_default());

        let genres = match std::fs::read_to_string(&paths.genres) {
            Ok(text) => Genres::from_toml(&text).unwrap_or_else(|error| {
                problems.push(format!("{}: {error:#}. Using the built-in genres.", paths.genres.display()));
                Genres::builtin()
            }),
            Err(_) => Genres::builtin(),
        };

        let (themes, theme_problems) = theme::load_all(&paths.themes);
        problems.extend(theme_problems);
        let settings = store::load_settings(&paths.settings);
        let (config, config_problem) = config::load(&paths.config);
        problems.extend(config_problem);
        let timezone = jiff::tz::TimeZone::system();
        let timezone_city = timezone.iana_name().and_then(config::timezone_city);

        // An ffmpeg that's installed comes first, then one downloaded before.
        if engine.ffmpeg().is_none() {
            engine.set_ffmpeg(download::ffmpeg_in(&paths.ffmpeg));
        }
        let mut state = State::new(engine.volume(), engine.ffmpeg().is_some(), favorites, recent);
        state.liked = liked;
        state.played = played;
        state.towns = store::load_towns(&paths.towns);
        state.apply_settings(&settings, themes, depth);
        state.apply_config(config, timezone_city);
        engine.set_volume(state.volume);
        if let Some(problem) = problems.pop() {
            state.say(problem);
        }
        let index = spawn_index_loader(paths.stations.clone(), genres);
        let mut app = Self {
            state,
            engine,
            paths,
            results: mpsc::channel(),
            index,
            analyzer: Analyzer::new(),
            forecasts: mpsc::channel(),
            ffmpeg: mpsc::channel(),
            timezone,
        };
        app.update_clock();
        app
    }

    /// The time now and your offset from UTC (it changes with daylight saving time).
    /// Returns true when the minute changed, so the clocks on screen need a redraw.
    fn update_clock(&mut self) -> bool {
        let now = jiff::Timestamp::now();
        let minute = self.state.now_unix.div_euclid(60);
        self.state.now_unix = now.as_second();
        self.state.local_offset = self.timezone.to_offset(now).seconds();
        self.state.now_unix.div_euclid(60) != minute
    }

    pub fn run(mut self, terminal: &mut DefaultTerminal) -> Result<()> {
        let first = self.state.start();
        self.execute(first);
        let mut dirty = true;
        let mut last_spectrum = Instant::now();
        loop {
            if event::poll(TICK)? {
                let commands = match event::read()? {
                    TermEvent::Key(key) if key.kind == KeyEventKind::Press => {
                        Some(self.state.on_key(key, Instant::now()))
                    }
                    // Moves arrive constantly while the mouse moves: draw again only when
                    // what lights up under the pointer changes.
                    TermEvent::Mouse(mouse) if mouse.kind == MouseEventKind::Moved => {
                        if self.state.on_pointer(Position::new(mouse.column, mouse.row)) {
                            dirty = true;
                        }
                        None
                    }
                    TermEvent::Mouse(mouse) if !matches!(mouse.kind, MouseEventKind::Drag(_)) => {
                        Some(self.state.on_mouse(mouse, Instant::now()))
                    }
                    TermEvent::Resize(..) => Some(Vec::new()),
                    _ => None,
                };
                if let Some(commands) = commands {
                    if self.execute(commands) {
                        return Ok(());
                    }
                    dirty = true;
                }
            }
            for event in self.engine.poll() {
                let commands = self.state.on_engine(event);
                if self.execute(commands) {
                    return Ok(());
                }
                dirty = true;
            }
            while let Ok((generation, result)) = self.results.1.try_recv() {
                self.state.on_results(generation, result);
                dirty = true;
            }
            while let Ok(forecast) = self.forecasts.1.try_recv() {
                match forecast {
                    Forecast::Located { query, result } => {
                        if let Ok(Some(place)) = &result {
                            let _ = store::save_home(&self.paths.home, &query, place);
                        }
                        self.state.on_located(result, Instant::now());
                    }
                    Forecast::Weather { key, result } => self.state.on_weather(key, result, Instant::now()),
                    Forecast::Town { key, result } => {
                        if self.state.on_town(key, result, Instant::now()) {
                            let _ = store::save_towns(&self.paths.towns, &self.state.towns); // only a cache
                        }
                    }
                }
                dirty = true;
            }
            if self.update_clock() {
                dirty = true;
            }
            while let Ok(loaded) = self.index.try_recv() {
                match loaded {
                    Loaded::Progress(count) => self.state.on_index_progress(count),
                    Loaded::Ready(index) => {
                        let commands = self.state.on_index(*index);
                        self.execute(commands);
                    }
                    Loaded::Failed(error) => self.state.on_index_failed(&error),
                }
                dirty = true;
            }
            while let Ok(news) = self.ffmpeg.1.try_recv() {
                let commands = match news {
                    GettingFfmpeg::Progress(percent) => self.state.on_ffmpeg(Ffmpeg::Downloading(percent)),
                    GettingFfmpeg::Done(Ok(path)) => {
                        self.engine.set_ffmpeg(Some(path));
                        self.state.on_ffmpeg(Ffmpeg::Ready)
                    }
                    GettingFfmpeg::Done(Err(error)) => self.state.on_ffmpeg(Ffmpeg::Missing(error)),
                };
                if self.execute(commands) {
                    return Ok(());
                }
                dirty = true;
            }
            let commands = self.state.on_tick(Instant::now());
            if !commands.is_empty() {
                self.execute(commands);
                dirty = true;
            }
            if self.state.wants_spectrum() {
                let dt = last_spectrum.elapsed().as_secs_f32().min(0.1);
                let levels = self.analyzer.read(self.engine.tap(), self.state.eq_bars.max(1));
                self.state.on_spectrum(levels.as_deref(), dt);
            }
            last_spectrum = Instant::now();
            if dirty || self.state.is_animating() {
                terminal.draw(|frame| ui::draw(frame, &mut self.state))?;
                dirty = false;
            }
        }
    }

    /// Carries out commands. Returns true when it's time to quit.
    fn execute(&mut self, commands: Vec<Command>) -> bool {
        for command in commands {
            match command {
                Command::Play(station) => {
                    self.engine.play(&station);
                    // radio-browser asks apps to report plays; it drives the popularity list.
                    thread::spawn(move || api::count_click(&station.stationuuid));
                }
                Command::Stop => self.engine.stop(),
                Command::SetVolume(volume) => self.engine.set_volume(volume),
                Command::Search { query, generation } => {
                    let sender = self.results.0.clone();
                    thread::spawn(move || {
                        let result =
                            api::search(&Query::parse(&query), LIST_LIMIT).map_err(|error| format!("{error:#}"));
                        let _ = sender.send((generation, result));
                    });
                }
                Command::Locate(city) => {
                    // Found once and remembered: the city doesn't move.
                    if let Some(place) = store::load_home(&self.paths.home, &city) {
                        self.state.on_located(Ok(Some(place)), Instant::now());
                        continue;
                    }
                    let sender = self.forecasts.0.clone();
                    thread::spawn(move || {
                        let result = weather::geocode(&city).map_err(|error| format!("{error:#}"));
                        let _ = sender.send(Forecast::Located { query: city, result });
                    });
                }
                Command::FetchWeather { key, latitude, longitude } => {
                    let sender = self.forecasts.0.clone();
                    let units = self.state.config.units;
                    thread::spawn(move || {
                        let result = weather::fetch(latitude, longitude, units).map_err(|error| format!("{error:#}"));
                        let _ = sender.send(Forecast::Weather { key, result });
                    });
                }
                Command::FindTown { key, latitude, longitude } => {
                    let sender = self.forecasts.0.clone();
                    thread::spawn(move || {
                        let result = town::find(latitude, longitude).map_err(|error| format!("{error:#}"));
                        let _ = sender.send(Forecast::Town { key, result });
                    });
                }
                Command::GetFfmpeg => {
                    let sender = self.ffmpeg.0.clone();
                    let folder = self.paths.ffmpeg.clone();
                    thread::spawn(move || {
                        let progress = |percent| _ = sender.send(GettingFfmpeg::Progress(percent));
                        let result = download::ffmpeg(&folder, progress).map_err(|error| format!("{error:#}"));
                        let _ = sender.send(GettingFfmpeg::Done(result));
                    });
                }
                Command::SaveFavorites => {
                    if let Err(error) = store::save_stations(&self.paths.favorites, &self.state.favorites) {
                        self.state.say(format!("Couldn't save favorites: {error:#}"));
                    }
                }
                Command::SaveRecent => {
                    if let Err(error) = store::save_stations(&self.paths.recent, &self.state.recent) {
                        self.state.say(format!("Couldn't save the recently played list: {error:#}"));
                    }
                }
                Command::SaveLiked => {
                    if let Err(error) = store::save_songs(&self.paths.liked, &self.state.liked) {
                        self.state.say(format!("Couldn't save your liked songs: {error:#}"));
                    }
                }
                Command::SavePlayed => {
                    if let Err(error) = store::save_songs(&self.paths.played, &self.state.played) {
                        self.state.say(format!("Couldn't save the songs played: {error:#}"));
                    }
                }
                Command::OpenSong { service, query } => _ = thread::spawn(move || open_song(service, &query)),
                Command::SaveSettings => {
                    if let Err(error) = store::save_settings(&self.paths.settings, &self.state.settings()) {
                        self.state.say(format!("Couldn't save settings: {error:#}"));
                    }
                }
                Command::Quit => return true,
            }
        }
        false
    }
}

/// Opens Spotify's search for `query`: in the app if it's installed (it handles
/// `spotify:` links), otherwise on the website, in your browser.
/// Looks a song up: Spotify in its app if it's installed, otherwise on the web; YouTube
/// and Apple Music on the web (the page offers to open the Music app).
fn open_song(service: Service, query: &str) {
    let query = percent_encode(query);
    match service {
        Service::Spotify => {
            if !open_link(&format!("spotify:search:{query}")) {
                open_link(&format!("https://open.spotify.com/search/{query}"));
            }
        }
        Service::YouTube => _ = open_link(&format!("https://www.youtube.com/results?search_query={query}")),
        Service::AppleMusic => _ = open_link(&format!("https://music.apple.com/search?term={query}")),
    }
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

/// Loads the saved station list, and downloads a new one if there's none or it's
/// more than a week old. Runs on its own thread; reports through the channel.
fn spawn_index_loader(path: std::path::PathBuf, genres: Genres) -> Receiver<Loaded> {
    let (sender, receiver) = mpsc::channel();
    thread::spawn(move || {
        let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
        if let Ok((stations, fetched_at)) = load_saved(&path) {
            let fresh = now.saturating_sub(fetched_at) < REFRESH_AFTER.as_secs();
            let _ = sender.send(Loaded::Ready(Box::new(Index::build(stations, genres.clone(), fetched_at))));
            if fresh {
                return;
            }
        }
        let progress = sender.clone();
        match api::download_all(|count| _ = progress.send(Loaded::Progress(count))) {
            Ok(stations) => {
                let index = Index::build(stations, genres, now);
                let saved = index.save(&path);
                let _ = sender.send(Loaded::Ready(Box::new(index)));
                if let Err(error) = saved {
                    let _ = sender.send(Loaded::Failed(format!("couldn't save it: {error:#}")));
                }
            }
            Err(error) => _ = sender.send(Loaded::Failed(format!("{error:#}"))),
        }
    });
    receiver
}

#[cfg(test)]
mod tests {
    use super::percent_encode;

    #[test]
    fn makes_text_safe_in_links() {
        assert_eq!(percent_encode("Daft Punk One More Time"), "Daft%20Punk%20One%20More%20Time");
        assert_eq!(percent_encode("Björk & Jóga?"), "Bj%C3%B6rk%20%26%20J%C3%B3ga%3F");
        assert_eq!(percent_encode("a-b_c.d~e"), "a-b_c.d~e");
    }
}
