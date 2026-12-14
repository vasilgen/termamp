//! Everything the screen shows, and how keys, clicks and events change it.
//!
//! No I/O here: input goes in, [`Command`]s come out, and [`crate::app`] carries them
//! out. That keeps this part easy to test.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use ratatui::layout::{Position, Rect};
use ratatui::widgets::TableState;
use termamp_app::config::Config;
use termamp_app::files::Song;
use termamp_app::jobs::{Done, Job, Service, song_query};
use termamp_app::library::{Library, Undone};
use termamp_app::places::Places;
use termamp_audio::Event;
use termamp_core::Station;
use termamp_core::index::{Index, Location, StationRef, Streams};
use termamp_core::weather::Units;

use crate::action::Action;
use crate::browse::{Column, Context, Section, Sort, Source};
use crate::equalizer::{self, Meter};
use crate::globe::{MapStyle, Turn};
use crate::settings::Settings;
use crate::theme::{Depth, Palette, Theme, default_index};
use crate::weather::{Picture, Showing};

mod done;
mod keys;
mod library;
mod mouse;
mod playback;
mod search;
mod view;

/// Wait this long after the last keystroke before searching the directory online
/// (before the station list has downloaded) or the local station list.
pub const ONLINE_SEARCH_DELAY: Duration = Duration::from_millis(400);
pub const LOCAL_SEARCH_DELAY: Duration = Duration::from_millis(120);
pub const MIN_SEARCH_CHARS: usize = 2;

/// The boxes, by their place in [`State::boxes`]: under the lists the songs played and
/// stations like the one playing; at the top, beside or under the player, the playlist.
pub const PLAYED: usize = 0;
pub const SIMILAR: usize = 1;
pub const MINE: usize = 2;
pub const RECENT: usize = 3;

/// Where a column is on screen: in the lists (its position in [`State::view`]), or one
/// of the boxes ([`PLAYED`], [`SIMILAR`], [`MINE`]). Keys act on one at a time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pane {
    List(usize),
    Box(usize),
}
/// The most stations the QR code takes: the phone's player shows five.
pub const SHARE_MOST: usize = 5;
const VOLUME_STEP: f32 = 0.05;
const MESSAGE_FOR: Duration = Duration::from_secs(5);
const PAGE: usize = 10;
const DOUBLE_CLICK: Duration = Duration::from_millis(400);
/// Something for the app to do.
#[derive(Debug, Clone, PartialEq)]
pub enum Command {
    Play(StationRef),
    Stop,
    SetVolume(f32),
    /// ffmpeg finished downloading: where its program is.
    SetFfmpeg(PathBuf),
    /// Work for the background: searches, downloads, the weather and the like.
    Run(Job),
    SaveFavorites,
    SaveRecent,
    SaveLiked,
    /// The songs played changed.
    SavePlayed,
    /// Theme, equalizer or volume changed.
    SaveSettings,
    /// The cache of town names changed.
    SaveTowns,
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

/// The QR picker (`c`): the playlist, with the stations the code takes to your phone
/// ticked.
#[derive(Debug, Default)]
pub struct Picker {
    /// One for each station in the playlist, in its order: in the code or not.
    pub ticked: Vec<bool>,
    /// The row with the cursor, and how far the list is scrolled.
    pub table: TableState,
}

/// The one popup open. A new one replaces the old one; none waits underneath.
pub enum Popup {
    Intro,
    Help,
    SongMenu(String),
    Qr(Picker),
    Ffmpeg(FfmpegPopup),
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
    /// The globe.
    pub map: Rect,
    /// The weather's picture under it.
    pub weather: Option<Picture>,
    pub buttons: Vec<(Rect, Action)>,
    /// Keys that can be clicked, as if pressed: the hints at the bottom, the welcome's,
    /// "esc clears" in the search line.
    pub keys: Vec<(Rect, KeyCode)>,
    /// The same in the help or the ffmpeg popup, which take the clicks while open.
    pub overlay_keys: Vec<(Rect, KeyCode)>,
    /// The QR picker's rows, and the place in the playlist of the station on each.
    pub picks: Vec<(Rect, usize)>,
    /// Column titles, and the path to the columns scrolled out of view on the left: a
    /// click goes to that column (they're the back buttons).
    pub titles: Vec<(Rect, Pane)>,
}

/// What lights up under the mouse pointer, so it's plain what can be clicked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hover {
    /// A key, button or back arrow: drawn in the accent colour.
    Button(Rect),
    /// A row of a list (not the selected one, which stands out already) or the volume:
    /// a faint bar under it.
    Faint(Rect),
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

