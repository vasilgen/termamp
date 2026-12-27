//! The lists' state: the columns and the boxes, which one has the keys, and how
//! they're sorted. What's on screen (the search results go in the playlist's box), and
//! moving around them.

use std::time::Instant;

use ratatui::crossterm::event::KeyCode;
use termamp_core::index::{StationRef, Streams};

use crate::globe::weather::Showing;
use crate::lists::browse::{Column, Context, Section, Sort, Source};
use crate::player::state::Ffmpeg;
use crate::state::{IndexStatus, MINE, PAGE, PLAYED, Pane, RECENT, SIMILAR, State, thousands};

/// The lists, and where the keys are.
#[derive(Default)]
pub struct Lists {
    /// The Finder columns, Library first.
    pub columns: Vec<Column>,
    /// The column in focus, if the keys aren't in a box.
    pub focus: usize,
    /// The boxes over the lists: the playlist ([`MINE`]), Recent
    /// ([`RECENT`]), the songs played ([`PLAYED`]), and stations like the one playing
    /// ([`SIMILAR`]).
    pub boxes: Vec<Column>,
    /// The box keys act on, if they act on one (Tab goes there) instead of the lists.
    pub box_focus: Option<usize>,
    /// Whether the middle row (Recent, Played, More like this) is on screen: without
    /// it, as in a narrow or short window, Recent goes back in the Library.
    pub middle_row: bool,
    /// Whether the lists are on screen: a very short window shows only the player and
    /// the playlist, which then has the keys.
    pub on_screen: bool,
    pub sort: Sort,
    /// Only the best stream of each station (`b`).
    pub best_streams: bool,
    /// Most played stations from the API, shown until the station list is ready.
    pub api_top: Vec<StationRef>,
    /// The last click on a row, for double-clicks.
    pub last_click: Option<(Instant, Pane, usize)>,
}

/// The middle row's boxes, left to right.
const MIDDLE_ROW: [usize; 3] = [RECENT, PLAYED, SIMILAR];

impl State {
    /// The Finder columns.
    pub fn view(&self) -> &[Column] {
        &self.lists.columns
    }

    pub fn view_mut(&mut self) -> &mut [Column] {
        &mut self.lists.columns
    }

    /// The list column in focus, as a position in [`State::view`] (whether keys act on
    /// it, or on a box).
    pub fn focus(&self) -> usize {
        self.lists.focus
    }

    /// Where keys act: a list column, or a box.
    pub fn pane(&self) -> Pane {
        match self.lists.box_focus {
            Some(i) => Pane::Box(i),
            None => Pane::List(self.focus()),
        }
    }

    /// A column on screen. The playlist's box shows the search results while there are any.
    pub fn column(&self, pane: Pane) -> Option<&Column> {
        match pane {
            Pane::List(col) => self.lists.columns.get(col),
            Pane::Box(MINE) if self.search.results.is_some() => self.search.results.as_ref(),
            Pane::Box(i) => self.lists.boxes.get(i),
        }
    }

