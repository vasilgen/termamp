//! Everything the screen shows, and how keys, clicks and events change it.
//!
//! No I/O here: input goes in, [`Command`]s come out, and [`crate::app`] carries them
//! out. That keeps this part easy to test.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use ratatui::crossterm::event::KeyCode;
use ratatui::layout::{Position, Rect};
use termamp_app::config::Config;
use termamp_app::jobs::{Done, Job};
use termamp_app::library::Library;
use termamp_app::places::Places;
use termamp_core::Station;
use termamp_core::index::{Index, StationRef};

use crate::action::Action;

use crate::effects::Effects;
use crate::globe::sphere::Sphere;
use crate::globe::state::{Globe, Twinkle};
use crate::globe::weather::Picture;
use crate::lists::browse::{RESULT_LIMIT, Section, Source};
use crate::lists::state::Lists;
use crate::look::Look;
use crate::pixels::Pixels;
use crate::player::state::{Ffmpeg, Player};
use crate::player::title::Title;
use crate::popups::Popup;
use crate::search::state::Search;

/// The boxes, by their place in [`Lists::boxes`]: the songs played, stations like the one
/// playing, the playlist (beside the player, or under it), and the stations played lately.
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
const MESSAGE_FOR: Duration = Duration::from_secs(5);
pub(crate) const PAGE: usize = 10;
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

/// What drawing noted, for the state to keep (see [`State::on_drawn`]): where things are
/// to click, how far the lists scrolled to keep their cursors in sight, and how many
/// equalizer bars fit.
#[derive(Debug, Default)]
pub struct Hits {
    /// The list area of each column on screen (the boxes under the lists too), and
    /// where it is.
    pub columns: Vec<(Rect, Pane)>,
    /// The lists under the boxes, all their columns.
    pub lists: Rect,
    pub search: Rect,
    pub player: Rect,
    /// The equalizer (click to change its style) and the volume's line (click to set).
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
    /// The rows to tick in the QR picker and the introduction, and the number of each: in
    /// the QR picker, the station's place in the playlist.
    pub picks: Vec<(Rect, usize)>,
    /// Column titles, and the path to the columns scrolled out of view on the left: a
    /// click goes to that column (they're the back buttons).
    pub titles: Vec<(Rect, Pane)>,
    /// How far each list on screen is scrolled, and the QR picker's or the introduction's.
    pub scrolled: Vec<(Pane, usize)>,
    pub picker: Option<usize>,
    /// How many bars of the equalizer fit.
    pub eq_bars: Option<usize>,
    /// The star by the globe that twinkled, if one did.
    pub twinkle: Option<Twinkle>,
    /// The globe in pixels, if it was drawn so: what it showed.
    pub sphere: Option<Sphere>,
    /// The rows kept for the station's name, and what the name in pixels showed, if it
    /// was drawn so.
    pub title: Rect,
    pub title_shown: Option<Title>,
    /// An effect was on its way: once it's over, the screen is drawn again.
    pub moving: bool,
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
    pub(crate) fn column_at(&self, at: Position) -> Option<(Rect, Pane)> {
        self.columns.iter().copied().find(|(area, _)| area.contains(at))
    }

    /// True if the column was drawn: the boxes under the lists aren't in a short or a
    /// narrow window.
    pub(crate) fn shows(&self, pane: Pane) -> bool {
        self.columns.iter().any(|&(_, shown)| shown == pane)
    }

    pub(crate) fn button_at(&self, at: Position) -> Option<Action> {
        self.buttons.iter().find(|(area, _)| area.contains(at)).map(|(_, action)| action.clone())
    }
}

pub struct State {
    pub index: Option<Index>,
    pub index_status: IndexStatus,
    /// Favorites, Recent, Liked songs and the songs played. Set before [`State::start`].
    pub library: Library,
    /// The Finder columns and the boxes, where the keys are, and how they're sorted.
    pub lists: Lists,
    /// This build, from `App` (see `app::build_stamp`), or a newer one whose introduction
    /// was seen: it opens once in each. A test's is empty.
    pub build: String,
    /// What's typed in the search box, and the results.
    pub search: Search,

    /// What's playing, the volume, the equalizer and ffmpeg.
    pub player: Player,
    /// The popup on screen, if any: the introduction, help, a song menu, the QR picker
    /// or ffmpeg's.
    pub popup: Option<Popup>,
    pub message: Option<(String, Instant)>,
    /// For animations (spinner, scrolling titles).
    pub clock: Instant,

