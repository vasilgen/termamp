//! Everything the screen shows, and how keys, clicks and events change it.
//!
//! No I/O here: input goes in, [`Command`]s come out, and [`crate::app`] carries them
//! out. That keeps this part easy to test.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::{Duration, Instant};

use radio_audio::Event;
use radio_core::Station;
use radio_core::index::{Index, Location, StationRef, Streams};
use radio_core::weather::{Place, Weather};
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use ratatui::layout::{Position, Rect};

use crate::bigtext;
use crate::browse::{Column, Context, Entries, Section, Sort, Source};
use crate::config::Config;
use crate::equalizer::{self, Meter};
use crate::globe::{MapStyle, Turn};
use crate::store::{Settings, Song, Towns};
use crate::theme::{Depth, Palette, Theme};

/// Wait this long after the last keystroke before searching the directory online
/// (before the station list has downloaded) or the local station list.
pub const ONLINE_SEARCH_DELAY: Duration = Duration::from_millis(400);
pub const LOCAL_SEARCH_DELAY: Duration = Duration::from_millis(120);
pub const MIN_SEARCH_CHARS: usize = 2;
/// Results per online search.
pub const LIST_LIMIT: usize = 100;
const RECENT_LIMIT: usize = 50;
/// How many of the songs played the app remembers.
const PLAYED_LIMIT: usize = 100;

/// The boxes under the lists, by their place in [`State::boxes`]: the songs played, and
/// stations like the one playing.
pub const PLAYED: usize = 0;
pub const SIMILAR: usize = 1;

/// Where a column is on screen: in the lists (its position in [`State::view`]), or in
/// one of the boxes under them ([`PLAYED`], [`SIMILAR`]). Keys act on one at a time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pane {
    List(usize),
    Box(usize),
}
const VOLUME_STEP: f32 = 0.05;
const MESSAGE_FOR: Duration = Duration::from_secs(5);
const PAGE: usize = 10;
const DOUBLE_CLICK: Duration = Duration::from_millis(400);
/// Weather stays fresh this long. After a failure (offline?), try again sooner.
const WEATHER_FOR: Duration = Duration::from_secs(15 * 60);
const WEATHER_RETRY: Duration = Duration::from_secs(2 * 60);

/// Weather is fetched and kept per 0.1° square of the map, about 11 km.
pub type WeatherKey = (i32, i32);

pub fn weather_key(latitude: f64, longitude: f64) -> WeatherKey {
    ((latitude * 10.0).round() as i32, (longitude * 10.0).round() as i32)
}

/// Towns are looked up and kept per 0.01° square, about a kilometre.
pub type TownKey = (i32, i32);

pub fn town_key(latitude: f64, longitude: f64) -> TownKey {
    ((latitude * 100.0).round() as i32, (longitude * 100.0).round() as i32)
}

/// OpenStreetMap asks for no more than one request a second.
const TOWN_EVERY: Duration = Duration::from_millis(1100);

/// What's known about the weather in one square.
#[derive(Debug, Default)]
pub struct WeatherEntry {
    /// The latest weather. Kept when a refresh fails: a bit old beats nothing.
    pub weather: Option<Weather>,
    fetched: Option<Instant>,
    pending: bool,
    failed: bool,
}

/// Something for the app to do.
#[derive(Debug, Clone, PartialEq)]
pub enum Command {
    Play(StationRef),
    Stop,
    SetVolume(f32),
    /// Search the directory online. An empty query means the top list; `#tag` searches tags.
    Search {
        query: String,
        generation: u64,
    },
    /// Download ffmpeg, for the stations that need it.
    GetFfmpeg,
    /// Find where a city is (for your clock and weather).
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
    SaveFavorites,
    SaveRecent,
    SaveLiked,
    /// The songs played changed.
    SavePlayed,
    /// Look a song up: on Spotify in its app if it's installed, otherwise on the web;
    /// on YouTube and Apple Music on the web.
    OpenSong {
        service: Service,
        query: String,
    },
    /// Theme, equalizer or volume changed.
    SaveSettings,
    Quit,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Playback {
    Connecting,
    Playing,
    Buffering,
    Reconnecting { attempt: usize, of: usize },
    Stopped,
    Failed(String),
}

impl Playback {
    pub fn is_active(&self) -> bool {
        matches!(self, Self::Connecting | Self::Playing | Self::Buffering | Self::Reconnecting { .. })
    }
}

pub struct NowPlaying {
    pub station: StationRef,
    pub playback: Playback,
    pub title: Option<String>,
    /// When the title last changed: long titles scroll, starting from the beginning.
    pub title_since: Instant,
    pub format: Option<String>,
    pub muffled: bool,
    /// When the sound started, and when it stopped (paused, ended or failed): how long
    /// it has played, like a classic player's display.
    pub started: Option<Instant>,
    pub paused: Option<Instant>,
}

impl NowPlaying {
    /// How long it has played: from when the sound started to now, or to when it
    /// stopped. None until the sound starts.
    pub fn elapsed(&self, now: Instant) -> Option<Duration> {
        let started = self.started?;
        Some(self.paused.unwrap_or(now).saturating_duration_since(started))
    }

    fn stop_the_clock(&mut self) {
        if self.started.is_some() && self.paused.is_none() {
            self.paused = Some(Instant::now());
        }
    }
}

/// Whether ffmpeg is there for the stations that need it.
#[derive(Debug, Clone, PartialEq)]
pub enum Ffmpeg {
    Ready,
    /// Being downloaded: how far, in percent.
    Downloading(u8),
    /// Not there, and why: not installed, or the download failed.
    Missing(String),
}

/// The box that says a station needs ffmpeg. It plays when ffmpeg is ready.
pub struct FfmpegPopup {
    pub station: StationRef,
    /// Why ffmpeg is needed, e.g. "HLS".
    pub format: String,
}

/// The local copy of the directory.
#[derive(Debug, Clone, PartialEq)]
pub enum IndexStatus {
    /// Reading the saved copy.
    Loading,
    /// First download: stations so far.
    Downloading(usize),
    Ready,
    /// Weekly refresh in the background: stations so far.
    Refreshing(usize),
    Failed(String),
}

/// Clickable things, recorded by [`crate::ui`] while drawing.
#[derive(Debug, Default)]
pub struct Hits {
    /// The list area of each column on screen (the boxes under the lists too), and
    /// where it is.
    pub columns: Vec<(Rect, Pane)>,
    pub search: Rect,
    pub player: Rect,
    /// The equalizer (click to change its style) and the volume wedge (click to set).
    pub equalizer: Rect,
    pub volume: Rect,
    /// The station's name in the player: a click changes how it's drawn.
    pub name: Rect,
    /// The globe.
    pub map: Rect,
    /// The map is under the player (a narrow window), where it folds into one line:
    /// `m` folds and unfolds it instead of changing its style.
    pub map_folds: bool,
    pub buttons: Vec<(Rect, Button)>,
    /// Keys that can be clicked, as if pressed: the hints at the bottom, the welcome's,
    /// "esc clears" in the search line.
    pub keys: Vec<(Rect, KeyCode)>,
    /// The same in the help or the ffmpeg popup, which take the clicks while open.
    pub overlay_keys: Vec<(Rect, KeyCode)>,
    /// Column titles, and the path to the columns scrolled out of view on the left: a
    /// click goes to that column (they're the back buttons).
    pub titles: Vec<(Rect, Pane)>,
    /// Boxes that are a button as a whole: the globe's, which folds it into a bar, and
    /// that bar, which opens it.
    pub panels: Vec<(Rect, Button)>,
}

/// What lights up under the mouse pointer, so it's plain what can be clicked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hover {
    /// A key, button or back arrow: drawn in the accent colour.
    Button(Rect),
    /// A box that's a button as a whole (the globe's, the bar it folds into): its
    /// border in the accent colour.
    Panel(Rect),
    /// A row of a list (not the selected one, which stands out already) or the volume:
    /// a faint bar under it.
    Faint(Rect),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Button {
    /// Pause the station that's playing, or play it again. (Live radio can't really
    /// pause: it stops, and plays again from what's on air now.) Before anything plays,
    /// the station played last.
    Play,
    /// Add it to favorites or remove it.
    Favorite,
    /// Like the song playing, or unlike it.
    Like,
    /// Favorite number n (from 0), on the welcome screen.
    PlayFavorite(usize),
    /// Fold the map under the player into one line, or unfold it.
    FoldMap,
    /// The station before or after it in the list it was played from.
    Previous,
    Next,
    /// The station's tag number n (from 0), under its name: lists the stations with
    /// it, as searching `#tag` does.
    Tag(usize),
}

/// The list a station was played from, as it was then: Next and Previous go through
/// it (a snapshot, so Recent reordering itself as you play doesn't get in the way).
#[derive(Debug, Clone)]
pub struct Queue {
    source: Source,
    stations: Vec<StationRef>,
    at: usize,
}

/// Something removed, and where it was, for undo.
#[derive(Debug, Clone)]
enum Removed {
    Favorite(usize, StationRef),
    Song(usize, Song),
}

/// Where `o` looks a song up.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Service {
    Spotify,
    YouTube,
    AppleMusic,
}

impl Service {
    pub const ALL: [Service; 3] = [Self::Spotify, Self::YouTube, Self::AppleMusic];

    pub fn name(self) -> &'static str {
        match self {
            Self::Spotify => "Spotify",
            Self::YouTube => "YouTube",
            Self::AppleMusic => "Apple Music",
        }
    }

    /// The key that picks it in the menu `o` opens.
    pub fn key(self) -> char {
        match self {
            Self::Spotify => 's',
            Self::YouTube => 'y',
            Self::AppleMusic => 'a',
        }
    }
}

/// What to search for: the title without the dash between artist and song, which only
/// gets in the way of the search.
pub fn song_query(title: &str) -> String {
    title.split_whitespace().filter(|word| !matches!(*word, "-" | "–" | "—" | "|")).collect::<Vec<_>>().join(" ")
}

impl Hits {
    fn column_at(&self, at: Position) -> Option<(Rect, Pane)> {
        self.columns.iter().copied().find(|(area, _)| area.contains(at))
    }

    /// True if the column was drawn: the boxes under the lists aren't in a short or a
    /// narrow window.
    fn shows(&self, pane: Pane) -> bool {
        self.columns.iter().any(|&(_, shown)| shown == pane)
    }

    fn button_at(&self, at: Position) -> Option<Button> {
        self.buttons.iter().find(|(area, _)| area.contains(at)).map(|&(_, button)| button)
    }
}

pub struct State {
    pub index: Option<Index>,
    pub index_status: IndexStatus,
    pub favorites: Vec<StationRef>,
    favorite_ids: HashSet<String>,
    /// The last favorite or liked song removed, for undo.
    removed: Option<Removed>,
    pub recent: Vec<StationRef>,
    /// Songs you liked, newest first. Set before [`State::start`].
    pub liked: Vec<Song>,
    /// The songs you've heard, newest first. Set before [`State::start`] too.
    pub played: Vec<Song>,
    /// Most played stations from the API, shown until the station list is ready.
    api_top: Vec<StationRef>,
    pub sort: Sort,
    /// Only the best stream of each station (`b`).
    pub best_streams: bool,

    /// The Finder columns, Library first.
    pub columns: Vec<Column>,
    focus: usize,
    /// The boxes under the lists: the songs played ([`PLAYED`]), and stations like the
    /// one playing ([`SIMILAR`]).
    pub boxes: Vec<Column>,
    /// The box keys act on, if they act on one (Tab goes there) instead of the lists.
    box_focus: Option<usize>,
    /// Search results, shown instead of the columns while there's a search.
    pub results: Option<Column>,
    /// Online results in their natural order, for re-sorting.
    online_results: Vec<StationRef>,

    pub search_text: String,
    pub search_active: bool,
    search_due: Option<Instant>,
    generation: u64,
    pending_query: String,
    pub loading: bool,
    pub list_error: Option<String>,

