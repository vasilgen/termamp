//! The main loop: reads keys and clicks, runs [`Command`]s, feeds engine events and
//! what the background jobs bring back into [`State`], and redraws.

use std::path::Path;
use std::time::{Duration, Instant};

use anyhow::Result;
use ratatui::crossterm::event::{self, Event as TermEvent, KeyEventKind, MouseEventKind};
use ratatui::layout::Position;
use ratatui::{DefaultTerminal, Frame};
use serde::de::DeserializeOwned;
use termamp_app::config;
use termamp_app::files::{self, Paths, Song};
use termamp_app::jobs::{Done, Job, Jobs};
use termamp_audio::{Analyzer, Engine, download};
use termamp_core::Station;
use termamp_core::genres::Genres;

use crate::settings::Settings;
use crate::state::{Command, Ffmpeg, State};
use crate::theme::{self, Depth};
use crate::ui;

/// Reads one of your lists. A damaged one is set aside, to be recovered by hand, and
/// the app starts without it.
fn load<T: DeserializeOwned>(path: &Path, what: &str, problems: &mut Vec<String>) -> Vec<T> {
    files::load_list(path).unwrap_or_else(|error| {
        let kept = files::set_aside(path).map(|p| format!(" It was kept as {}.", p.display())).unwrap_or_default();
        problems.push(format!("Couldn't read your {what}: {error:#}.{kept}"));
        Vec::new()
    })
}

/// How often the loop wakes up when nothing happens. Also the animation frame rate:
/// about 30 a second, and only while something moves.
const TICK: Duration = Duration::from_millis(33);

pub struct App {
    state: State,
    engine: Engine,
    paths: Paths,
    jobs: Jobs,
    analyzer: Analyzer,
    /// When the equalizer was last fed, for how fast its bars fall.
    last_spectrum: Instant,
    timezone: jiff::tz::TimeZone,
    /// Something changed since the last frame.
    dirty: bool,
}