    /// The theme, the globe on or off, °C or °F.
    pub look: Look,
    /// Where the globe faces, and the weather's picture under it.
    pub globe: Globe,
    /// Where pictures are shown: the globe and the station's name are drawn in pixels
    /// ([`crate::pixels`]). None: in braille dots and block letters.
    pub pixels: Option<Pixels>,
    /// How many times as tall as it's wide a cell is ([`crate::pixels::cell_aspect`]).
    pub cell_aspect: f64,

    pub config: Config,
    /// Your city, the weather there and where the station playing is, and its town.
    pub places: Places,
    /// The last click on the equalizer: a double-click counts once.
    pub(crate) last_eq_click: Option<Instant>,
    /// What moves for a moment: the columns sliding, a station coming in.
    pub effects: Effects,
    /// Your offset from UTC in seconds, and the time (seconds since 1970), kept up to
    /// date by the app.
    pub local_offset: i32,
    pub now_unix: i64,

    pub hits: Hits,
    /// Where the mouse pointer is, if it has moved over the app.
    pub pointer: Option<Position>,
}

impl State {
    pub fn new(volume: f32, ffmpeg_found: bool, favorites: Vec<Station>, recent: Vec<Station>) -> Self {
        Self {
            index: None,
            index_status: IndexStatus::Loading,
            library: Library::new(favorites, recent, Vec::new(), Vec::new()),
            lists: Lists { middle_row: true, on_screen: true, ..Lists::default() },
            build: String::new(),
            search: Search::default(),
            player: Player::new(volume, ffmpeg_found),
            popup: None,
            message: None,
            clock: Instant::now(),
            look: Look::default(),
            globe: Globe::default(),
            pixels: None,
            cell_aspect: 2.0,
            config: Config::default(),
            places: Places::new(&Config::default(), None),
            last_eq_click: None,
            effects: Effects::default(),
            local_offset: 0,
            now_unix: 0,
            hits: Hits::default(),
            pointer: None,
        }
    }

    /// Does what a key or click asked for, and returns work for `App` to carry out.
    pub fn update(&mut self, action: Action) -> Vec<Command> {
        let local = self.index.is_some();
        match action {
            Action::PlayPause => return self.toggle(),
            Action::PlaySelected if self.selected_song().is_some() => return self.open_song_menu(),
            Action::PlaySelected => match self.selected_station().cloned() {
                Some(station) => return self.play(station),
                None => self.go_right(),
            },
            Action::Play(station) => return self.play(station),
            Action::PlayFavorite(number) => return self.play_favorite(number),
            Action::Next => return self.step(1),
            Action::Previous => return self.step(-1),
            Action::ChangeVolume(by) => return self.player.change_volume(by),
            Action::ToggleFavorite => match self.target_station() {
                Some(station) => return self.toggle_favorite(station),
                None => self.say("Select a station first, then press f.".into()),
            },
            Action::ToggleFavoritePlaying => {
                if let Some(station) = self.player.station().cloned() {
                    return self.toggle_favorite(station);
                }
            }
            Action::ToggleFavoriteOn(station) => return self.toggle_favorite(station),
            // `L`: the song under the cursor (in Liked songs or the songs played), or
            // else the one playing.
            Action::Like => {
                let song = self.selected_song().cloned().or_else(|| self.song_on_air());
                return self.toggle_like(song);
            }
            // The heart beside the song playing: that song, wherever the cursor is.
            Action::LikePlaying => {
                let song = self.song_on_air();
                return self.toggle_like(song);
            }
            Action::Undo => return self.undo_remove(),
            Action::MoveFavorite(by) => return self.move_favorite(by),
            Action::OpenSongMenu => return self.open_song_menu(),
            Action::OpenPlayingSong => return self.open_playing_song(),
            Action::LookupSong(service) => return self.lookup_song(service),
            Action::Share => self.share(),
            Action::TogglePick(row) => self.tick(row),
            Action::MovePicker(code) => self.on_picker_key(code),
            Action::IntroKey(code) => return self.on_intro_key(code),
            Action::StartSearch => self.search.active = true,
            Action::CloseSearch => self.search.active = false,
            Action::FinishSearch(now) => {
                self.search.active = false;
                if self.search.due.is_some() {
                    self.search.due = Some(now); // search now instead of waiting
                    return self.on_tick(now);
                }
            }
            Action::DeleteSearchChar(now) => {
                self.search.text.pop();
                self.search.changed(now, local);
            }
            Action::TypeSearch { ch, at } => {
                self.search.text.push(ch);
                self.search.changed(at, local);
            }
            Action::ClearSearch(now) => {
                self.search.text.clear();
                self.search.changed(now, local);
            }
            Action::SearchTag(number) => {
                if let Some(tag) = self.player.station().and_then(|station| station.describing_tags().nth(number)) {
                    return self.search_tag(&tag);
                }
            }
            Action::CycleSort => self.cycle_sort(),
            Action::ToggleBestStreams => return self.toggle_best_streams(),
            Action::ToggleLikedOnly => self.toggle_liked_only(),
            Action::Focus(pane) => {
                self.search.active = false;
                self.focus_pane(pane);
            }
            Action::CyclePane(by) => self.cycle_pane(by),
            Action::LeaveBox => self.lists.box_focus = None,
            Action::GoRight => self.go_right(),
            Action::GoLeft => self.go_left(),
            Action::MoveCursor(code) => self.move_cursor(code),
            Action::Jump(source) => self.jump(source),
            Action::CycleEqualizer => return self.cycle_equalizer(),
            Action::CycleTheme => return self.cycle_theme(),
            Action::ToggleGlobe => return self.toggle_globe(),
            Action::ToggleUnits => return self.toggle_units(),
            Action::ToggleMotion => return self.toggle_motion(),
            Action::OpenHelp => return self.open_help(),
            Action::OpenPage(page) => return self.open_page(page),
            Action::StartOver => return self.start_over(),
            Action::ClosePopup => return self.close_popup(),
            Action::RetryFfmpeg => return self.player.get_ffmpeg(),
            Action::Quit => return self.quit(),
        }
        Vec::new()
    }