    pub now: Option<NowPlaying>,
    /// Where the station playing was played from, for Next and Previous.
    pub queue: Option<Queue>,
    pub volume: f32,
    pub ffmpeg: Ffmpeg,
    pub popup: Option<FfmpegPopup>,
    pub help: bool,
    pub message: Option<(String, Instant)>,
    /// For animations (spinner, scrolling titles).
    pub clock: Instant,

    pub theme: Theme,
    themes: Vec<Palette>,
    theme_index: usize,
    depth: Depth,
    pub eq_style: equalizer::Style,
    /// How the station's name is drawn: `T` or a click on it changes it.
    pub title_style: bigtext::Style,
    pub meter: Meter,
    /// How many bars the equalizer has room for, as last drawn.
    pub eq_bars: usize,
    pub map_style: MapStyle,
    /// In a narrow window the map under the player starts folded into one line.
    pub map_open: bool,
    /// A wide window's globe, folded into a bar under the player. Remembered.
    pub map_folded: bool,
    /// The song `o` looks up, while the menu asking where (Spotify, YouTube or Apple
    /// Music) is open.
    pub song_menu: Option<String>,
    /// Where the globe faces and where it's turning, once it has been drawn.
    pub globe: Option<Turn>,

    pub config: Config,
    /// Where you are, once found, for the header's weather.
    pub home: Option<Place>,
    /// The city to look for, and whether you named it (rather than the time zone).
    home_query: Option<(String, bool)>,
    home_retry: Option<Instant>,
    pub weather: HashMap<WeatherKey, WeatherEntry>,
    /// Towns found so far (kept on disk), the ones being looked up, the ones that
    /// couldn't be (and when), and when the last request went out.
    pub towns: Towns,
    towns_pending: HashSet<TownKey>,
    towns_failed: HashMap<TownKey, Instant>,
    town_asked: Option<Instant>,
    /// The last click on the equalizer: a double-click counts once.
    last_eq_click: Option<Instant>,
    /// The same for the station's name.
    last_title_click: Option<Instant>,
    /// Your offset from UTC in seconds, and the time (seconds since 1970), kept up to
    /// date by the app.
    pub local_offset: i32,
    pub now_unix: i64,

    pub hits: Hits,
    last_click: Option<(Instant, Pane, usize)>,
    /// Where the mouse pointer is, if it has moved over the app.
    pub pointer: Option<Position>,
}

impl State {
    pub fn new(volume: f32, ffmpeg_found: bool, favorites: Vec<Station>, recent: Vec<Station>) -> Self {
        let favorites: Vec<StationRef> = favorites.into_iter().map(Arc::new).collect();
        Self {
            index: None,
            index_status: IndexStatus::Loading,
            favorite_ids: favorites.iter().map(|s| s.stationuuid.clone()).collect(),
            favorites,
            removed: None,
            recent: recent.into_iter().map(Arc::new).collect(),
            liked: Vec::new(),
            played: Vec::new(),
            api_top: Vec::new(),
            sort: Sort::Natural,
            best_streams: false,
            columns: Vec::new(),
            boxes: Vec::new(),
            box_focus: None,
            focus: 0,
            results: None,
            online_results: Vec::new(),
            search_text: String::new(),
            search_active: false,
            search_due: None,
            generation: 0,
            pending_query: String::new(),
            loading: false,
            list_error: None,
            now: None,
            queue: None,
            volume,
            ffmpeg: if ffmpeg_found { Ffmpeg::Ready } else { Ffmpeg::Missing("not installed".into()) },
            popup: None,
            help: false,
            message: None,
            clock: Instant::now(),
            theme: Theme::default(),
            themes: Palette::builtin(),
            theme_index: 0,
            depth: Depth::TrueColor,
            eq_style: equalizer::Style::default(),
            title_style: bigtext::Style::default(),
            meter: Meter::default(),
            eq_bars: 20,
            map_style: MapStyle::default(),
            map_open: false,
            map_folded: false,
            song_menu: None,
            globe: None,
            config: Config::default(),
            home: None,
            home_query: None,
            home_retry: None,
            weather: HashMap::new(),
            towns: Towns::new(),
            towns_pending: HashSet::new(),
            towns_failed: HashMap::new(),
            town_asked: None,
            last_eq_click: None,
            last_title_click: None,
            local_offset: 0,
            now_unix: 0,
            hits: Hits::default(),
            last_click: None,
            pointer: None,
        }
    }

    /// Themes to choose from, and what was chosen last time.
    pub fn apply_settings(&mut self, settings: &Settings, themes: Vec<Palette>, depth: Depth) {
        self.themes = if themes.is_empty() { Palette::builtin() } else { themes };
        self.depth = depth;
        self.theme_index = settings
            .theme
            .as_ref()
            .and_then(|name| self.themes.iter().position(|p| p.name.eq_ignore_ascii_case(name)))
            .unwrap_or(0);
        self.theme = Theme::new(&self.themes[self.theme_index], depth);
        self.eq_style = settings.equalizer;
        self.title_style = settings.title;
        self.map_style = settings.map;
        self.map_folded = settings.map_folded;
        self.best_streams = settings.best_streams;
        if let Some(volume) = settings.volume {
            self.volume = volume.clamp(0.0, 1.0);
        }
    }

    /// The config file, and the city in the time zone's name for when it names none.
    pub fn apply_config(&mut self, config: Config, timezone_city: Option<String>) {
        let named = config.city.as_ref().map(|city| city.trim().to_string()).filter(|city| !city.is_empty());
        self.home_query = match named {
            Some(city) => Some((city, true)),
            None => timezone_city.map(|city| (city, false)),
        };
        self.config = config;
    }

    pub fn settings(&self) -> Settings {
        Settings {
            theme: Some(self.theme.name.clone()),
            equalizer: self.eq_style,
            title: self.title_style,
            volume: Some(self.volume),
            best_streams: self.best_streams,
            map: self.map_style,
            map_folded: self.map_folded,
        }
    }

    /// Opens on Favorites when there are some (it's what you come back for), otherwise
    /// on the top list, which loads online while the station list downloads.
    pub fn start(&mut self) -> Vec<Command> {
        let section = if self.favorites.is_empty() { Section::Top } else { Section::Favorites };
        let library = self.new_column(Source::Library);
        self.columns = vec![library];
        self.boxes = vec![self.new_column(Source::Played), self.new_column(Source::Similar)];
        let row = Section::ALL.iter().position(|&s| s == section).unwrap_or(0);
        self.select(0, row);
        self.focus = 1;
        if !self.columns[1].is_empty() {
            self.select(1, 0);
        }
        let mut commands = Vec::new();
        if self.index.is_none() {
            self.generation += 1;
            self.loading = true;
            self.pending_query.clear();
            commands.push(Command::Search { query: String::new(), generation: self.generation });
        }
        if self.config.weather
            && let Some((city, _)) = &self.home_query
        {
            commands.push(Command::Locate(city.clone()));
        }
        commands.extend(self.get_ffmpeg());
        commands
    }

    // ---- what's on screen ----------------------------------------------------------

    /// The columns on screen: the search results, or the Finder columns.
    pub fn view(&self) -> &[Column] {
        match &self.results {
            Some(results) => std::slice::from_ref(results),
            None => &self.columns,
        }
    }

    pub fn view_mut(&mut self) -> &mut [Column] {
        match &mut self.results {
            Some(results) => std::slice::from_mut(results),
            None => &mut self.columns,
        }
    }

    /// The list column in focus, as a position in [`State::view`] (whether keys act on
    /// it, or on a box under the lists).
    pub fn focus(&self) -> usize {
        if self.results.is_some() { 0 } else { self.focus }
    }

    /// Where keys act: a list column, or a box under the lists.
    pub fn pane(&self) -> Pane {
        match self.box_focus {
            Some(i) => Pane::Box(i),
            None => Pane::List(self.focus()),
        }
    }

    pub fn column(&self, pane: Pane) -> Option<&Column> {
        match pane {
            Pane::List(col) => self.view().get(col),
            Pane::Box(i) => self.boxes.get(i),
        }
    }

    pub fn column_mut(&mut self, pane: Pane) -> Option<&mut Column> {
        match pane {
            Pane::List(col) => self.view_mut().get_mut(col),
            Pane::Box(i) => self.boxes.get_mut(i),
        }
    }

    /// The column keys act on.
    pub fn focused(&self) -> Option<&Column> {
        self.column(self.pane())
    }

    /// The station under the cursor, if the cursor is on a station.
    pub fn selected_station(&self) -> Option<&StationRef> {
        self.focused()?.selected_station()
    }

    /// The station `f` acts on: the selected one, or the one playing.
    pub fn target_station(&self) -> Option<StationRef> {
        self.selected_station().cloned().or_else(|| self.now.as_ref().map(|now| now.station.clone()))
    }

    pub fn is_favorite(&self, uuid: &str) -> bool {
        self.favorite_ids.contains(uuid)
    }

    /// True if this station is playing (or connecting).
    /// Which streams the lists show. Without ffmpeg, the best one that plays without it.
    pub fn streams(&self) -> Streams {
        match (self.best_streams, self.ffmpeg == Ffmpeg::Ready) {
            (false, _) => Streams::All,
            (true, true) => Streams::Best,
            (true, false) => Streams::BestWithoutFfmpeg,
        }
    }

    pub fn is_playing(&self, uuid: &str) -> bool {
        self.now.as_ref().is_some_and(|now| now.playback.is_active() && now.station.stationuuid == uuid)
    }

    /// True while something on screen moves, so the app keeps redrawing.
    pub fn is_animating(&self) -> bool {
        self.loading
            || self.message.is_some()
            || self.now.as_ref().is_some_and(|now| now.playback == Playback::Playing)
            || !self.meter.is_still()
            || matches!(
                self.index_status,
                IndexStatus::Loading | IndexStatus::Downloading(_) | IndexStatus::Refreshing(_)
            )
            || self.now.as_ref().is_some_and(|now| {
                matches!(now.playback, Playback::Connecting | Playback::Buffering | Playback::Reconnecting { .. })
            })
            || self.globe.is_some_and(|globe| globe.is_turning(Instant::now()))
    }

    /// True when the equalizer needs fresh levels: it's on, and music plays or the
    /// bars are still falling.
    pub fn wants_spectrum(&self) -> bool {
        self.eq_style != equalizer::Style::Off
            && (self.now.as_ref().is_some_and(|now| now.playback.is_active()) || !self.meter.is_still())
    }

    /// New equalizer levels (`None`: no sound), `dt` seconds after the last ones.
    pub fn on_spectrum(&mut self, levels: Option<&[f32]>, dt: f32) {
        self.meter.feed(levels, dt);
    }

    /// Why columns that need the station list are empty.
    fn waiting_text(&self) -> String {
        match &self.index_status {
            IndexStatus::Loading => "Loading the station list…".into(),
            IndexStatus::Downloading(count) => {
                format!("Downloading the station list (first run only)… {} stations so far.", thousands(*count))
            }
            IndexStatus::Failed(error) => format!("Couldn't download the station list: {error}. Restart to try again."),
            IndexStatus::Ready | IndexStatus::Refreshing(_) => String::new(),
        }
    }

    fn new_column(&self, source: Source) -> Column {
        let waiting = self.waiting_text();
        let context = self.context(&waiting);
        Column::new(source, &context)
    }

    fn context<'a>(&'a self, waiting: &'a str) -> Context<'a> {
        Context {
            index: self.index.as_ref(),
            favorites: &self.favorites,
            recent: &self.recent,
            liked: &self.liked,
            played: &self.played,
            playing: self.now.as_ref().map(|now| &now.station),
            api_top: &self.api_top,
            sort: self.sort,
            streams: self.streams(),
            waiting,
        }
    }

    /// Rebuilds the columns whose source matches, keeping selections.
    fn refresh_where(&mut self, matches: impl Fn(&Source) -> bool) {
        let waiting = self.waiting_text();
        let mut columns = std::mem::take(&mut self.columns);
        let mut boxes = std::mem::take(&mut self.boxes);
        let mut results = self.results.take();
        {
            let context = self.context(&waiting);
            for column in columns.iter_mut().chain(boxes.iter_mut()).filter(|column| matches(&column.source)) {
                column.rebuild(&context);
            }
            if let Some(results) = results.as_mut().filter(|results| matches(&results.source)) {
                if context.index.is_some() {
                    results.rebuild(&context);
                } else {
                    results.resort(&self.online_results, self.sort);
                }
            }
        }
        self.columns = columns;
        self.boxes = boxes;
        self.results = results;
        self.fix_chain();
    }