    fn button_at(&self, at: Position) -> Option<Action> {
        self.buttons.iter().find(|(area, _)| area.contains(at)).map(|(_, action)| action.clone())
    }
}

pub struct State {
    pub index: Option<Index>,
    pub index_status: IndexStatus,
    /// Favorites, Recent, Liked songs and the songs played. Set before [`State::start`].
    pub library: Library,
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
    /// Whether the middle row (Recent, Played, More like this) is on screen: without
    /// it, as in a narrow or short window, Recent goes back in the Library.
    middle_row: bool,
    /// Whether the lists are on screen: a very short window shows only the player and
    /// The playlist, which then has the keys.
    lists: bool,
    /// This build, from `App` (see `app::build_stamp`): the introduction opens once in
    /// each. A test's is empty.
    pub build: String,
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
    pub volume: f32,
    pub ffmpeg: Ffmpeg,
    /// The popup on screen, if any: the introduction, help, a song menu, the QR picker
    /// or ffmpeg's.
    pub popup: Option<Popup>,
    pub message: Option<(String, Instant)>,
    /// For animations (spinner, scrolling titles).
    pub clock: Instant,

    pub theme: Theme,
    themes: Vec<Palette>,
    theme_index: usize,
    depth: Depth,
    pub eq_style: equalizer::Style,
    pub meter: Meter,
    /// How many bars the equalizer has room for, as last drawn.
    pub eq_bars: usize,
    pub map_style: MapStyle,
    /// °C or °F, if you've chosen in the app (see [`State::units`]).
    pub units: Option<Units>,
    /// Where the globe faces and where it's turning, once it has been drawn.
    pub globe: Option<Turn>,