    /// What drawing noted: the lists keep how far they scrolled, the player how many
    /// equalizer bars fit, and clicks go where things were drawn.
    pub fn on_drawn(&mut self, mut hits: Hits) {
        for (pane, offset) in std::mem::take(&mut hits.scrolled) {
            if let Some(column) = self.column_mut(pane) {
                *column.table.offset_mut() = offset;
            }
        }
        match (hits.picker, &mut self.popup) {
            (Some(offset), Some(Popup::Qr(picker))) => *picker.table.offset_mut() = offset,
            (Some(offset), Some(Popup::Intro(intro))) => intro.offset = offset,
            _ => {}
        }
        if let Some(bars) = hits.eq_bars {
            self.player.eq_bars = bars;
        }
        self.hits = hits;
    }

    /// The config file, and the city in the time zone's name for when it names none.
    pub fn apply_config(&mut self, config: Config, timezone_city: Option<String>) {
        self.places = Places::new(&config, timezone_city);
        self.config = config;
    }

    /// Opens on the playlist (it's what you come back for), on the station you played
    /// last if it's there; the lists below on Genres, which fill in once the station list
    /// is ready. With no stations of your own yet, the lists have the keys. With
    /// `autoplay` in the config, the station you played last starts playing.
    pub fn start(&mut self) -> Vec<Command> {
        let library = self.new_column(Source::Library);
        self.lists.columns = vec![library];
        let (mine, recent) = (Source::Section(Section::Favorites), Source::Section(Section::Recent));
        self.lists.boxes = vec![
            self.new_column(Source::Played),
            self.new_column(Source::Similar),
            self.new_column(mine),
            self.new_column(recent),
        ];
        self.select(0, 0); // Genres
        self.lists.focus = 1;
        if !self.lists.columns[1].is_empty() {
            self.select(1, 0);
        }
        if !self.library.favorites.is_empty() {
            self.focus_pane(Pane::Box(MINE));
            let last = self.library.recent.first().map(|station| station.stationuuid.as_str());
            let row = self.library.favorites.iter().position(|station| Some(station.stationuuid.as_str()) == last);
            if let Some(row) = row {
                self.lists.boxes[MINE].table.select(Some(row));
            }
        }
        let mut commands = Vec::new();
        if self.config.autoplay
            && let Some(last) = self.library.recent.first().cloned()
        {
            commands.extend(self.play(last));
        }
        commands.extend(self.places.locate().map(Command::Run));
        commands.extend(self.player.get_ffmpeg());
        commands
    }
}

/// The station list as it loads, and the clock's tick.
impl State {
    /// The clock's tick: messages go after a while, effects start and end, the globe
    /// turns, and the weather and the search go out when they're due.
    pub fn on_tick(&mut self, now: Instant) -> Vec<Command> {
        if self.move_effects(now) {
            return vec![Command::Quit]; // the screen has collapsed
        }
        if self.message.as_ref().is_some_and(|(_, since)| now.duration_since(*since) >= MESSAGE_FOR) {
            self.message = None;
        }
        self.move_globe(now);
        self.paint_title();
        let at = self.playing_location();
        let mut commands: Vec<Command> = self.places.due(now, at).into_iter().map(Command::Run).collect();
        if self.search.is_due(now) {
            commands.extend(self.search());
        }
        commands
    }