    fn refresh(&mut self) {
        self.refresh_where(|_| true);
    }

    /// After a rebuild a selection may have moved to another entry: make sure each
    /// column still shows what the one before it has selected.
    fn fix_chain(&mut self) {
        for col in 0..self.columns.len().saturating_sub(1) {
            let opens = self.columns[col].selected_item().map(|item| &item.opens);
            if opens != Some(&self.columns[col + 1].source) {
                self.open_next(col);
                break;
            }
        }
        self.focus = self.focus.min(self.columns.len().saturating_sub(1));
        let focus = self.focus();
        if let Some(column) = self.view_mut().get_mut(focus)
            && column.selected().is_none()
            && !column.is_empty()
        {
            column.table.select(Some(0));
        }
    }

    // ---- moving around ----------------------------------------------------------------

    /// Selects a row. In a menu that also opens the entry in the next column.
    fn select(&mut self, col: usize, row: usize) {
        let Some(column) = self.view_mut().get_mut(col) else { return };
        if row >= column.len() {
            return;
        }
        column.table.select(Some(row));
        if self.results.is_none() {
            self.open_next(col);
        }
    }

    /// Replaces the columns after `col` with what its selected entry opens.
    fn open_next(&mut self, col: usize) {
        self.columns.truncate(col + 1);
        if let Some(source) = self.columns[col].selected_item().map(|item| item.opens.clone()) {
            let column = self.new_column(source);
            self.columns.push(column);
        }
    }

    /// Selects a row in a list column or a box.
    fn select_in(&mut self, pane: Pane, row: usize) {
        match pane {
            Pane::List(col) => self.select(col, row),
            Pane::Box(i) => {
                if let Some(column) = self.boxes.get_mut(i).filter(|column| row < column.len()) {
                    column.table.select(Some(row));
                }
            }
        }
    }

    /// The boxes under the lists that are on screen, from [`crate::ui`] before it draws:
    /// keys stay off a box that isn't (in a short or narrow window).
    pub fn keep_focus_on_screen(&mut self, shown: &[usize]) {
        if self.box_focus.is_some_and(|i| !shown.contains(&i)) {
            self.box_focus = None;
        }
    }

    /// Gives a list column or a box the keys.
    fn focus_pane(&mut self, pane: Pane) {
        match pane {
            Pane::List(col) => {
                self.box_focus = None;
                self.focus_column(col);
            }
            Pane::Box(i) => {
                self.box_focus = Some(i);
                if let Some(column) = self.boxes.get_mut(i)
                    && column.selected().is_none()
                    && !column.is_empty()
                {
                    column.table.select(Some(0));
                }
            }
        }
    }

    /// Tab (`by` 1) or Shift-Tab (−1): from the lists to the boxes under them and back,
    /// the ones on screen.
    fn cycle_pane(&mut self, by: isize) {
        let mut panes = vec![Pane::List(self.focus())];
        panes.extend([Pane::Box(PLAYED), Pane::Box(SIMILAR)].into_iter().filter(|&pane| self.hits.shows(pane)));
        let at = panes.iter().position(|&pane| pane == self.pane()).unwrap_or(0);
        let next = panes[(at as isize + by).rem_euclid(panes.len() as isize) as usize];
        self.focus_pane(next);
    }

    fn move_cursor(&mut self, code: KeyCode) {
        let pane = self.pane();
        let Some(column) = self.column(pane) else { return };
        if column.is_empty() {
            return;
        }
        let last = column.len() - 1;
        let current = column.selected();
        let next = match (code, current) {
            (KeyCode::Up | KeyCode::Char('k'), Some(row)) => row.saturating_sub(1),
            (KeyCode::Down | KeyCode::Char('j'), Some(row)) => (row + 1).min(last),
            (KeyCode::Up | KeyCode::Down | KeyCode::Char('j' | 'k'), None) => 0,
            (KeyCode::PageUp, _) => current.unwrap_or(0).saturating_sub(PAGE),
            (KeyCode::PageDown, _) => (current.unwrap_or(0) + PAGE).min(last),
            (KeyCode::Home | KeyCode::Char('g'), _) => 0,
            (KeyCode::End | KeyCode::Char('G'), _) => last,
            _ => return,
        };
        if Some(next) != current {
            self.select_in(pane, next);
        }
    }

    /// Into the next column (Finder's →). Under the lists: to the box on the right.
    fn go_right(&mut self) {
        if self.box_focus.is_some() {
            if self.hits.shows(Pane::Box(SIMILAR)) {
                self.focus_pane(Pane::Box(SIMILAR));
            }
            return;
        }
        if self.results.is_some() {
            return;
        }
        if self.columns[self.focus].selected().is_none() {
            self.select(self.focus, 0);
        }
        if self.focus + 1 < self.columns.len() {
            self.focus += 1;
            if self.columns[self.focus].selected().is_none() {
                self.select(self.focus, 0);
            }
        }
    }

    fn go_left(&mut self) {
        if self.box_focus.is_some() {
            self.focus_pane(Pane::Box(PLAYED));
            return;
        }
        if self.results.is_none() {
            self.focus = self.focus.saturating_sub(1);
        }
    }

    fn focus_column(&mut self, col: usize) {
        if self.results.is_none() && col < self.columns.len() {
            self.focus = col;
        }
    }

    // ---- keys -------------------------------------------------------------------------

    pub fn on_key(&mut self, key: KeyEvent, now: Instant) -> Vec<Command> {
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        let shift = key.modifiers.contains(KeyModifiers::SHIFT);
        if ctrl && key.code == KeyCode::Char('c') {
            return vec![Command::Quit];
        }
        if self.popup.is_some() {
            return self.on_popup_key(key);
        }
        if self.song_menu.is_some() {
            return self.on_song_menu_key(key);
        }
        if self.help {
            if matches!(key.code, KeyCode::Esc | KeyCode::Enter | KeyCode::Char('q' | '?')) {
                self.help = false;
            }
            return Vec::new();
        }
        if self.search_active {
            return self.on_search_key(key, ctrl, now);
        }
        match key.code {
            KeyCode::Char('q') => return vec![Command::Quit],
            KeyCode::Char('/') => self.search_active = true,
            KeyCode::Tab => self.cycle_pane(1),
            KeyCode::BackTab => self.cycle_pane(-1),
            KeyCode::Esc if self.box_focus.is_some() => self.box_focus = None,
            KeyCode::Esc if self.results.is_some() || !self.search_text.is_empty() => {
                self.search_text.clear();
                return self.text_changed(now);
            }
            KeyCode::Enter => return self.enter(),
            KeyCode::Right | KeyCode::Char('l') => self.go_right(),
            KeyCode::Left | KeyCode::Char('h') | KeyCode::Backspace => self.go_left(),
            KeyCode::Char(' ') => return self.toggle(),
            KeyCode::Char('f') => match self.target_station() {
                Some(station) => return self.toggle_favorite(station),
                None => self.say("Select a station first, then press f.".into()),
            },
            KeyCode::Char('u') => return self.undo_remove(),
            KeyCode::Char('L') => return self.toggle_like(),
            KeyCode::Char('o') => return self.open_song_menu(),
            KeyCode::Char('J') => return self.move_favorite(1),
            KeyCode::Char('K') => return self.move_favorite(-1),
            KeyCode::Down if shift => return self.move_favorite(1),
            KeyCode::Up if shift => return self.move_favorite(-1),
            KeyCode::Char(digit @ '1'..='9') => return self.play_favorite(digit as usize - '1' as usize),
            KeyCode::Char('s') => self.cycle_sort(),
            KeyCode::Char('b') => return self.toggle_best_streams(),
            KeyCode::Char('+' | '=') => return self.change_volume(VOLUME_STEP),
            KeyCode::Char('-' | '_') => return self.change_volume(-VOLUME_STEP),
            KeyCode::Char('?') => self.help = true,
            KeyCode::Char('e') => return self.cycle_equalizer(),
            KeyCode::Char('T') => return self.cycle_title(),
            KeyCode::Char('t') => return self.cycle_theme(),
            KeyCode::Char('m') => return self.fold_map(),
            KeyCode::Char('M') => return self.toggle_globe(),
            KeyCode::Char('n' | '>') => return self.step(1),
            KeyCode::Char('p' | '<') => return self.step(-1),
            code => self.move_cursor(code),
        }
        Vec::new()
    }

    fn enter(&mut self) -> Vec<Command> {
        if self.selected_song().is_some() {
            return self.open_song_menu();
        }
        match self.selected_station().cloned() {
            Some(station) => {
                let (pane, row) = (self.pane(), self.focused().and_then(Column::selected).unwrap_or(0));
                self.play_from(pane, row, station)
            }
            None => {
                self.go_right();
                Vec::new()
            }
        }
    }

    fn on_search_key(&mut self, key: KeyEvent, ctrl: bool, now: Instant) -> Vec<Command> {
        match key.code {
            KeyCode::Esc => self.search_active = false,
            KeyCode::Enter => {
                self.search_active = false;
                if self.search_due.is_some() {
                    self.search_due = Some(now); // search now instead of waiting
                    return self.on_tick(now);
                }
            }
            KeyCode::Backspace => {
                self.search_text.pop();
                return self.text_changed(now);
            }
            KeyCode::Char('u') if ctrl => {
                self.search_text.clear();
                return self.text_changed(now);
            }
            KeyCode::Char(c) if !ctrl => {
                self.search_text.push(c);
                return self.text_changed(now);
            }
            code => self.move_cursor(code),
        }
        Vec::new()
    }

    fn on_popup_key(&mut self, key: KeyEvent) -> Vec<Command> {
        match key.code {
            KeyCode::Esc | KeyCode::Enter | KeyCode::Char('q') => self.popup = None,
            KeyCode::Char('r') => return self.get_ffmpeg(),
            _ => {}
        }
        Vec::new()
    }

    // ---- mouse ------------------------------------------------------------------------

    /// The mouse pointer moved to `at`. True if what lights up under it changed, so the
    /// screen needs drawing again (most moves don't change it, and draw nothing).
    pub fn on_pointer(&mut self, at: Position) -> bool {
        let before = self.hover();
        self.pointer = Some(at);
        self.hover() != before
    }

    /// What's under the mouse pointer and can be clicked, from where things were on the
    /// last screen drawn: the smallest key, button or back arrow there (a key inside a
    /// hint wins over the whole hint), or else a row of a list. While the help or the
    /// ffmpeg box is open, only their keys.
    pub fn hover(&self) -> Option<Hover> {
        let at = self.pointer?;
        let smallest =
            |areas: Vec<Rect>| areas.into_iter().filter(|area| area.contains(at)).min_by_key(|area| area.area());
        if self.popup.is_some() || self.help || self.song_menu.is_some() {
            return smallest(self.hits.overlay_keys.iter().map(|&(area, _)| area).collect()).map(Hover::Button);
        }
        let clickable = (self.hits.keys.iter().map(|&(area, _)| area))
            .chain(self.hits.titles.iter().map(|&(area, _)| area))
            .chain(self.hits.buttons.iter().map(|&(area, _)| area))
            .collect();
        if let Some(area) = smallest(clickable) {
            return Some(Hover::Button(area));
        }
        if let Some(&(area, _)) = self.hits.panels.iter().find(|(area, _)| area.contains(at)) {
            return Some(Hover::Panel(area));
        }
        // The volume, the equalizer and the name: a faint bar, as they're big.
        if let Some(area) =
            [self.hits.volume, self.hits.equalizer, self.hits.name].into_iter().find(|area| area.contains(at))
        {
            return Some(Hover::Faint(area));
        }
        let (area, pane) = self.hits.column_at(at)?;
        let column = self.column(pane)?;
        let row = column.table.offset() + usize::from(at.y - area.y);
        let selected = self.pane() == pane && column.selected() == Some(row);
        (row < column.len() && !selected).then_some(Hover::Faint(Rect { y: at.y, height: 1, ..area }))
    }