impl App {
    pub fn new(mut engine: Engine, paths: Paths, depth: Depth) -> Self {
        let mut problems: Vec<String> = paths.note.iter().cloned().collect();
        let favorites: Vec<Station> = load(&paths.favorites, "stations", &mut problems);
        let recent: Vec<Station> = load(&paths.recent, "recently played list", &mut problems);
        let liked: Vec<Song> = load(&paths.liked, "liked songs", &mut problems);
        // Only a list of what played: if it can't be read, start a new one.
        let played = files::once_each(files::load_list(&paths.played).unwrap_or_default());

        let genres = match std::fs::read_to_string(&paths.genres) {
            Ok(text) => Genres::from_toml(&text).unwrap_or_else(|error| {
                problems.push(format!("{}: {error:#}. Using the built-in genres.", paths.genres.display()));
                Genres::builtin()
            }),
            Err(_) => Genres::builtin(),
        };

        let (themes, theme_problems) = theme::load_all(&paths.themes);
        problems.extend(theme_problems);
        let settings: Settings = files::load_json(&paths.settings);
        let (config, config_problem) = config::load(&paths.config);
        problems.extend(config_problem);
        let timezone = jiff::tz::TimeZone::system();
        let timezone_city = timezone.iana_name().and_then(config::timezone_city);
        let jobs = Jobs::new(&paths, config.units);

        // An ffmpeg that's installed comes first, then one downloaded before.
        if engine.ffmpeg().is_none() {
            engine.set_ffmpeg(download::ffmpeg_in(&paths.ffmpeg));
        }
        let mut state = State::new(engine.volume(), engine.ffmpeg().is_some(), favorites, recent);
        state.library.liked = liked;
        state.library.played = played;
        state.build = build_stamp();
        state.apply_settings(&settings, themes, depth);
        state.apply_config(config, timezone_city);
        state.places.towns = files::load_towns(&paths.towns);
        engine.set_volume(state.volume);
        if let Some(problem) = problems.pop() {
            state.say(problem);
        }
        jobs.load_index(paths.stations.clone(), genres);
        let mut app = Self {
            state,
            engine,
            paths,
            jobs,
            analyzer: Analyzer::new(),
            last_spectrum: Instant::now(),
            timezone,
            dirty: true,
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

    /// The terminal's loop. A window drives the app the same way: [`App::handle`] for
    /// each event, [`App::update`] about 30 times a second, and [`App::draw`] when
    /// [`App::needs_draw`].
    pub fn run(mut self, terminal: &mut DefaultTerminal) -> Result<()> {
        self.start();
        loop {
            if event::poll(TICK)? && self.handle(event::read()?) {
                return Ok(());
            }
            if self.update() {
                return Ok(());
            }
            if self.needs_draw() {
                terminal.draw(|frame| self.draw(frame))?;
            }
        }
    }

    /// The first commands: the top list, your city, ffmpeg.
    pub fn start(&mut self) {
        let first = self.state.start();
        self.execute(first);
    }

    /// A key, a click, the mouse moving or the window resizing. Returns true when it's
    /// time to quit.
    pub fn handle(&mut self, event: TermEvent) -> bool {
        let commands = match event {
            TermEvent::Key(key) if key.kind == KeyEventKind::Press => self.state.on_key(key, Instant::now()),
            // Moves arrive constantly while the mouse moves: draw again only when what
            // lights up under the pointer changes.
            TermEvent::Mouse(mouse) if mouse.kind == MouseEventKind::Moved => {
                self.dirty |= self.state.on_pointer(Position::new(mouse.column, mouse.row));
                return false;
            }
            TermEvent::Mouse(mouse) if !matches!(mouse.kind, MouseEventKind::Drag(_)) => {
                self.state.on_mouse(mouse, Instant::now())
            }
            TermEvent::Resize(..) => Vec::new(),
            _ => return false,
        };
        self.dirty = true;
        self.execute(commands)
    }

    /// Everything that happens without you: what the engine and the background jobs
    /// report, the clock, timers and the equalizer. Returns true when it's time to quit.
    pub fn update(&mut self) -> bool {
        for event in self.engine.poll() {
            let commands = self.state.on_engine(event);
            self.dirty = true;
            if self.execute(commands) {
                return true;
            }
        }
        self.dirty |= self.update_clock();
        for done in self.jobs.done() {
            let commands = self.on_done(done);
            self.dirty = true;
            if self.execute(commands) {
                return true;
            }
        }
        let commands = self.state.on_tick(Instant::now());
        if !commands.is_empty() {
            self.dirty = true;
            if self.execute(commands) {
                return true;
            }
        }
        if self.state.wants_spectrum() {
            let dt = self.last_spectrum.elapsed().as_secs_f32().min(0.1);
            let levels = self.analyzer.read(self.engine.tap(), self.state.eq_bars.max(1));
            self.state.on_spectrum(levels.as_deref(), dt);
        }
        self.last_spectrum = Instant::now();
        false
    }

    /// True when something changed or moves (the equalizer, the globe turning).
    pub fn needs_draw(&self) -> bool {
        self.dirty || self.state.is_animating()
    }

    pub fn draw(&mut self, frame: &mut Frame) {
        ui::draw(frame, &mut self.state);
        self.dirty = false;
    }

    /// What a background job brought back.
    fn on_done(&mut self, done: Done) -> Vec<Command> {
        let (state, now) = (&mut self.state, Instant::now());
        match done {
            Done::Results(generation, result) => state.on_results(generation, result),
            Done::Located(result) => {
                if let Some(problem) = state.places.on_located(result, now) {
                    state.say(problem);
                }
            }
            Done::Weather(key, result) => state.places.on_weather(key, result, now),
            Done::Town(key, result) => {
                if state.places.on_town(key, result, now) {
                    let _ = files::save_towns(&self.paths.towns, &state.places.towns); // only a cache
                }
            }
            Done::IndexProgress(count) => state.on_index_progress(count),
            Done::Index(index) => return state.on_index(*index),
            Done::IndexFailed(error) => state.on_index_failed(&error),
            Done::FfmpegProgress(percent) => return state.on_ffmpeg(Ffmpeg::Downloading(percent)),
            Done::Ffmpeg(Ok(path)) => {
                self.engine.set_ffmpeg(Some(path));
                return state.on_ffmpeg(Ffmpeg::Ready);
            }
            Done::Ffmpeg(Err(error)) => return state.on_ffmpeg(Ffmpeg::Missing(error)),
        }
        Vec::new()
    }

    /// Carries out commands. Returns true when it's time to quit.
    fn execute(&mut self, commands: Vec<Command>) -> bool {
        for command in commands {
            let library = &self.state.library;
            let saved = match command {
                Command::Play(station) => {
                    self.engine.play(&station);
                    // radio-browser asks apps to report plays; it drives the popularity list.
                    self.jobs.run(Job::CountClick(station.stationuuid.clone()));
                    Ok(())
                }
                Command::Stop => {
                    self.engine.stop();
                    Ok(())
                }
                Command::SetVolume(volume) => {
                    self.engine.set_volume(volume);
                    Ok(())
                }
                Command::Run(job) => {
                    self.jobs.run(job);
                    Ok(())
                }
                Command::SaveFavorites => files::save_stations(&self.paths.favorites, &library.favorites)
                    .map_err(|error| format!("Couldn't save the playlist: {error:#}")),
                Command::SaveRecent => files::save_stations(&self.paths.recent, &library.recent)
                    .map_err(|error| format!("Couldn't save the recently played list: {error:#}")),
                Command::SaveLiked => files::save_json(&self.paths.liked, &library.liked)
                    .map_err(|error| format!("Couldn't save your liked songs: {error:#}")),
                Command::SavePlayed => files::save_json(&self.paths.played, &library.played)
                    .map_err(|error| format!("Couldn't save the songs played: {error:#}")),
                Command::SaveSettings => files::save_json(&self.paths.settings, &self.state.settings())
                    .map_err(|error| format!("Couldn't save settings: {error:#}")),
                Command::Quit => return true,
            };
            if let Err(problem) = saved {
                self.state.say(problem);
            }
        }
        false
    }
}

/// This build, so the introduction opens once in each: when the program file was
/// written (a new build, or an update, writes a new one), or else the version.
fn build_stamp() -> String {
    std::env::current_exe()
        .and_then(|path| path.metadata())
        .and_then(|meta| meta.modified())
        .ok()
        .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or_else(|| env!("CARGO_PKG_VERSION").to_string(), |since| since.as_secs().to_string())
}