    /// The station list is downloading. When there's no saved one (the first start), the
    /// Top stations come from online meanwhile, so there's something to play.
    pub fn on_index_progress(&mut self, count: usize) -> Vec<Command> {
        if self.index.is_some() {
            self.index_status = IndexStatus::Refreshing(count);
            return Vec::new();
        }
        let started = self.index_status == IndexStatus::Loading;
        self.index_status = IndexStatus::Downloading(count);
        self.refresh_where(|source| {
            !matches!(source, Source::Section(Section::Top | Section::Favorites | Section::Recent))
        });
        // Not over a search on its way: one request at a time.
        if started && !self.search.loading { vec![self.search.ask_online(String::new())] } else { Vec::new() }
    }

    /// The station list is ready (from disk or freshly downloaded).
    pub fn on_index(&mut self, index: Index) -> Vec<Command> {
        // Stations change their stream addresses: keep favorites up to date.
        let changed = self.library.refresh_favorites(&index);
        self.index = Some(index);
        self.index_status = IndexStatus::Ready;
        self.refresh(); // the search too: it's done on the station list now
        self.recommend(); // the introduction may be waiting for it
        self.search.drop_request();
        self.search.failed = false;
        if let Some(results) = self.search.results.as_mut().filter(|results| results.selected().is_none()) {
            results.table.select((!results.is_empty()).then_some(0));
        }
        if changed { vec![Command::SaveFavorites] } else { Vec::new() }
    }

    pub fn on_index_failed(&mut self, error: &str) {
        let error = friendly_error(error);
        if self.index.is_some() {
            self.index_status = IndexStatus::Ready;
            self.say(format!("Couldn't update the station list. {error}"));
        } else {
            self.index_status = IndexStatus::Failed(error);
            self.refresh();
        }
    }
}

impl State {
    /// What a background job brought back. `App` carries out the commands that result.
    pub fn on_done(&mut self, done: Done) -> Vec<Command> {
        let now = Instant::now();
        match done {
            Done::Results(generation, result) => self.on_results(generation, result),
            Done::Located(result) => {
                if let Some(problem) = self.places.on_located(result, now) {
                    self.say(problem);
                }
                self.intro_located();
            }
            Done::Weather(key, result) => self.places.on_weather(key, result, now),
            Done::Town(key, result) => {
                if self.places.on_town(key, result, now) {
                    return vec![Command::SaveTowns];
                }
            }
            Done::IndexProgress(count) => return self.on_index_progress(count),
            Done::Index(index) => return self.on_index(*index),
            Done::IndexFailed(error) => self.on_index_failed(&error),
            Done::FfmpegProgress(percent) => return self.on_ffmpeg(Ffmpeg::Downloading(percent)),
            Done::Ffmpeg(Ok(path)) => {
                let mut commands = vec![Command::SetFfmpeg(path)];
                commands.extend(self.on_ffmpeg(Ffmpeg::Ready));
                return commands;
            }
            Done::Ffmpeg(Err(error)) => return self.on_ffmpeg(Ffmpeg::Missing(error)),
        }
        Vec::new()
    }
}

/// `66956` → `"66,956"`.
pub fn thousands(number: usize) -> String {
    let digits = number.to_string();
    let groups: Vec<_> = digits.as_bytes().rchunks(3).rev().map(String::from_utf8_lossy).collect();
    groups.join(",")
}

/// How many stations a search found: `2`, or `500+` when there are more than it shows.
pub fn found(results: usize) -> String {
    if results >= RESULT_LIMIT { format!("{RESULT_LIMIT}+") } else { thousands(results) }
}

/// Turns error chains into a short sentence, about a station or the station list.
pub fn friendly_error(error: &str) -> String {
    let lower = error.to_ascii_lowercase();
    if let Some(status) = lower.split("http status: ").nth(1) {
        let code: String = status.chars().take_while(char::is_ascii_digit).collect();
        return format!("Unavailable (HTTP {code}).");
    }
    if lower.contains("lookup address") || lower.contains("dns") {
        return "Can't reach the internet. Are you online?".into();
    }
    if lower.contains("timed out") || lower.contains("timeout") {
        return "No answer.".into();
    }
    if lower.contains("certificate") {
        return "The security certificate isn't valid.".into();
    }
    if lower.contains("connection refused") {
        return "The connection was refused.".into();
    }
    let first = error.lines().next().unwrap_or(error);
    if first.ends_with(['.', '!', '?']) { first.to_string() } else { format!("{first}.") }
}

#[cfg(test)]
pub(crate) mod tests;