    pub fn on_mouse(&mut self, mouse: MouseEvent, now: Instant) -> Vec<Command> {
        let at = Position::new(mouse.column, mouse.row);
        self.pointer = Some(at);
        if self.popup.is_some() || self.help || self.song_menu.is_some() {
            if !matches!(mouse.kind, MouseEventKind::Down(_)) {
                return Vec::new();
            }
            let key = self.hits.overlay_keys.iter().find(|(area, _)| area.contains(at)).map(|&(_, code)| code);
            if self.popup.is_some() {
                return key.map(|code| self.on_key(KeyEvent::from(code), now)).unwrap_or_default();
            }
            if self.song_menu.is_some() {
                // A service does what it says; anywhere else closes the menu.
                return match key {
                    Some(code) => self.on_key(KeyEvent::from(code), now),
                    None => {
                        self.song_menu = None;
                        Vec::new()
                    }
                };
            }
            // A key in the help does what it says; anywhere else closes it. The ones
            // whose setting the help shows keep it open, so you see it change.
            self.help = false;
            let Some(code) = key else { return Vec::new() };
            let commands = self.on_key(KeyEvent::from(code), now);
            if matches!(code, KeyCode::Char('e' | 'T' | 'M' | 't' | 's' | 'b')) {
                self.help = true;
            }
            return commands;
        }
        match mouse.kind {
            MouseEventKind::ScrollDown | MouseEventKind::ScrollUp if self.hits.player.contains(at) => {
                let step = if mouse.kind == MouseEventKind::ScrollUp { VOLUME_STEP } else { -VOLUME_STEP };
                self.change_volume(step)
            }
            MouseEventKind::ScrollDown | MouseEventKind::ScrollUp => {
                if let Some((_, pane)) = self.hits.column_at(at) {
                    self.focus_pane(pane);
                    let code = if mouse.kind == MouseEventKind::ScrollDown { KeyCode::Down } else { KeyCode::Up };
                    self.move_cursor(code);
                }
                Vec::new()
            }
            MouseEventKind::Down(MouseButton::Left) => self.on_click(at, now),
            _ => Vec::new(),
        }
    }

    /// Click selects; clicking the selected station (or double-clicking) plays it;
    /// clicking the star column adds or removes a favorite.
    fn on_click(&mut self, at: Position, now: Instant) -> Vec<Command> {
        if let Some(&(_, code)) = self.hits.keys.iter().find(|(area, _)| area.contains(at)) {
            return self.on_key(KeyEvent::from(code), now);
        }
        if let Some(&(_, pane)) = self.hits.titles.iter().find(|(area, _)| area.contains(at)) {
            self.search_active = false;
            self.focus_pane(pane);
            return Vec::new();
        }
        if self.hits.search.contains(at) {
            self.search_active = true;
            return Vec::new();
        }
        self.search_active = false;
        if self.hits.volume.contains(at) {
            // The wedge has one step per cell: the cell clicked is the new top.
            let cells = f32::from(self.hits.volume.width.max(1));
            self.volume = f32::from(at.x - self.hits.volume.x + 1) / cells;
            return vec![Command::SetVolume(self.volume), Command::SaveSettings];
        }
        if self.hits.equalizer.contains(at) {
            // Small or big: a click never turns it off (e does) but does turn it on,
            // and a double-click doesn't switch it there and back.
            if self.last_eq_click.is_some_and(|when| now.duration_since(when) <= DOUBLE_CLICK) {
                return Vec::new();
            }
            self.last_eq_click = Some(now);
            self.eq_style = match self.eq_style {
                equalizer::Style::Bar => equalizer::Style::Big,
                equalizer::Style::Big | equalizer::Style::Off => equalizer::Style::Bar,
            };
            self.say(format!("Equalizer: {}. Click it or press e to change.", self.eq_style.label()));
            return vec![Command::SaveSettings];
        }
        if self.hits.name.contains(at) {
            // Like the equalizer: a double-click doesn't switch it twice.
            if self.last_title_click.is_some_and(|when| now.duration_since(when) <= DOUBLE_CLICK) {
                return Vec::new();
            }
            self.last_title_click = Some(now);
            return self.cycle_title();
        }
        if let Some(button) = self.hits.button_at(at) {
            return self.press(button);
        }
        if let Some(&(_, button)) = self.hits.panels.iter().find(|(area, _)| area.contains(at)) {
            return self.press(button);
        }
        if self.hits.player.contains(at) {
            return Vec::new();
        }
        let Some((area, pane)) = self.hits.column_at(at) else { return Vec::new() };
        let Some(column) = self.column(pane) else { return Vec::new() };
        let row = column.table.offset() + usize::from(at.y - area.y);
        let in_list = row < column.len();
        let was_current = self.pane() == pane && column.selected() == Some(row);
        let station = column.station_at(row).cloned();
        let song = column.song_at(row).is_some();
        self.focus_pane(pane);
        if !in_list {
            return Vec::new();
        }
        let double = self
            .last_click
            .is_some_and(|(when, p, r)| p == pane && r == row && now.duration_since(when) <= DOUBLE_CLICK);
        self.last_click = Some((now, pane, row));
        if !was_current {
            self.select_in(pane, row);
        }
        if song {
            // The heart likes or unlikes it; a double-click looks it up.
            return if at.x == area.x {
                self.toggle_like()
            } else if double {
                self.open_song_menu()
            } else {
                Vec::new()
            };
        }
        match station {
            Some(station) if at.x == area.x => self.toggle_favorite(station),
            Some(station) if (was_current || double) && !self.is_playing(&station.stationuuid) => {
                self.play_from(pane, row, station)
            }
            None if double => {
                self.go_right();
                Vec::new()
            }
            _ => Vec::new(),
        }
    }

    /// The buttons in the Now playing panel act on the station playing.
    fn press(&mut self, button: Button) -> Vec<Command> {
        match button {
            Button::Play => return self.toggle(),
            Button::PlayFavorite(number) => return self.play_favorite(number),
            Button::FoldMap => return self.fold_map(),
            _ => {}
        }
        let Some(station) = self.now.as_ref().map(|now| now.station.clone()) else { return Vec::new() };
        match button {
            Button::Favorite => self.toggle_favorite(station),
            Button::Like => self.toggle_like(),
            Button::Previous => self.step(-1),
            Button::Next => self.step(1),
            Button::Tag(n) => station.tag_list().nth(n).map(|tag| self.search_tag(&tag)).unwrap_or_default(),
            Button::Play | Button::PlayFavorite(_) | Button::FoldMap => Vec::new(),
        }
    }

    // ---- favorites ----------------------------------------------------------------------

    fn toggle_favorite(&mut self, station: StationRef) -> Vec<Command> {
        let name = station.display_name().to_string();
        if let Some(position) = self.favorites.iter().position(|s| s.stationuuid == station.stationuuid) {
            let removed = self.favorites.remove(position);
            self.favorite_ids.remove(&removed.stationuuid);
            self.removed = Some(Removed::Favorite(position, removed));
            self.say(format!("Removed “{name}” from favorites. Press u to undo."));
        } else {
            self.favorite_ids.insert(station.stationuuid.clone());
            self.favorites.push(station);
            let number = self.favorites.len();
            self.say(if number <= 9 {
                format!("★ Added “{name}”. Press {number} to play it from anywhere.")
            } else {
                format!("★ Added “{name}” to favorites.")
            });
        }
        self.refresh_where(|source| matches!(source, Source::Library) || source.is_favorites());
        vec![Command::SaveFavorites]
    }

    fn undo_remove(&mut self) -> Vec<Command> {
        let (position, station) = match self.removed.take() {
            None => {
                self.say("Nothing to undo.".into());
                return Vec::new();
            }
            Some(Removed::Song(position, song)) => {
                if self.is_liked(&song.title) {
                    return Vec::new();
                }
                self.say(format!("♥ “{}” is back in liked songs.", song.title));
                self.liked.insert(position.min(self.liked.len()), song);
                self.refresh_liked();
                return vec![Command::SaveLiked];
            }
            Some(Removed::Favorite(position, station)) => (position, station),
        };
        if self.is_favorite(&station.stationuuid) {
            return Vec::new();
        }
        self.say(format!("★ “{}” is back in favorites.", station.display_name()));
        self.favorite_ids.insert(station.stationuuid.clone());
        self.favorites.insert(position.min(self.favorites.len()), station);
        self.refresh_where(|source| matches!(source, Source::Library) || source.is_favorites());
        vec![Command::SaveFavorites]
    }

    /// Moves the selected favorite up or down the list.
    fn move_favorite(&mut self, by: isize) -> Vec<Command> {
        let in_favorites = self.focused().is_some_and(|column| column.source.is_favorites());
        if !in_favorites || self.sort != Sort::Natural {
            self.say("Reorder in Favorites, sorted by your order (s).".into());
            return Vec::new();
        }
        let Some(row) = self.focused().and_then(Column::selected) else { return Vec::new() };
        let Some(target) = row.checked_add_signed(by).filter(|&target| target < self.favorites.len()) else {
            return Vec::new();
        };
        self.favorites.swap(row, target);
        self.refresh_where(Source::is_favorites); // the cursor follows the station
        vec![Command::SaveFavorites]
    }

    fn play_favorite(&mut self, number: usize) -> Vec<Command> {
        match self.favorites.get(number).cloned() {
            Some(station) => {
                let stations = self.favorites.clone();
                self.queue = Some(Queue { source: Source::Section(Section::Favorites), stations, at: number });
                self.play(station)
            }
            None => {
                self.say(format!("No favorite #{} yet. Press f on a station to add it.", number + 1));
                Vec::new()
            }
        }
    }

    fn cycle_sort(&mut self) {
        self.sort = self.sort.next();
        self.refresh_where(|source| {
            !matches!(
                source,
                Source::Library
                    | Source::Section(Section::Countries | Section::Genres | Section::Tags)
                    | Source::Country(_)
                    | Source::Genre(_)
            )
        });
        let label = self.focused().map_or("", |column| self.sort.label(&column.source));
        self.say(format!("Sorted {label}."));
    }

    /// Every stream of each station, or only the best one.
    fn toggle_best_streams(&mut self) -> Vec<Command> {
        self.best_streams = !self.best_streams;
        self.refresh();
        if let Some(results) = &mut self.results
            && self.index.is_none()
        {
            // Online results (before the station list is ready) can't be grouped.
            results.resort(&self.online_results, self.sort);
        }
        let hidden = self.index.as_ref().map(|index| index.count(Streams::All) - index.count(self.streams()));
        self.say(match (self.best_streams, hidden) {
            (true, Some(hidden)) => {
                format!("Best stream of each station: {} extra streams hidden. b shows them all.", thousands(hidden))
            }
            (true, None) => "Best stream of each station, once the station list is ready. b shows them all.".into(),
            (false, _) => "Every stream of each station. b shows only the best.".into(),
        });
        vec![Command::SaveSettings]
    }

    // ---- look -------------------------------------------------------------------------

    /// `T`, or a click on the name: the next way of drawing it (pixel letters, large,
    /// dots, plain).
    fn cycle_title(&mut self) -> Vec<Command> {
        self.title_style = self.title_style.next();
        self.say(format!("Title: {}. Click it or press T to change.", self.title_style.label()));
        vec![Command::SaveSettings]
    }

    fn cycle_equalizer(&mut self) -> Vec<Command> {
        self.eq_style = self.eq_style.next();
        self.say(format!("Equalizer: {}. Press e to change.", self.eq_style.label()));
        vec![Command::SaveSettings]
    }

    // ---- liked songs ------------------------------------------------------------------

    pub fn is_liked(&self, title: &str) -> bool {
        self.liked.iter().any(|song| song.is(title))
    }

    /// The song on air, if the station says what it is.
    pub fn song_playing(&self) -> Option<&str> {
        let now = self.now.as_ref().filter(|now| now.playback.is_active())?;
        now.title.as_deref().map(str::trim).filter(|title| !title.is_empty())
    }