    pub fn column_mut(&mut self, pane: Pane) -> Option<&mut Column> {
        match pane {
            Pane::List(col) => self.lists.columns.get_mut(col),
            Pane::Box(MINE) if self.search.results.is_some() => self.search.results.as_mut(),
            Pane::Box(i) => self.lists.boxes.get_mut(i),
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
        self.selected_station().or(self.player.station()).cloned()
    }

    pub fn is_favorite(&self, uuid: &str) -> bool {
        self.library.is_favorite(uuid)
    }

    /// Which streams the lists show. Without ffmpeg, the best one that plays without it.
    pub fn streams(&self) -> Streams {
        match (self.lists.best_streams, self.player.ffmpeg == Ffmpeg::Ready) {
            (false, _) => Streams::All,
            (true, true) => Streams::Best,
            (true, false) => Streams::BestWithoutFfmpeg,
        }
    }

    /// How many stations there are, once the list is here: each one once, however many
    /// streams it has, and whatever the lists show.
    pub fn station_count(&self) -> Option<usize> {
        self.index.as_ref().map(|index| index.count(Streams::Best))
    }

    /// True while something on screen moves, so the app keeps redrawing.
    pub fn is_animating(&self) -> bool {
        self.search.loading
            || self.message.is_some()
            || self.player.is_moving()
            || matches!(
                self.index_status,
                IndexStatus::Loading | IndexStatus::Downloading(_) | IndexStatus::Refreshing(_)
            )
            || self.globe.turn.is_some_and(|turn| turn.is_turning(Instant::now()))
            || self.effects.is_running()
            || self.hits.moving
            // The weather's picture, on screen, is due its next frame, a star by the
            // globe is to twinkle or rest again, or the globe in pixels was painted
            // again (in a terminal it's drawn in dots under a popup).
            || (!self.hits.map.is_empty()
                && (self.hits.weather != self.globe.weather.as_ref().and_then(Showing::picture)
                    || self.hits.twinkle != self.twinkle()
                    || (self.pictures()
                        && self.hits.sphere.as_ref() != self.globe.painted.as_ref().map(|painted| &painted.shows))))
            // The station's name in pixels was painted again.
            || (!self.hits.title.is_empty()
                && self.pictures()
                && self.hits.title_shown.as_ref() != self.player.title.as_ref().map(|painted| &painted.shows))
    }

    /// Why columns that need the station list are empty.
    pub(crate) fn waiting_text(&self) -> String {
        match &self.index_status {
            IndexStatus::Loading => "Loading the station list…".into(),
            IndexStatus::Downloading(count) => {
                format!("Downloading the station list (first run only)… {} so far.", thousands(*count))
            }
            IndexStatus::Failed(error) => format!("Couldn't download the station list. {error} Restart to try again."),
            IndexStatus::Ready | IndexStatus::Refreshing(_) => String::new(),
        }
    }

    pub(crate) fn new_column(&self, source: Source) -> Column {
        let waiting = self.waiting_text();
        let context = self.context(&waiting);
        Column::new(source, &context)
    }

    pub(crate) fn context<'a>(&'a self, waiting: &'a str) -> Context<'a> {
        Context {
            index: self.index.as_ref(),
            favorites: &self.library.favorites,
            recent: &self.library.recent,
            liked: &self.library.liked,
            played: &self.library.played,
            playing: self.player.station(),
            api_top: &self.lists.api_top,
            sort: self.lists.sort,
            streams: self.streams(),
            middle_row: self.lists.middle_row,
            lists: self.lists.on_screen,
            waiting,
        }
    }

    /// Rebuilds the columns whose source matches, keeping selections.
    pub(crate) fn refresh_where(&mut self, matches: impl Fn(&Source) -> bool) {
        let waiting = self.waiting_text();
        let mut columns = std::mem::take(&mut self.lists.columns);
        let mut boxes = std::mem::take(&mut self.lists.boxes);
        let mut results = self.search.results.take();
        {
            let context = self.context(&waiting);
            for column in columns.iter_mut().chain(boxes.iter_mut()).filter(|column| matches(&column.source)) {
                column.rebuild(&context);
            }
            if let Some(results) = results.as_mut().filter(|results| matches(&results.source)) {
                if context.index.is_some() {
                    results.rebuild(&context);
                } else {
                    results.resort(&self.search.online, self.lists.sort);
                }
            }
        }
        self.lists.columns = columns;
        self.lists.boxes = boxes;
        self.search.results = results;
        self.fix_chain();
    }

    pub(crate) fn refresh(&mut self) {
        self.refresh_where(|_| true);
    }

    /// After a rebuild a selection may have moved to another entry: make sure each
    /// column still shows what the one before it has selected.
    pub(crate) fn fix_chain(&mut self) {
        for col in 0..self.lists.columns.len().saturating_sub(1) {
            let opens = self.lists.columns[col].selected_item().map(|item| &item.opens);
            if opens != Some(&self.lists.columns[col + 1].source) {
                self.open_next(col);
                break;
            }
        }
        self.lists.focus = self.lists.focus.min(self.lists.columns.len().saturating_sub(1));
        let focus = self.focus();
        if let Some(column) = self.view_mut().get_mut(focus)
            && column.selected().is_none()
            && !column.is_empty()
        {
            column.table.select(Some(0));
        }
    }

    /// Selects a row. In a menu that also opens the entry in the next column.
    pub(crate) fn select(&mut self, col: usize, row: usize) {
        let Some(column) = self.view_mut().get_mut(col) else { return };
        if row >= column.len() {
            return;
        }
        column.table.select(Some(row));
        self.open_next(col);
    }

    /// Replaces the columns after `col` with what its selected entry opens.
    pub(crate) fn open_next(&mut self, col: usize) {
        self.lists.columns.truncate(col + 1);
        if let Some(source) = self.lists.columns[col].selected_item().map(|item| item.opens.clone()) {
            let column = self.new_column(source);
            self.lists.columns.push(column);
        }
    }

    /// Selects a row in a list column or a box.
    pub(crate) fn select_in(&mut self, pane: Pane, row: usize) {
        match pane {
            Pane::List(col) => self.select(col, row),
            Pane::Box(_) => {
                if let Some(column) = self.column_mut(pane).filter(|column| row < column.len()) {
                    column.table.select(Some(row));
                }
            }
        }
    }

    /// The boxes that are on screen, and whether the `lists` are, from [`State::fit`]
    /// before drawing: keys stay off a box that isn't (in a short or narrow window),
    /// with no lists they go to the playlist, and with no middle row Recent goes back in
    /// the Library.
    pub fn keep_focus_on_screen(&mut self, shown: &[usize], lists: bool) {
        if self.lists.box_focus.is_some_and(|i| !shown.contains(&i)) {
            self.lists.box_focus = None;
        }
        if lists != self.lists.on_screen {
            self.lists.on_screen = lists;
            self.refresh_where(Source::is_favorites);
        }
        if !lists && self.lists.box_focus.is_none() {
            self.focus_pane(Pane::Box(MINE));
        }
        let middle_row = shown.contains(&RECENT);
        if middle_row != self.lists.middle_row {
            self.lists.middle_row = middle_row;
            self.refresh_where(|source| *source == Source::Library);
        }
    }

    /// The letter in a box's title (`a` Library, `y` Playlist, `i` Recent, `d` Played, `r`
    /// More like this): gives that box the keys. `r` in More like this brings stations like
    /// the one playing.
    pub(crate) fn jump(&mut self, source: Source) {
        if !self.lists.on_screen && source != Source::Section(Section::Favorites) {
            return self.say("That box shows in a bigger window.".into());
        }
        let boxed = match source {
            Source::Played => PLAYED,
            Source::Similar => SIMILAR,
            Source::Section(Section::Favorites) => MINE,
            Source::Section(Section::Recent) => RECENT,
            _ => return self.focus_pane(Pane::List(0)),
        };
        if boxed == RECENT && !self.lists.middle_row {
            // In the Library, last.
            self.select(0, Section::ALL.len());
            return self.focus_pane(Pane::List(1));
        }
        if !self.hits.shows(Pane::Box(boxed)) {
            return self.say("That box shows in a bigger window.".into());
        }
        if self.pane() == Pane::Box(SIMILAR) && boxed == SIMILAR {
            self.refresh_where(|source| *source == Source::Similar);
            self.lists.boxes[SIMILAR].table.select(None);
        }
        self.focus_pane(Pane::Box(boxed));
    }

    /// Gives a list column or a box the keys.
    pub(crate) fn focus_pane(&mut self, pane: Pane) {
        match pane {
            Pane::List(col) => {
                self.lists.box_focus = None;
                self.focus_column(col);
            }
            Pane::Box(i) => {
                self.lists.box_focus = Some(i);
                if let Some(column) = self.column_mut(pane)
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
    pub(crate) fn cycle_pane(&mut self, by: isize) {
        // Top to bottom: the playlist, the middle row's boxes, the lists.
        let mut panes = vec![Pane::Box(MINE)];
        panes.extend(MIDDLE_ROW.map(Pane::Box).into_iter().filter(|&pane| self.hits.shows(pane)));
        if self.lists.on_screen {
            panes.push(Pane::List(self.focus()));
        }
        let at = panes.iter().position(|&pane| pane == self.pane()).unwrap_or(0);
        let next = panes[(at as isize + by).rem_euclid(panes.len() as isize) as usize];
        self.focus_pane(next);
    }

    pub(crate) fn move_cursor(&mut self, code: KeyCode) {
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

    /// → in the lists: into the next column (Finder's →). In the middle row: to the box
    /// on the right. In the playlist, nothing (keys.rs gives ← → stations there).
    pub(crate) fn go_right(&mut self) {
        if let Some(i) = self.lists.box_focus {
            self.next_in_row(i, 1);
            return;
        }
        // In the last column the selected entry may not be open yet: the first genre isn't
        // after the start, so the Library stays in sight.
        if self.lists.focus + 1 == self.lists.columns.len() {
            let row = self.lists.columns[self.lists.focus].selected().unwrap_or(0);
            self.select(self.lists.focus, row);
        }
        if self.lists.focus + 1 < self.lists.columns.len() {
            self.lists.focus += 1;
            if self.lists.columns[self.lists.focus].selected().is_none() {
                self.select(self.lists.focus, 0);
            }
        }
    }

    pub(crate) fn go_left(&mut self) {
        if let Some(i) = self.lists.box_focus {
            self.next_in_row(i, -1);
            return;
        }
        self.lists.focus = self.lists.focus.saturating_sub(1);
    }

    /// From box `i` in the middle row to the one `by` to its right (or left), if shown.
    fn next_in_row(&mut self, i: usize, by: isize) {
        let at = MIDDLE_ROW.iter().position(|&b| b == i);
        let next = at.and_then(|at| at.checked_add_signed(by)).and_then(|at| MIDDLE_ROW.get(at));
        if let Some(&next) = next.filter(|&&next| self.hits.shows(Pane::Box(next))) {
            self.focus_pane(Pane::Box(next));
        }
    }

    pub(crate) fn focus_column(&mut self, col: usize) {
        if col < self.lists.columns.len() {
            self.lists.focus = col;
        }
    }

    /// `v` (or the tick in its title): the songs played, or only the ones you liked.
    pub(crate) fn toggle_liked_only(&mut self) {
        let liked = Source::Section(Section::Liked);
        let source = if self.lists.boxes[PLAYED].source == liked { Source::Played } else { liked };
        self.lists.boxes[PLAYED] = self.new_column(source);
        if self.hits.shows(Pane::Box(PLAYED)) {
            self.focus_pane(Pane::Box(PLAYED));
        }
    }
}
