//! The main loop: reads keys and clicks, runs [`Command`]s, feeds engine events and
//! what the background jobs bring back into [`State`], and redraws.

use std::path::Path;
use std::time::{Duration, Instant};

use anyhow::Result;
use image::RgbaImage;
use ratatui::crossterm::event::{self, Event as TermEvent, KeyEventKind, MouseEventKind};
use ratatui::layout::{Position, Rect};
use ratatui::{DefaultTerminal, Frame};
use serde::de::DeserializeOwned;
use termamp_app::config;
use termamp_app::files::{self, Paths, Song};
use termamp_app::jobs::{Job, Jobs};
use termamp_audio::{Analyzer, Engine, download};
use termamp_core::Station;
use termamp_core::genres::Genres;

use crate::action::Action;
use crate::pixels::{Picture, Pixels, cell_aspect};
use crate::settings::Settings;
use crate::state::{Command, State};
use crate::theme::{self, Depth};
use crate::view;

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
pub const TICK: Duration = Duration::from_millis(33);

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
    /// `pixels`: where pictures are shown, if they can be.
    pub fn new(mut engine: Engine, paths: Paths, depth: Depth, pixels: Option<Pixels>) -> Self {
        let mut problems: Vec<String> = Vec::new();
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
        let jobs = Jobs::new(&paths);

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
        state.cell_aspect = cell_aspect(pixels.as_ref());
        state.pixels = pixels;
        engine.set_volume(state.player.volume);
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

    /// The terminal's loop. The desktop app's window drives the app the same way:
    /// [`App::handle`] for each event, [`App::update`] about 30 times a second, and
    /// [`App::draw`] when [`App::needs_draw`], and then the [`App::pictures`].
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

    /// The app opens. The first commands: your city, ffmpeg.
    pub fn start(&mut self) {
        self.state.boot();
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
            TermEvent::Resize(..) => {
                self.state.cell_aspect = cell_aspect(self.state.pixels.as_ref()); // the font may have changed
                Vec::new()
            }
            _ => return false,
        };
        self.dirty = true;
        self.execute(commands)
    }

    /// As `q` does, whatever has the keys: silence at once, then the screen turns off.
    /// Returns true when it's time to quit: right away with motion off, or the second time.
    pub fn quit(&mut self) -> bool {
        self.dirty = true;
        let commands = self.state.update(Action::Quit);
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
            let commands = self.state.on_done(done);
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
        if self.state.player.wants_spectrum() {
            let dt = self.last_spectrum.elapsed().as_secs_f32().min(0.1);
            let levels = self.analyzer.read(self.engine.tap(), self.state.player.eq_bars.max(1));
            self.state.player.meter.feed(levels.as_deref(), dt);
        }
        self.last_spectrum = Instant::now();
        false
    }

    /// True when something changed or moves (the equalizer, the globe turning).
    pub fn needs_draw(&self) -> bool {
        self.dirty || self.state.is_animating()
    }

    pub fn draw(&mut self, frame: &mut Frame) {
        view::draw(frame, &mut self.state);
        self.dirty = false;
    }

    /// The pictures on screen and where they are, for a window to draw: the globe and the
    /// station's name. In a terminal they're sent with the rest.
    pub fn pictures(&self) -> impl Iterator<Item = (Rect, &RgbaImage)> {
        let State { globe, player, hits, .. } = &self.state;
        let globe = globe.painted.as_ref().map(|painted| (hits.map, &painted.picture));
        let name = player.title.as_ref().and_then(|painted| painted.picture.as_ref());
        let name = name.map(|(picture, _)| (hits.title, picture));
        globe.into_iter().chain(name).filter_map(|(area, picture)| match picture {
            Picture::Window { blocks, .. } => Some((area, blocks)),
            Picture::Terminal(_) => None,
        })
    }

    /// The window's cells have another shape: it's on a display with other pixels.
    pub fn set_pixels(&mut self, pixels: Pixels) {
        self.state.pixels = Some(pixels);
        self.handle(TermEvent::Resize(0, 0));
    }

    /// Carries out commands. Returns true when it's time to quit.
    fn execute(&mut self, commands: Vec<Command>) -> bool {
        for command in commands {
            let (library, paths) = (&self.state.library, &self.paths);
            match command {
                Command::Play(station) => {
                    self.engine.play(&station);
                    // radio-browser asks apps to report plays; it drives the popularity list.
                    self.jobs.run(Job::CountClick(station.stationuuid.clone()));
                }
                Command::Stop => self.engine.stop(),
                Command::SetVolume(volume) => self.engine.set_volume(volume),
                Command::SetFfmpeg(path) => self.engine.set_ffmpeg(Some(path)),
                Command::Run(job) => self.jobs.run(job),
                Command::SaveFavorites => {
                    self.saved("the playlist", files::save_stations(&paths.favorites, &library.favorites));
                }
                Command::SaveRecent => {
                    self.saved("the recently played list", files::save_stations(&paths.recent, &library.recent));
                }
                Command::SaveLiked => self.saved("your liked songs", files::save_json(&paths.liked, &library.liked)),
                Command::SavePlayed => self.saved("the songs played", files::save_json(&paths.played, &library.played)),
                Command::SaveSettings => {
                    self.saved("settings", files::save_json(&paths.settings, &self.state.settings()));
                }
                Command::SaveTowns => _ = files::save_towns(&paths.towns, &self.state.places.towns), // only a cache
                Command::Quit => return true,
            }
        }
        false
    }

    /// Says so when `what` couldn't be saved.
    fn saved(&mut self, what: &str, result: Result<()>) {
        if let Err(error) = result {
            self.state.say(format!("Couldn't save {what}: {error:#}"));
        }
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