    /// The song under the cursor, in Liked songs or the songs played.
    fn selected_song(&self) -> Option<&Song> {
        let column = self.focused()?;
        column.song_at(column.selected()?)
    }

    /// `L`: likes the song under the cursor (in Liked songs or the songs played), or
    /// else the song playing; unlikes it if it's liked already.
    fn toggle_like(&mut self) -> Vec<Command> {
        let song = match self.selected_song() {
            Some(song) => song.clone(),
            None => {
                let Some(title) = self.song_playing().map(str::to_string) else {
                    self.say("No song to like: this station doesn't say what's playing.".into());
                    return Vec::new();
                };
                self.song_heard(title)
            }
        };
        if self.is_liked(&song.title) {
            return self.unlike(&song.title);
        }
        let title = song.title.clone();
        self.liked.insert(0, Song { at: self.now_unix, ..song });
        self.say(format!(
            "♥ Liked “{title}”. Find it in Liked songs; o looks it up on Spotify, YouTube or Apple Music."
        ));
        self.refresh_liked();
        vec![Command::SaveLiked]
    }

    fn unlike(&mut self, title: &str) -> Vec<Command> {
        let Some(position) = self.liked.iter().position(|song| song.is(title)) else { return Vec::new() };
        let song = self.liked.remove(position);
        self.say(format!("Unliked “{}”. Press u to undo.", song.title));
        self.removed = Some(Removed::Song(position, song));
        self.refresh_liked();
        vec![Command::SaveLiked]
    }

    fn refresh_liked(&mut self) {
        // The songs played show which are liked, with a heart.
        self.refresh_where(|source| matches!(source, Source::Library | Source::Played) || source.is_liked());
    }

    /// A song on the station playing, now.
    fn song_heard(&self, title: String) -> Song {
        let station = self.now.as_ref().map(|now| &now.station);
        Song {
            title,
            station: station.map(|s| s.display_name().to_string()).unwrap_or_default(),
            stationuuid: station.map(|s| s.stationuuid.clone()).unwrap_or_default(),
            at: self.now_unix,
        }
    }

    /// A new song on the station playing: it goes at the top of the songs played. Each
    /// song is there once: one already there moves to the top instead (back on a station
    /// still playing it, or on another stream of it), and one on top stays as it is
    /// (stations repeat the title). Not the station's own name, which some send between
    /// songs.
    fn record_played(&mut self, title: &str) -> Vec<Command> {
        let title = title.trim();
        let station = self.now.as_ref().map(|now| now.station.display_name().to_string()).unwrap_or_default();
        let on_top = self.played.first().is_some_and(|last| last.is(title));
        if title.is_empty() || on_top || title.eq_ignore_ascii_case(station.trim()) {
            return Vec::new();
        }
        self.played.retain(|song| !song.is(title));
        let song = self.song_heard(title.to_string());
        self.played.insert(0, song);
        self.played.truncate(PLAYED_LIMIT);
        self.refresh_where(|source| *source == Source::Played);
        vec![Command::SavePlayed]
    }

    /// `o`: asks where to look the song up (Spotify, YouTube or Apple Music): the liked
    /// song under the cursor, or the one playing.
    fn open_song_menu(&mut self) -> Vec<Command> {
        let title = match self.selected_song() {
            Some(song) => Some(song.title.clone()),
            None => self.song_playing().map(str::to_string),
        };
        let Some(title) = title else {
            self.say("No song to look up: pick a liked song, or play a station that says what's on.".into());
            return Vec::new();
        };
        self.song_menu = Some(title);
        Vec::new()
    }

    /// A key in the menu `o` opens: s, y or a looks the song up there; esc closes it.
    /// Other keys do nothing while it's open.
    fn on_song_menu_key(&mut self, key: KeyEvent) -> Vec<Command> {
        let service = match key.code {
            KeyCode::Char(ch) => Service::ALL.into_iter().find(|service| service.key() == ch.to_ascii_lowercase()),
            _ => None,
        };
        let closes = matches!(key.code, KeyCode::Esc | KeyCode::Char('q' | 'o'));
        if service.is_none() && !closes {
            return Vec::new();
        }
        let (Some(title), Some(service)) = (self.song_menu.take(), service) else { return Vec::new() };
        self.say(format!("Looking up “{title}” on {}…", service.name()));
        vec![Command::OpenSong { service, query: song_query(&title) }]
    }

    // ---- look ---------------------------------------------------------------------------

    /// `m`, or a click on the globe or on the bar it folds into: folds the globe into a
    /// bar under the player, or opens it. A narrow window starts with it folded; a wide
    /// one remembers. With the globe off, it comes back, open.
    fn fold_map(&mut self) -> Vec<Command> {
        if self.map_style == MapStyle::Off {
            self.map_style = MapStyle::Globe;
            self.map_open = true;
            self.map_folded = false;
            return vec![Command::SaveSettings];
        }
        if self.hits.map_folds {
            self.map_open = !self.map_open;
            Vec::new()
        } else {
            self.map_folded = !self.map_folded;
            vec![Command::SaveSettings]
        }
    }

    /// `M`: the globe off, bar and all, or back on.
    fn toggle_globe(&mut self) -> Vec<Command> {
        self.map_style = self.map_style.next();
        self.say(match self.map_style {
            MapStyle::Globe => "Globe on. m folds it into a bar; M turns it off.".into(),
            MapStyle::Off => "Globe off. Press M to bring it back.".into(),
        });
        vec![Command::SaveSettings]
    }

    fn cycle_theme(&mut self) -> Vec<Command> {
        self.theme_index = (self.theme_index + 1) % self.themes.len();
        self.theme = Theme::new(&self.themes[self.theme_index], self.depth);
        let (number, of) = (self.theme_index + 1, self.themes.len());
        self.say(format!("Theme: {} ({number} of {of}). Press t for the next.", self.theme.name));
        vec![Command::SaveSettings]
    }

    // ---- search -------------------------------------------------------------------------

    /// Search box changed: schedule a search, or go back to browsing.
    fn text_changed(&mut self, now: Instant) -> Vec<Command> {
        let text = self.search_text.trim();
        if text.is_empty() {
            self.search_due = None;
            self.results = None;
            self.generation += 1; // drop any search still on its way
            self.loading = false;
            self.list_error = None;
            return Vec::new();
        }
        let delay = if self.index.is_some() { LOCAL_SEARCH_DELAY } else { ONLINE_SEARCH_DELAY };
        let long_enough = text.trim_start_matches('#').chars().count() >= MIN_SEARCH_CHARS;
        self.search_due = long_enough.then(|| now + delay);
        Vec::new()
    }

    pub fn on_tick(&mut self, now: Instant) -> Vec<Command> {
        if self.message.as_ref().is_some_and(|(_, since)| now.duration_since(*since) >= MESSAGE_FOR) {
            self.message = None;
        }
        let mut commands = self.weather_due(now);
        commands.extend(self.town_due(now));
        if self.search_due.is_some_and(|due| now >= due) {
            self.search_due = None;
            commands.extend(self.search());
        }
        commands
    }

    // ---- clock and weather -----------------------------------------------------------

    /// Where the station playing is, exactly or roughly.
    pub fn playing_location(&self) -> Option<Location> {
        let station = &self.now.as_ref()?.station;
        match &self.index {
            Some(index) => index.location(station),
            None => station.coordinates().map(|(latitude, longitude)| Location { latitude, longitude, exact: true }),
        }
    }

    /// What to call where the station playing is: its town, when its coordinates are
    /// known and the town has been found; otherwise its region, if the directory has one.
    pub fn playing_place_name(&self) -> Option<String> {
        let now = self.now.as_ref()?;
        let town = self
            .playing_location()
            .filter(|place| place.exact)
            .and_then(|place| self.towns.get(&town_key(place.latitude, place.longitude)).cloned().flatten());
        town.or_else(|| now.station.region().map(str::to_string))
    }

    /// The town of the station playing, when its coordinates are known and it hasn't
    /// been looked up: no more than one request a second, as OpenStreetMap asks, so
    /// skipping quickly through stations doesn't flood it.
    fn town_due(&mut self, now: Instant) -> Vec<Command> {
        if !self.config.weather || self.town_asked.is_some_and(|at| now.duration_since(at) < TOWN_EVERY) {
            return Vec::new();
        }
        let Some(place) = self.playing_location().filter(|place| place.exact) else { return Vec::new() };
        let key = town_key(place.latitude, place.longitude);
        let failed = self.towns_failed.get(&key).is_some_and(|at| now.duration_since(*at) < WEATHER_RETRY);
        if self.towns.contains_key(&key) || self.towns_pending.contains(&key) || failed {
            return Vec::new();
        }
        self.towns_pending.insert(key);
        self.town_asked = Some(now);
        vec![Command::FindTown { key, latitude: place.latitude, longitude: place.longitude }]
    }

    /// The town at a place, or why it couldn't be found. True when there's something
    /// new to keep.
    pub fn on_town(&mut self, key: TownKey, result: Result<Option<String>, String>, now: Instant) -> bool {
        self.towns_pending.remove(&key);
        match result {
            Ok(town) => {
                self.towns_failed.remove(&key);
                self.towns.insert(key, town);
                true
            }
            Err(_) => {
                self.towns_failed.insert(key, now);
                false
            }
        }
    }

    pub fn weather_at(&self, latitude: f64, longitude: f64) -> Option<&Weather> {
        self.weather.get(&weather_key(latitude, longitude))?.weather.as_ref()
    }

    /// True if the weather for this place couldn't be fetched and none is known.
    pub fn weather_failed(&self, latitude: f64, longitude: f64) -> bool {
        self.weather.get(&weather_key(latitude, longitude)).is_some_and(|entry| entry.failed && entry.weather.is_none())
    }

    /// The weather to fetch now: yours, and the station's that's playing.
    fn weather_due(&mut self, now: Instant) -> Vec<Command> {
        let mut commands = Vec::new();
        if !self.config.weather {
            return commands;
        }
        if self.home_retry.is_some_and(|at| now >= at) {
            self.home_retry = None;
            if let Some((city, _)) = &self.home_query {
                commands.push(Command::Locate(city.clone()));
            }
        }
        let mut wanted = Vec::new();
        if let Some(home) = &self.home {
            wanted.push((home.latitude, home.longitude));
        }
        if let Some(location) = self.playing_location() {
            wanted.push((location.latitude, location.longitude));
        }
        for (latitude, longitude) in wanted {
            let key = weather_key(latitude, longitude);
            let entry = self.weather.entry(key).or_default();
            let fresh_for = if entry.failed { WEATHER_RETRY } else { WEATHER_FOR };
            if !entry.pending && entry.fetched.is_none_or(|at| now.duration_since(at) >= fresh_for) {
                entry.pending = true;
                commands.push(Command::FetchWeather { key, latitude, longitude });
            }
        }
        commands
    }

    /// Where your city is, or why it couldn't be found.
    pub fn on_located(&mut self, result: Result<Option<Place>, String>, now: Instant) {
        match result {
            Ok(Some(place)) => self.home = Some(place),
            Ok(None) => {
                if let Some((city, true)) = self.home_query.take() {
                    self.say(format!("Couldn't find “{city}” for the weather. Check the city in config.toml."));
                }
            }
            Err(_) => self.home_retry = Some(now + WEATHER_RETRY), // offline: try again later
        }
    }

    pub fn on_weather(&mut self, key: WeatherKey, result: Result<Weather, String>, now: Instant) {
        let entry = self.weather.entry(key).or_default();
        entry.pending = false;
        entry.fetched = Some(now);
        entry.failed = result.is_err();
        if let Ok(weather) = result {
            entry.weather = Some(weather);
        }
    }

    /// Lists the stations with this tag: searches `#tag`, there and then. Esc clears it.
    fn search_tag(&mut self, tag: &str) -> Vec<Command> {
        self.search_text = format!("#{tag}");
        self.search_active = false;
        self.search_due = None;
        self.search()
    }