    pub config: Config,
    /// The weather's picture under the globe.
    pub weather: Option<Showing>,
    /// Your city, the weather there and where the station playing is, and its town.
    pub places: Places,
    /// The last click on the equalizer: a double-click counts once.
    last_eq_click: Option<Instant>,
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
        Self {
            index: None,
            index_status: IndexStatus::Loading,
            library: Library::new(favorites, recent, Vec::new(), Vec::new()),
            api_top: Vec::new(),
            sort: Sort::Natural,
            best_streams: false,
            columns: Vec::new(),
            boxes: Vec::new(),
            box_focus: None,
            middle_row: true,
            lists: true,
            build: String::new(),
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
            volume,
            ffmpeg: if ffmpeg_found { Ffmpeg::Ready } else { Ffmpeg::Missing("not installed".into()) },
            popup: None,
            message: None,
            clock: Instant::now(),
            theme: Theme::default(),
            themes: Palette::builtin(),
            theme_index: default_index(&Palette::builtin()),
            depth: Depth::TrueColor,
            eq_style: equalizer::Style::default(),
            meter: Meter::default(),
            eq_bars: 20,
            weather: None,
            map_style: MapStyle::default(),
            units: None,
            globe: None,
            config: Config::default(),
            places: Places::new(&Config::default(), None),
            last_eq_click: None,
            local_offset: 0,
            now_unix: 0,
            hits: Hits::default(),
            last_click: None,
            pointer: None,
        }
    }

    /// Does what a key or click asked for, and returns work for `App` to carry out.
    pub fn update(&mut self, action: Action) -> Vec<Command> {
        match action {
            Action::PlayPause => self.toggle(),
            Action::PlaySelected => {
                if self.selected_song().is_some() {
                    self.open_song_menu()
                } else {
                    match self.selected_station().cloned() {
                        Some(station) => self.play(station),
                        None => {
                            self.go_right();
                            Vec::new()
                        }
                    }
                }
            }
            Action::Play(station) => self.play(station),
            Action::PlayFavorite(number) => self.play_favorite(number),
            Action::Next => self.step(1),
            Action::Previous => self.step(-1),
            Action::ChangeVolume(by) => self.change_volume(by),
            Action::ToggleFavorite => match self.target_station() {
                Some(station) => self.toggle_favorite(station),
                None => {
                    self.say("Select a station first, then press f.".into());
                    Vec::new()
                }
            },
            Action::ToggleFavoritePlaying => {
                let station = self.now.as_ref().map(|now| now.station.clone());
                station.map(|station| self.toggle_favorite(station)).unwrap_or_default()
            }
            Action::ToggleFavoriteOn(station) => self.toggle_favorite(station),
            Action::Like => self.toggle_like(),
            Action::Undo => self.undo_remove(),
            Action::MoveFavorite(by) => self.move_favorite(by),
            Action::OpenSongMenu => self.open_song_menu(),
            Action::OpenPlayingSong => {
                self.popup = self.song_playing().map(|title| Popup::SongMenu(title.to_string()));
                Vec::new()
            }
            Action::LookupSong(service) => {
                let Some(Popup::SongMenu(title)) = self.popup.take() else { return Vec::new() };
                self.say(format!("Looking up “{title}” on {}…", service.name()));
                vec![Command::Run(Job::OpenSong { service, query: song_query(&title) })]
            }
            Action::Share => {
                self.share();
                Vec::new()
            }
            Action::TogglePick(row) => {
                self.tick(row);
                Vec::new()
            }
            Action::MovePicker(code) => {
                self.on_picker_key(code);
                Vec::new()
            }
            Action::StartSearch => {
                self.search_active = true;
                Vec::new()
            }
            Action::CloseSearch => {
                self.search_active = false;
                Vec::new()
            }
            Action::FinishSearch(now) => {
                self.search_active = false;
                if self.search_due.is_some() {
                    self.search_due = Some(now);
                    return self.on_tick(now);
                }
                Vec::new()
            }
            Action::DeleteSearchChar(now) => {
                self.search_text.pop();
                self.text_changed(now)
            }
            Action::TypeSearch { ch, at } => {
                self.search_text.push(ch);
                self.text_changed(at)
            }
            Action::ClearSearch(now) => {
                self.search_text.clear();
                self.text_changed(now)
            }
            Action::SearchTag(number) => {
                let tag = self.now.as_ref().and_then(|now| now.station.tag_list().nth(number));
                tag.map(|tag| self.search_tag(&tag)).unwrap_or_default()
            }
            Action::CycleSort => {
                self.cycle_sort();
                Vec::new()
            }
            Action::ToggleBestStreams => self.toggle_best_streams(),
            Action::ToggleLikedOnly => {
                self.toggle_liked_only();
                Vec::new()
            }
            Action::Focus(pane) => {
                self.search_active = false;
                self.focus_pane(pane);
                Vec::new()
            }
            Action::CyclePane(by) => {
                self.cycle_pane(by);
                Vec::new()
            }
            Action::LeaveBox => {
                self.box_focus = None;
                Vec::new()
            }
            Action::GoRight => {
                self.go_right();
                Vec::new()
            }
            Action::GoLeft => {
                self.go_left();
                Vec::new()
            }
            Action::MoveCursor(code) => {
                self.move_cursor(code);
                Vec::new()
            }
            Action::Jump(source) => {
                self.jump(source);
                Vec::new()
            }
            Action::CycleEqualizer => self.cycle_equalizer(),
            Action::CycleTheme => self.cycle_theme(),
            Action::ToggleGlobe => self.toggle_globe(),
            Action::ToggleUnits => self.toggle_units(),
            Action::OpenHelp => {
                let seen = matches!(self.popup, Some(Popup::Intro));
                self.popup = Some(Popup::Help);
                if seen { vec![Command::SaveSettings] } else { Vec::new() }
            }
            Action::ClosePopup => {
                let seen = matches!(self.popup, Some(Popup::Intro));
                self.popup = None;
                if seen { vec![Command::SaveSettings] } else { Vec::new() }
            }
            Action::RetryFfmpeg => self.get_ffmpeg(),
            Action::Quit => vec![Command::Quit],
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
            .unwrap_or_else(|| default_index(&self.themes));
        self.theme = Theme::new(&self.themes[self.theme_index], depth);
        self.eq_style = settings.equalizer;
        self.map_style = settings.map;
        self.units = settings.units;
        self.best_streams = settings.best_streams;
        self.popup = (settings.intro.as_deref() != Some(self.build.as_str())).then_some(Popup::Intro);
        if let Some(volume) = settings.volume {
            self.volume = volume.clamp(0.0, 1.0);
        }
    }

    /// The config file, and the city in the time zone's name for when it names none.
    pub fn apply_config(&mut self, config: Config, timezone_city: Option<String>) {
        self.places = Places::new(&config, timezone_city);
        self.config = config;
    }

    pub fn settings(&self) -> Settings {
        Settings {
            theme: Some(self.theme.name.clone()),
            equalizer: self.eq_style,
            volume: Some(self.volume),
            best_streams: self.best_streams,
            map: self.map_style,
            units: self.units,
            intro: (!matches!(self.popup, Some(Popup::Intro))).then(|| self.build.clone()),
        }
    }

    /// °C or °F: what you chose with `w`, or else the config's.
    pub fn units(&self) -> Units {
        self.units.unwrap_or(self.config.units)
    }

    /// Whether a popup is open: keys and clicks go to it, and the rest is faded.
    pub fn modal(&self) -> bool {
        self.popup.is_some()
    }

    /// Opens on the playlist (it's what you come back for), on the station you played
    /// last if it's there; the lists below on Genres, which fill in once the station list
    /// is ready. With no stations of your own yet, the lists have the keys. With
    /// `autoplay` in the config, the station you played last starts playing.
    pub fn start(&mut self) -> Vec<Command> {
        let library = self.new_column(Source::Library);
        self.columns = vec![library];
        let (mine, recent) = (Source::Section(Section::Favorites), Source::Section(Section::Recent));
        self.boxes = vec![
            self.new_column(Source::Played),
            self.new_column(Source::Similar),
            self.new_column(mine),
            self.new_column(recent),
        ];
        self.select(0, 0); // Genres
        self.focus = 1;
        if !self.columns[1].is_empty() {
            self.select(1, 0);
        }
        if !self.library.favorites.is_empty() {
            self.focus_pane(Pane::Box(MINE));
            let last = self.library.recent.first().map(|station| station.stationuuid.as_str());
            let row = self.library.favorites.iter().position(|station| Some(station.stationuuid.as_str()) == last);
            if let Some(row) = row {
                self.boxes[MINE].table.select(Some(row));
            }
        }
        let mut commands = Vec::new();
        if self.config.autoplay
            && let Some(last) = self.library.recent.first().cloned()
        {
            commands.extend(self.play(last));
        }
        if self.index.is_none() {
            self.generation += 1;
            self.loading = true;
            self.pending_query.clear();
            commands.push(Command::Run(Job::Search { query: String::new(), generation: self.generation }));
        }
        commands.extend(self.places.locate().map(Command::Run));
        commands.extend(self.get_ffmpeg());
        commands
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
pub(crate) mod tests;