    fn search(&mut self) -> Vec<Command> {
        let query = self.search_text.trim().to_string();
        let showing = self.results.as_ref().map(|results| &results.source);
        if showing == Some(&Source::Search(query.clone())) && self.list_error.is_none() && !self.loading {
            return Vec::new();
        }
        let mut results = self.new_column(Source::Search(query.clone()));
        self.list_error = None;
        if self.index.is_some() {
            if !results.is_empty() {
                results.table.select(Some(0));
            }
            self.results = Some(results);
            self.loading = false;
            return Vec::new();
        }
        results.empty = "Searching…".into();
        self.results = Some(results);
        self.generation += 1;
        self.loading = true;
        self.pending_query = query.clone();
        vec![Command::Search { query, generation: self.generation }]
    }

    /// Online search results (only used until the station list is ready).
    pub fn on_results(&mut self, generation: u64, result: Result<Vec<Station>, String>) {
        if generation != self.generation {
            return; // an older search finished after a newer one started
        }
        self.loading = false;
        let query = std::mem::take(&mut self.pending_query);
        match result {
            Ok(stations) => {
                let stations: Vec<StationRef> = stations.into_iter().map(Arc::new).collect();
                if query.is_empty() {
                    self.api_top = stations;
                    self.refresh_where(|source| *source == Source::Section(Section::Top));
                } else if let Some(results) = &mut self.results {
                    results.empty = format!("No stations match “{query}”.");
                    results.resort(&stations, self.sort);
                    if !results.is_empty() {
                        results.table.select(Some(0));
                    }
                    self.online_results = stations;
                }
            }
            Err(error) => {
                let error = friendly_error(&error);
                for column in self.view_mut().iter_mut().filter(|column| column.is_empty()) {
                    column.empty = format!("Couldn't load stations: {error}");
                }
                self.list_error = Some(error);
            }
        }
    }

    // ---- the station list ---------------------------------------------------------------

    pub fn on_index_progress(&mut self, count: usize) {
        if self.index.is_some() {
            self.index_status = IndexStatus::Refreshing(count);
        } else {
            self.index_status = IndexStatus::Downloading(count);
            self.refresh_where(|source| {
                !matches!(source, Source::Section(Section::Top | Section::Favorites | Section::Recent))
            });
        }
    }

    /// The station list is ready (from disk or freshly downloaded).
    pub fn on_index(&mut self, index: Index) -> Vec<Command> {
        // Stations change their stream addresses: keep favorites up to date.
        let mut changed = false;
        for favorite in &mut self.favorites {
            if let Some(fresh) = index.find(&favorite.stationuuid)
                && (fresh.stream_url() != favorite.stream_url() || fresh.name != favorite.name)
            {
                *favorite = Arc::clone(fresh);
                changed = true;
            }
        }
        self.index = Some(index);
        self.index_status = IndexStatus::Ready;
        self.refresh();
        if self.results.is_some() {
            self.loading = false;
            self.generation += 1; // the local search replaces any online one
            self.results = None;
            self.search();
        }
        if changed { vec![Command::SaveFavorites] } else { Vec::new() }
    }

    pub fn on_index_failed(&mut self, error: &str) {
        let error = friendly_error(error);
        if self.index.is_some() {
            self.index_status = IndexStatus::Ready;
            self.say(format!("Couldn't update the station list: {error}"));
        } else {
            self.index_status = IndexStatus::Failed(error);
            self.refresh();
        }
    }

    // ---- playback -------------------------------------------------------------------------

    /// Plays the station in row `row` of a column, remembering that list for Next and
    /// Previous.
    fn play_from(&mut self, pane: Pane, row: usize, station: StationRef) -> Vec<Command> {
        self.queue = self.column(pane).and_then(|column| match &column.entries {
            Entries::Stations(stations) => {
                Some(Queue { source: column.source.clone(), stations: stations.clone(), at: row })
            }
            Entries::Menu(_) | Entries::Songs(_) => None,
        });
        self.play(station)
    }

    /// The next (`by` 1) or previous (−1) station in the list the one playing came
    /// from, round from the end to the start. The list's cursor follows, if it's open.
    fn step(&mut self, by: isize) -> Vec<Command> {
        let Some(queue) = &mut self.queue else {
            self.say("Play a station from a list first; then n and p go through that list.".into());
            return Vec::new();
        };
        let count = queue.stations.len();
        if count < 2 {
            self.say("It's the only station in that list.".into());
            return Vec::new();
        }
        queue.at = (queue.at as isize + by).rem_euclid(count as isize) as usize;
        let (station, source) = (queue.stations[queue.at].clone(), queue.source.clone());
        let lists = (0..self.view().len()).map(Pane::List);
        let pane = lists
            .chain([Pane::Box(SIMILAR)])
            .find(|&pane| self.column(pane).is_some_and(|column| column.source == source));
        if let Some(pane) = pane
            && let Some(column) = self.column(pane)
        {
            let row = (0..column.len())
                .find(|&row| column.station_at(row).is_some_and(|s| s.stationuuid == station.stationuuid));
            if let Some(row) = row {
                self.select_in(pane, row);
            }
        }
        self.play(station)
    }

    fn play(&mut self, station: StationRef) -> Vec<Command> {
        self.now = Some(NowPlaying {
            station: station.clone(),
            playback: Playback::Connecting,
            title: None,
            title_since: Instant::now(),
            format: None,
            muffled: false,
            started: None,
            paused: None,
        });
        self.recent.retain(|s| s.stationuuid != station.stationuuid);
        self.recent.insert(0, station.clone());
        self.recent.truncate(RECENT_LIMIT);
        // Leave the Recent column alone while you're in it, or rows jump under the cursor.
        let in_recent = self.focused().is_some_and(|c| c.source == Source::Section(Section::Recent));
        self.refresh_where(|source| {
            matches!(source, Source::Library | Source::Similar)
                || (!in_recent && *source == Source::Section(Section::Recent))
        });
        vec![Command::Play(station), Command::SaveRecent]
    }

    fn toggle(&mut self) -> Vec<Command> {
        match &mut self.now {
            Some(now) if now.playback.is_active() => {
                now.playback = Playback::Stopped;
                now.stop_the_clock();
                vec![Command::Stop]
            }
            Some(now) => {
                let station = now.station.clone();
                self.play(station)
            }
            // Nothing played yet: the station selected, or the one played last.
            None => match self.selected_station().or(self.recent.first()).cloned() {
                Some(station) => self.play(station),
                None => Vec::new(),
            },
        }
    }

    fn change_volume(&mut self, by: f32) -> Vec<Command> {
        // Round to whole steps so repeated presses land on 0% and 100% exactly.
        self.volume = ((self.volume + by) / VOLUME_STEP).round() * VOLUME_STEP;
        self.volume = self.volume.clamp(0.0, 1.0);
        vec![Command::SetVolume(self.volume), Command::SaveSettings]
    }

    /// What the audio engine says. A new song title goes in the songs played.
    pub fn on_engine(&mut self, event: Event) -> Vec<Command> {
        if let Event::OutputError(error) = event {
            self.say(format!("Audio device problem: {error}"));
            return Vec::new();
        }
        if let Event::Title(title) = &event {
            let commands = self.record_played(title);
            self.on_playback(event);
            return commands;
        }
        let muffled = event == Event::Muffled;
        let needs_ffmpeg = matches!(event, Event::NeedsFfmpeg { .. });
        self.on_playback(event);
        if !muffled && !needs_ffmpeg {
            return Vec::new();
        }
        if self.ffmpeg == Ffmpeg::Ready {
            return self.play_again(); // ffmpeg arrived while the station was starting
        }
        let commands = self.get_ffmpeg();
        if muffled {
            self.say(match self.ffmpeg {
                Ffmpeg::Downloading(_) => {
                    "AAC+ sounds muffled until ffmpeg has downloaded. Then it plays properly.".into()
                }
                _ => "AAC+ sounds muffled without ffmpeg.".into(),
            });
        }
        commands
    }

    fn on_playback(&mut self, event: Event) {
        let Some(now) = &mut self.now else { return };
        match event {
            Event::Connecting => now.playback = Playback::Connecting,
            Event::Playing { format, .. } => {
                now.playback = Playback::Playing;
                now.format = Some(format);
                now.started.get_or_insert_with(Instant::now);
            }
            Event::Title(title) => {
                if now.title.as_ref() != Some(&title) {
                    now.title_since = Instant::now();
                }
                now.title = Some(title);
            }
            Event::Muffled => now.muffled = true,
            Event::NeedsFfmpeg { format } => {
                now.playback = Playback::Stopped;
                now.stop_the_clock();
                self.popup = Some(FfmpegPopup { station: now.station.clone(), format });
            }
            Event::Buffering(true) => now.playback = Playback::Buffering,
            Event::Buffering(false) => now.playback = Playback::Playing,
            Event::Reconnecting { attempt, of } => now.playback = Playback::Reconnecting { attempt, of },
            Event::Failed(error) => {
                now.playback = Playback::Failed(friendly_error(&error));
                now.stop_the_clock();
            }
            Event::Ended => {
                now.playback = Playback::Stopped;
                now.stop_the_clock();
                self.say("The station ended the stream.".into());
            }
            Event::OutputError(_) => {}
        }
    }

    /// News about ffmpeg: how the download is going, or that it's ready, or failed.
    pub fn on_ffmpeg(&mut self, status: Ffmpeg) -> Vec<Command> {
        let was_ready = self.ffmpeg == Ffmpeg::Ready;
        self.ffmpeg = status;
        let ready = self.ffmpeg == Ffmpeg::Ready;
        if ready == was_ready {
            return Vec::new();
        }
        if self.best_streams {
            self.refresh(); // the best stream can be one that needs ffmpeg now, or not
        }
        if !ready {
            return Vec::new();
        }
        // Play what was waiting for ffmpeg, or the muffled station again, properly.
        if let Some(popup) = self.popup.take() {
            return self.play(popup.station);
        }
        if self.now.as_ref().is_some_and(|now| now.muffled && now.playback.is_active()) {
            return self.play_again();
        }
        Vec::new()
    }

    /// Starts downloading ffmpeg, unless it's there or on its way, or there's no
    /// download for this computer.
    fn get_ffmpeg(&mut self) -> Vec<Command> {
        if !matches!(self.ffmpeg, Ffmpeg::Missing(_)) || !radio_audio::download::available() {
            return Vec::new();
        }
        self.ffmpeg = Ffmpeg::Downloading(0);
        vec![Command::GetFfmpeg]
    }

    /// Plays the station that's on again, from the start.
    fn play_again(&mut self) -> Vec<Command> {
        let Some(now) = &self.now else { return Vec::new() };
        self.play(now.station.clone())
    }

    /// Shows a message in the hint line for a few seconds.
    pub fn say(&mut self, text: String) {
        self.message = Some((text, Instant::now()));
    }
}

/// `66956` → `"66,956"`.
pub fn thousands(number: usize) -> String {
    let digits = number.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (i, digit) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(digit);
    }
    out
}

/// Turns error chains into something short for the status line.
pub fn friendly_error(error: &str) -> String {
    let lower = error.to_ascii_lowercase();
    if let Some(status) = lower.split("http status: ").nth(1) {
        let code: String = status.chars().take_while(char::is_ascii_digit).collect();
        return format!("Station unavailable (HTTP {code})");
    }
    if lower.contains("lookup address") || lower.contains("dns") {
        return "Can't reach the internet. Are you online?".into();
    }
    if lower.contains("timed out") || lower.contains("timeout") {
        return "The station isn't responding.".into();
    }
    if lower.contains("certificate") {
        return "The station's security certificate isn't valid.".into();
    }
    if lower.contains("connection refused") {
        return "The station refused the connection.".into();
    }
    error.lines().next().unwrap_or(error).to_string()
}

#[cfg(test)]
pub(crate) mod tests {
    use radio_core::genres::Genres;

    use super::*;
    use crate::browse::Entries;

    pub fn key(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::NONE)
    }

    pub fn station(name: &str) -> Station {
        Station { stationuuid: name.into(), name: name.into(), codec: "MP3".into(), ..Default::default() }
    }

    pub fn place(name: &str, cc: &str, tags: &str, clicks: i64) -> Station {
        Station {
            countrycode: cc.into(),
            country: match cc {
                "JP" => "Japan".into(),
                "DE" => "Germany".into(),
                _ => "France".into(),
            },
            tags: tags.into(),
            clickcount: clicks,
            bitrate: clicks as u32,
            ..station(name)
        }
    }

    pub fn sample_index() -> Index {
        Index::build(
            vec![
                place("Berlin Jazz", "DE", "jazz", 90),
                place("Kamakura Wave", "JP", "ambient", 70),
                place("Tokyo Jazz", "JP", "jazz", 50),
                place("Paris Pop", "FR", "pop", 30),
            ],
            Genres::builtin(),
            0,
        )
    }

    /// Started with no favorites; the online top list has arrived.
    pub fn loaded() -> State {
        let mut state = State::new(0.6, true, Vec::new(), Vec::new());
        let Command::Search { generation, .. } = state.start().remove(0) else { panic!() };
        state.on_results(generation, Ok(vec![station("a"), station("b"), station("c")]));
        state
    }

    pub fn names(column: &Column) -> Vec<String> {
        match &column.entries {
            Entries::Stations(stations) => stations.iter().map(|s| s.name.clone()).collect(),
            Entries::Menu(items) => items.iter().map(|i| i.label.clone()).collect(),
            Entries::Songs(songs) => songs.iter().map(|s| s.title.clone()).collect(),
        }
    }

    pub fn play_command(commands: &[Command]) -> Option<&str> {
        commands.iter().find_map(|command| match command {
            Command::Play(station) => Some(station.name.as_str()),
            _ => None,
        })
    }

    #[test]
    fn next_and_previous_go_through_the_list_it_was_played_from() {
        let mut state = loaded();
        state.on_index(sample_index());
        let now = Instant::now();
        assert!(state.on_key(key(KeyCode::Char('n')), now).is_empty(), "nothing played yet");
        let names_in_top: Vec<String> = names(state.focused().unwrap());
        assert_eq!(play_command(&state.on_key(key(KeyCode::Enter), now)), Some(names_in_top[0].as_str()));
        assert_eq!(play_command(&state.on_key(key(KeyCode::Char('n')), now)), Some(names_in_top[1].as_str()));
        assert_eq!(
            state.selected_station().map(|s| s.name.clone()),
            Some(names_in_top[1].clone()),
            "the cursor follows"
        );
        state.on_key(key(KeyCode::Char('p')), now);
        let last = names_in_top.last().unwrap().as_str();
        assert_eq!(
            play_command(&state.on_key(key(KeyCode::Char('p')), now)),
            Some(last),
            "round from the start to the end"
        );

        // From favorites (1–9): through the favorites, whatever list is open.
        state.on_key(key(KeyCode::Char('f')), now); // the last of the list
        state.on_key(key(KeyCode::Home), now);
        state.on_key(key(KeyCode::Char('f')), now); // the first
        assert_eq!(play_command(&state.on_key(key(KeyCode::Char('1')), now)), Some(last));
        assert_eq!(play_command(&state.on_key(key(KeyCode::Char('n')), now)), Some(names_in_top[0].as_str()));
        assert_eq!(play_command(&state.on_key(key(KeyCode::Char('n')), now)), Some(last), "round again");
    }

    #[test]
    fn plays_the_selected_station() {
        let mut state = loaded();
        let now = Instant::now();
        state.on_key(key(KeyCode::Down), now);
        assert_eq!(play_command(&state.on_key(key(KeyCode::Enter), now)), Some("b"));
        assert_eq!(state.on_key(key(KeyCode::Char(' ')), now), vec![Command::Stop]);
        assert_eq!(play_command(&state.on_key(key(KeyCode::Char(' ')), now)), Some("b"));
        assert_eq!(state.recent.len(), 1, "played twice, listed once");
    }

    #[test]
    fn starts_on_favorites_when_there_are_some() {
        let mut state = State::new(0.6, true, vec![station("fav")], Vec::new());
        state.start();
        assert_eq!(state.focus(), 1);
        assert_eq!(state.columns[1].source, Source::Section(Section::Favorites));
        assert_eq!(state.selected_station().unwrap().name, "fav");
    }

    #[test]
    fn adds_removes_and_restores_favorites() {
        let mut state = loaded();
        let now = Instant::now();
        assert_eq!(state.on_key(key(KeyCode::Char('f')), now), vec![Command::SaveFavorites]);
        assert!(state.is_favorite("a"));
        let Entries::Menu(library) = &state.columns[0].entries else { panic!() };
        assert_eq!(library[0].count, Some(1), "the Library count follows");

        state.on_key(key(KeyCode::Char('f')), now);
        assert!(!state.is_favorite("a"));
        state.on_key(key(KeyCode::Char('u')), now);
        assert!(state.is_favorite("a"), "undo brings it back");

        assert_eq!(play_command(&state.on_key(key(KeyCode::Char('1')), now)), Some("a"), "1 plays favorite #1");
        assert!(play_command(&state.on_key(key(KeyCode::Char('2')), now)).is_none());
    }

    #[test]
    fn reorders_favorites() {
        let mut state = State::new(0.6, true, vec![station("x"), station("y"), station("z")], Vec::new());
        state.start();
        let now = Instant::now();
        assert_eq!(state.on_key(key(KeyCode::Char('J')), now), vec![Command::SaveFavorites]);
        assert_eq!(names(&state.columns[1]), ["y", "x", "z"]);
        assert_eq!(state.selected_station().unwrap().name, "x", "the cursor moves with it");
        state.on_key(KeyEvent::new(KeyCode::Down, KeyModifiers::SHIFT), now);
        assert_eq!(names(&state.columns[1]), ["y", "z", "x"]);
        state.on_key(key(KeyCode::Char('J')), now);
        assert_eq!(names(&state.columns[1]), ["y", "z", "x"], "already last");
    }

    #[test]
    fn browses_countries_then_genres() {
        let mut state = loaded();
        state.on_index(sample_index());
        let now = Instant::now();
        state.on_key(key(KeyCode::Left), now); // into Library, on Top stations
        state.on_key(key(KeyCode::Up), now); // Countries, just above Top stations
        assert_eq!(names(&state.columns[1]), ["France", "Germany", "Japan"]);
        state.on_key(key(KeyCode::Right), now);
        state.on_key(key(KeyCode::End), now); // Japan
        assert_eq!(names(&state.columns[2]), ["All stations", "Jazz", "Ambient & Chill"]);
        state.on_key(key(KeyCode::Right), now);
        state.on_key(key(KeyCode::Down), now); // Jazz
        assert_eq!(state.columns[3].title, "Jazz · Japan");
        assert_eq!(names(&state.columns[3]), ["Tokyo Jazz"]);
        state.on_key(key(KeyCode::Right), now);
        assert_eq!(play_command(&state.on_key(key(KeyCode::Enter), now)), Some("Tokyo Jazz"));

        // Moving up a column replaces what's to its right.
        state.on_key(key(KeyCode::Left), now);
        state.on_key(key(KeyCode::Left), now);
        state.on_key(key(KeyCode::Up), now); // Germany
        assert_eq!(state.columns.len(), 3);
        assert_eq!(names(&state.columns[2]), ["All stations", "Jazz"]);

        // Genres → Jazz → the countries that have jazz → their stations.
        state.on_key(key(KeyCode::Left), now);
        state.on_key(key(KeyCode::Up), now); // Genres, just above Countries
        state.on_key(key(KeyCode::Right), now);
        assert_eq!(names(&state.columns[1]), ["Pop", "Jazz", "Ambient & Chill"]);
        state.on_key(key(KeyCode::Down), now); // Jazz
        assert_eq!(state.columns[2].title, "Jazz by country");
        assert_eq!(names(&state.columns[2]), ["All countries", "Germany", "Japan"]);
        state.on_key(key(KeyCode::Right), now);
        assert_eq!(names(&state.columns[3]), ["Berlin Jazz", "Tokyo Jazz"]);
    }

    #[test]
    fn sorts_station_lists() {
        let mut state = loaded();
        state.on_index(sample_index());
        let now = Instant::now();
        assert_eq!(names(&state.columns[1])[0], "Berlin Jazz");
        state.on_key(key(KeyCode::Char('s')), now);
        assert_eq!(names(&state.columns[1]), ["Berlin Jazz", "Kamakura Wave", "Paris Pop", "Tokyo Jazz"]);
        state.on_key(key(KeyCode::Char('s')), now);
        assert_eq!(state.sort, Sort::Quality);
    }

    #[test]
    fn shows_the_best_stream_of_each_station() {
        let mut state = loaded();
        let stream = |name: &str, codec: &str, bitrate| Station {
            codec: codec.into(),
            bitrate,
            ..place(name, "DE", "jazz", 10)
        };
        state.on_index(Index::build(
            vec![
                stream("Jazz (128k MP3)", "MP3", 128),
                stream("Jazz (64k AAC)", "AAC", 64),
                stream("Jazz (FLAC)", "OGG", 0),
            ],
            Genres::builtin(),
            0,
        ));
        let now = Instant::now();
        state.on_key(key(KeyCode::Char('s')), now); // by name: streams together, best first
        assert_eq!(names(&state.columns[1]), ["Jazz (FLAC)", "Jazz (128k MP3)", "Jazz (64k AAC)"]);
        assert_eq!(state.on_key(key(KeyCode::Char('b')), now), vec![Command::SaveSettings]);
        assert_eq!(names(&state.columns[1]), ["Jazz (FLAC)"]);
        assert!(state.message.as_ref().unwrap().0.contains("2 extra streams hidden"));
        assert!(state.settings().best_streams);

        state.on_ffmpeg(Ffmpeg::Missing("not installed".into())); // the best one that plays without it
        assert_eq!(names(&state.columns[1]), ["Jazz (128k MP3)"]);
    }

    #[test]
    fn searches_online_after_a_pause() {
        let mut state = loaded();
        let now = Instant::now();
        state.on_key(key(KeyCode::Char('/')), now);
        for c in "jazz".chars() {
            assert!(state.on_key(key(KeyCode::Char(c)), now).is_empty());
        }
        assert!(state.on_tick(now).is_empty(), "waits for the pause");
        let commands = state.on_tick(now + ONLINE_SEARCH_DELAY);
        assert_eq!(commands, vec![Command::Search { query: "jazz".into(), generation: 2 }]);
        assert!(state.loading);
    }

    #[test]
    fn searches_the_station_list_once_it_is_ready() {
        let mut state = loaded();
        state.on_index(sample_index());
        let now = Instant::now();
        state.on_key(key(KeyCode::Char('/')), now);
        "tkjz".chars().for_each(|c| _ = state.on_key(key(KeyCode::Char(c)), now));
        assert!(state.on_tick(now + LOCAL_SEARCH_DELAY).is_empty(), "no online search");
        assert_eq!(names(state.results.as_ref().unwrap()), ["Tokyo Jazz"]);
        state.on_key(key(KeyCode::Enter), now); // leave the box
        state.on_key(key(KeyCode::Esc), now); // clear the search
        assert!(state.results.is_none());
        assert_eq!(state.view().len(), 2, "back to the columns");
    }

    #[test]
    fn ignores_stale_results() {
        let mut state = loaded();
        let now = Instant::now();
        state.on_key(key(KeyCode::Char('/')), now);
        "ab".chars().for_each(|c| _ = state.on_key(key(KeyCode::Char(c)), now));
        state.on_tick(now + ONLINE_SEARCH_DELAY); // generation 2
        state.on_key(key(KeyCode::Char('c')), now);
        state.on_tick(now + ONLINE_SEARCH_DELAY * 2); // generation 3
        state.on_results(2, Ok(vec![station("old")]));
        assert!(state.results.as_ref().unwrap().is_empty(), "old result dropped");
        state.on_results(3, Ok(vec![station("new")]));
        assert_eq!(names(state.results.as_ref().unwrap()), ["new"]);
    }

    #[test]
    fn gets_ffmpeg_and_plays_once_it_is_there() {
        let mut state = loaded();
        state.ffmpeg = Ffmpeg::Missing("offline".into()); // an earlier download failed
        let now = Instant::now();
        state.on_key(key(KeyCode::Enter), now);
        assert_eq!(state.on_engine(Event::NeedsFfmpeg { format: "HLS".into() }), vec![Command::GetFfmpeg]);
        assert!(state.popup.is_some());
        assert_eq!(state.ffmpeg, Ffmpeg::Downloading(0));
        assert!(state.on_ffmpeg(Ffmpeg::Downloading(40)).is_empty());
        assert!(state.on_ffmpeg(Ffmpeg::Missing("offline".into())).is_empty());
        assert!(state.popup.is_some(), "still waiting");
        assert_eq!(state.on_key(key(KeyCode::Char('r')), now), vec![Command::GetFfmpeg], "try again");
        assert!(state.on_key(key(KeyCode::Char('r')), now).is_empty(), "already on its way");
        assert_eq!(play_command(&state.on_ffmpeg(Ffmpeg::Ready)), Some("a"));
        assert!(state.popup.is_none());
    }

    #[test]
    fn plays_a_muffled_station_again_once_ffmpeg_is_there() {
        let mut state = loaded();
        state.ffmpeg = Ffmpeg::Missing("not installed".into());
        let now = Instant::now();
        state.on_key(key(KeyCode::Enter), now);
        state.on_engine(Event::Playing { decoder: radio_audio::engine::DecoderKind::Native, format: "AAC".into() });
        assert_eq!(state.on_engine(Event::Muffled), vec![Command::GetFfmpeg]);
        assert!(state.message.as_ref().unwrap().0.contains("until ffmpeg has downloaded"));
        assert_eq!(play_command(&state.on_ffmpeg(Ffmpeg::Ready)), Some("a"));
        assert!(!state.now.as_ref().unwrap().muffled);
    }

    #[test]
    fn remembers_theme_equalizer_and_volume() {
        let mut state = loaded();
        let now = Instant::now();
        let settings = Settings {
            theme: Some("gruvbox".into()),
            equalizer: equalizer::Style::Big,
            volume: Some(0.3),
            ..Settings::default()
        };
        state.apply_settings(&settings, Palette::builtin(), Depth::TrueColor);
        assert_eq!(state.theme.name, "Gruvbox", "names match whatever the case");
        assert_eq!(state.eq_style, equalizer::Style::Big);

        assert_eq!(state.on_key(key(KeyCode::Char('t')), now), vec![Command::SaveSettings]);
        assert_eq!(state.theme.name, "Phosphor", "after the last theme comes the first");
        state.on_key(key(KeyCode::Char('e')), now);
        let saved = state.settings();
        assert_eq!(
            (saved.theme.as_deref(), saved.equalizer, saved.volume),
            (Some("Phosphor"), equalizer::Style::Off, Some(0.3))
        );

        let unknown = Settings { theme: Some("gone".into()), ..Settings::default() };
        state.apply_settings(&unknown, Palette::builtin(), Depth::TrueColor);
        assert_eq!(state.theme.name, "Phosphor", "a theme that's gone falls back to the default");
    }

    #[test]
    fn help_opens_and_closes() {
        let mut state = loaded();
        let now = Instant::now();
        state.on_key(key(KeyCode::Char('?')), now);
        assert!(state.help);
        assert!(state.on_key(key(KeyCode::Char('q')), now).is_empty(), "q closes help instead of quitting");
        assert!(!state.help);
    }

    #[test]
    fn the_equalizer_runs_only_while_needed() {
        let mut state = loaded();
        state.on_index(sample_index()); // no spinner
        let now = Instant::now();
        assert!(!state.wants_spectrum(), "nothing playing");
        state.on_key(key(KeyCode::Enter), now);
        assert!(state.wants_spectrum());
        state.on_spectrum(Some(&[0.8, 0.4]), 0.03);
        state.on_key(key(KeyCode::Char(' ')), now); // stop
        assert!(state.wants_spectrum(), "the bars still have to fall");
        for _ in 0..60 {
            state.on_spectrum(None, 0.05);
        }
        assert!(!state.wants_spectrum());
        state.message = None;
        assert!(!state.is_animating(), "nothing moves: no redrawing");
        state.on_key(key(KeyCode::Enter), now);
        state.on_key(key(KeyCode::Char('e')), now); // big
        state.on_key(key(KeyCode::Char('e')), now); // off
        assert!(!state.wants_spectrum());
    }

    #[test]
    fn fetches_weather_for_you_and_the_station() {
        let mut state = State::new(0.6, true, Vec::new(), Vec::new());
        state.apply_config(Config::default(), Some("Sofia".into()));
        let start = Instant::now();
        assert!(state.start().contains(&Command::Locate("Sofia".into())), "your city from the time zone");
        state.on_located(
            Ok(Some(Place {
                name: "Sofia".into(),
                country: "Bulgaria".into(),
                country_code: "BG".into(),
                latitude: 42.7,
                longitude: 23.3,
            })),
            start,
        );
        let home = Command::FetchWeather { key: (427, 233), latitude: 42.7, longitude: 23.3 };
        assert_eq!(state.on_tick(start), vec![home.clone()]);
        assert!(state.on_tick(start).is_empty(), "already on its way");
        let sunny = Weather { temperature: 6.0, code: 0, is_day: true, utc_offset: 7200 };
        state.on_weather((427, 233), Ok(sunny.clone()), start);
        assert_eq!(state.weather_at(42.7, 23.3), Some(&sunny));

        // The station playing gets its weather; the one under the cursor doesn't.
        let tokyo = Station { geo_lat: Some(35.68), geo_long: Some(139.76), ..station("Tokyo FM") };
        state.on_results(state.generation, Ok(vec![tokyo]));
        assert!(state.on_tick(start).is_empty(), "only selected");
        state.on_key(key(KeyCode::Enter), start);
        let weather = Command::FetchWeather { key: (357, 1398), latitude: 35.68, longitude: 139.76 };
        let town = Command::FindTown { key: (3568, 13976), latitude: 35.68, longitude: 139.76 };
        assert_eq!(state.on_tick(start), vec![weather, town], "and its town");

        // Offline: keep the last weather and try again after a while.
        let much_later = start + WEATHER_FOR;
        assert!(state.on_tick(much_later).contains(&home), "15 minutes on: refresh");
        state.on_weather((427, 233), Err("offline".into()), much_later);
        assert_eq!(state.weather_at(42.7, 23.3), Some(&sunny), "still shows the last weather");
        assert!(state.on_tick(much_later + Duration::from_secs(60)).iter().all(|c| *c != home));
        assert!(state.on_tick(much_later + WEATHER_RETRY).contains(&home));

        let off = Config { weather: false, ..Config::default() };
        let mut quiet = State::new(0.6, true, Vec::new(), Vec::new());
        quiet.apply_config(off, Some("Sofia".into()));
        assert!(!quiet.start().iter().any(|c| matches!(c, Command::Locate(_))), "weather = false: no requests");
    }

    #[test]
    fn volume_moves_in_steps_and_stays_in_range() {
        let mut state = loaded();
        let now = Instant::now();
        for _ in 0..20 {
            state.on_key(key(KeyCode::Char('+')), now);
        }
        assert_eq!(state.volume, 1.0);
        state.on_key(key(KeyCode::Char('-')), now);
        assert!((state.volume - 0.95).abs() < 1e-6);
    }

    #[test]
    fn makes_errors_and_numbers_readable() {
        assert_eq!(friendly_error("could not connect to http://x: http status: 503"), "Station unavailable (HTTP 503)");
        assert_eq!(
            friendly_error("could not reach radio-browser.info: io: failed to lookup address information"),
            "Can't reach the internet. Are you online?"
        );
        assert_eq!(thousands(66956), "66,956");
        assert_eq!(thousands(999), "999");
        assert_eq!(thousands(1_000_000), "1,000,000");
    }

    #[test]
    fn likes_songs_and_looks_them_up() {
        let mut state = loaded();
        let now = Instant::now();
        assert!(state.on_key(key(KeyCode::Char('L')), now).is_empty(), "nothing playing");
        state.on_key(key(KeyCode::Enter), now);
        state.on_engine(Event::Playing { decoder: radio_audio::engine::DecoderKind::Native, format: "MP3".into() });
        assert!(state.on_key(key(KeyCode::Char('L')), now).is_empty(), "no title");
        assert!(state.message.as_ref().unwrap().0.contains("doesn't say what's playing"));

        state.on_engine(Event::Title("Air - La femme d'argent".into()));
        state.now_unix = 1_764_849_600;
        assert_eq!(state.on_key(key(KeyCode::Char('L')), now), vec![Command::SaveLiked]);
        let song = &state.liked[0];
        assert_eq!(
            (song.title.as_str(), song.station.as_str(), song.at),
            ("Air - La femme d'argent", "a", 1_764_849_600)
        );
        assert!(state.is_liked("air - la femme d'argent"));
        let library = names(&state.columns[0]);
        assert!(library.contains(&"Liked songs".to_string()), "{library:?}");

        // o asks where to look it up; each service's key looks it up there, without the
        // dash; other keys wait; esc closes the menu.
        let air = |service| vec![Command::OpenSong { service, query: "Air La femme d'argent".into() }];
        assert_eq!(state.on_key(key(KeyCode::Char('o')), now), vec![]);
        assert_eq!(state.song_menu.as_deref(), Some("Air - La femme d'argent"));
        assert_eq!(state.on_key(key(KeyCode::Char('j')), now), vec![], "not a service");
        assert_eq!(state.on_key(key(KeyCode::Char('y')), now), air(Service::YouTube));
        assert_eq!(state.song_menu, None, "it closes");
        state.on_key(key(KeyCode::Char('o')), now);
        assert_eq!(state.on_key(key(KeyCode::Char('a')), now), air(Service::AppleMusic));
        state.on_key(key(KeyCode::Char('o')), now);
        assert_eq!(state.on_key(key(KeyCode::Esc), now), vec![]);
        assert_eq!(state.song_menu, None);

        // L again unlikes it; u brings it back.
        assert_eq!(state.on_key(key(KeyCode::Char('L')), now), vec![Command::SaveLiked]);
        assert!(state.liked.is_empty());
        assert_eq!(state.on_key(key(KeyCode::Char('u')), now), vec![Command::SaveLiked]);
        assert_eq!(state.liked.len(), 1);

        // In Liked songs: Enter looks the one under the cursor up, L unlikes it.
        state.on_engine(Event::Title("Massive Attack - Teardrop".into()));
        state.on_key(key(KeyCode::Char('L')), now);
        state.on_key(key(KeyCode::Esc), now); // leave the search results
        state.focus = 0;
        let liked = Section::ALL.iter().position(|s| *s == Section::Liked).unwrap();
        state.select(0, liked);
        state.on_key(key(KeyCode::Right), now);
        assert!(state.focused().unwrap().source.is_liked());
        assert_eq!(
            names(state.focused().unwrap()),
            ["Massive Attack - Teardrop", "Air - La femme d'argent"],
            "newest first"
        );
        state.on_key(key(KeyCode::Down), now);
        state.on_key(key(KeyCode::Enter), now);
        assert_eq!(
            state.on_key(key(KeyCode::Char('s')), now),
            vec![Command::OpenSong { service: Service::Spotify, query: "Air La femme d'argent".into() }]
        );
        state.on_key(key(KeyCode::Char('L')), now);
        assert_eq!(
            names(state.focused().unwrap()),
            ["Massive Attack - Teardrop"],
            "the selected one, not the one playing"
        );
    }

    #[test]
    fn makes_song_queries() {
        assert_eq!(song_query("Daft Punk - One More Time"), "Daft Punk One More Time");
        assert_eq!(song_query("  Björk – Jóga "), "Björk Jóga");
        assert_eq!(song_query("Some Station | Live"), "Some Station Live");
    }

    #[test]
    fn space_plays_the_last_station_before_anything_has() {
        let mut state = State::new(0.6, true, Vec::new(), vec![station("last"), station("before")]);
        state.start();
        state.columns.truncate(1); // nothing selected that plays
        state.focus = 0;
        state.columns[0].table.select(None);
        assert_eq!(play_command(&state.on_key(key(KeyCode::Char(' ')), Instant::now())), Some("last"));
    }
}
