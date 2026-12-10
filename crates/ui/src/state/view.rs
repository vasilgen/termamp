//! What's on screen (the columns, the boxes, the search results in the playlist's box)
//! and moving around them.

use super::*;

/// The middle row's boxes, left to right.
const MIDDLE_ROW: [usize; 3] = [RECENT, PLAYED, SIMILAR];

impl State {
    /// The Finder columns.
    pub fn view(&self) -> &[Column] {
        &self.columns
    }

    pub fn view_mut(&mut self) -> &mut [Column] {
        &mut self.columns
    }

    /// The list column in focus, as a position in [`State::view`] (whether keys act on
    /// it, or on a box).
    pub fn focus(&self) -> usize {
        self.focus
    }

    /// Where keys act: a list column, or a box under the lists.
    pub fn pane(&self) -> Pane {
        match self.box_focus {
            Some(i) => Pane::Box(i),
            None => Pane::List(self.focus()),
        }
    }

    /// A column on screen. The playlist's box shows the search results while there are any.
    pub fn column(&self, pane: Pane) -> Option<&Column> {
        match pane {
            Pane::List(col) => self.columns.get(col),
            Pane::Box(MINE) if self.results.is_some() => self.results.as_ref(),
            Pane::Box(i) => self.boxes.get(i),
        }
    }

    pub fn column_mut(&mut self, pane: Pane) -> Option<&mut Column> {
        match pane {
            Pane::List(col) => self.columns.get_mut(col),
            Pane::Box(MINE) if self.results.is_some() => self.results.as_mut(),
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
        self.library.is_favorite(uuid)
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
            // The weather's picture is due its next frame.
            || (self.hits.weather.is_some() && self.hits.weather != self.weather.as_ref().and_then(Showing::picture))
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
    pub(super) fn waiting_text(&self) -> String {
        match &self.index_status {
            IndexStatus::Loading => "Loading the station list…".into(),
            IndexStatus::Downloading(count) => {
                format!("Downloading the station list (first run only)… {} stations so far.", thousands(*count))
            }
            IndexStatus::Failed(error) => format!("Couldn't download the station list: {error}. Restart to try again."),
            IndexStatus::Ready | IndexStatus::Refreshing(_) => String::new(),
        }
    }

    pub(super) fn new_column(&self, source: Source) -> Column {
        let waiting = self.waiting_text();
        let context = self.context(&waiting);
        Column::new(source, &context)
    }

    pub(super) fn context<'a>(&'a self, waiting: &'a str) -> Context<'a> {
        Context {
            index: self.index.as_ref(),
            favorites: &self.library.favorites,
            recent: &self.library.recent,
            liked: &self.library.liked,
            played: &self.library.played,
            playing: self.now.as_ref().map(|now| &now.station),
            api_top: &self.api_top,
            sort: self.sort,
            streams: self.streams(),
            middle_row: self.middle_row,
            lists: self.lists,
            waiting,
        }
    }

    /// Rebuilds the columns whose source matches, keeping selections.
    pub(super) fn refresh_where(&mut self, matches: impl Fn(&Source) -> bool) {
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

    pub(super) fn refresh(&mut self) {
        self.refresh_where(|_| true);
    }

    /// After a rebuild a selection may have moved to another entry: make sure each
    /// column still shows what the one before it has selected.
    pub(super) fn fix_chain(&mut self) {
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

    /// Selects a row. In a menu that also opens the entry in the next column.
    pub(super) fn select(&mut self, col: usize, row: usize) {
        let Some(column) = self.view_mut().get_mut(col) else { return };
        if row >= column.len() {
            return;
        }
        column.table.select(Some(row));
        self.open_next(col);
    }

    /// Replaces the columns after `col` with what its selected entry opens.
    pub(super) fn open_next(&mut self, col: usize) {
        self.columns.truncate(col + 1);
        if let Some(source) = self.columns[col].selected_item().map(|item| item.opens.clone()) {
            let column = self.new_column(source);
            self.columns.push(column);
        }
    }

    /// Selects a row in a list column or a box.
    pub(super) fn select_in(&mut self, pane: Pane, row: usize) {
        match pane {
            Pane::List(col) => self.select(col, row),
            Pane::Box(_) => {
                if let Some(column) = self.column_mut(pane).filter(|column| row < column.len()) {
                    column.table.select(Some(row));
                }
            }
        }
    }

    /// The boxes that are on screen, and whether the `lists` are, from [`crate::ui`]
    /// before it draws: keys stay off a box that isn't (in a short or narrow window),
    /// with no lists they go to the playlist, and with no middle row Recent goes back in
    /// the Library.
    pub fn keep_focus_on_screen(&mut self, shown: &[usize], lists: bool) {
        if self.box_focus.is_some_and(|i| !shown.contains(&i)) {
            self.box_focus = None;
        }
        if lists != self.lists {
            self.lists = lists;
            self.refresh_where(|source| source.is_favorites());
        }
        if !lists && self.box_focus.is_none() {
            self.focus_pane(Pane::Box(MINE));
        }
        let middle_row = shown.contains(&RECENT);
        if middle_row != self.middle_row {
            self.middle_row = middle_row;
            self.refresh_where(|source| *source == Source::Library);
        }
    }

    /// The letter in a box's title (`a` Library, `y` Playlist, `i` Recent, `d`
    /// Played, `r` More like this): gives that box the keys. `r` in More like this brings stations like
    /// the one playing.
    pub(super) fn jump(&mut self, source: Source) {
        if !self.lists && source != Source::Section(Section::Favorites) {
            return self.say("That box shows in a bigger window.".into());
        }
        let boxed = match source {
            Source::Played => PLAYED,
            Source::Similar => SIMILAR,
            Source::Section(Section::Favorites) => MINE,
            Source::Section(Section::Recent) => RECENT,
            _ => return self.focus_pane(Pane::List(0)),
        };
        if boxed == RECENT && !self.middle_row {
            // In the Library, last.
            self.select(0, Section::ALL.len());
            return self.focus_pane(Pane::List(1));
        }
        if !self.hits.shows(Pane::Box(boxed)) {
            return self.say("That box shows in a bigger window.".into());
        }
        if self.pane() == Pane::Box(SIMILAR) && boxed == SIMILAR {
            self.refresh_where(|source| *source == Source::Similar);
            self.boxes[SIMILAR].table.select(None);
        }
        self.focus_pane(Pane::Box(boxed));
    }

    /// Gives a list column or a box the keys.
    pub(super) fn focus_pane(&mut self, pane: Pane) {
        match pane {
            Pane::List(col) => {
                self.box_focus = None;
                self.focus_column(col);
            }
            Pane::Box(i) => {
                self.box_focus = Some(i);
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
    pub(super) fn cycle_pane(&mut self, by: isize) {
        // Top to bottom: the playlist, the middle row's boxes, the lists.
        let mut panes = vec![Pane::Box(MINE)];
        panes.extend(MIDDLE_ROW.map(Pane::Box).into_iter().filter(|&pane| self.hits.shows(pane)));
        if self.lists {
            panes.push(Pane::List(self.focus()));
        }
        let at = panes.iter().position(|&pane| pane == self.pane()).unwrap_or(0);
        let next = panes[(at as isize + by).rem_euclid(panes.len() as isize) as usize];
        self.focus_pane(next);
    }

    pub(super) fn move_cursor(&mut self, code: KeyCode) {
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
    pub(super) fn go_right(&mut self) {
        if let Some(i) = self.box_focus {
            self.next_in_row(i, 1);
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

    pub(super) fn go_left(&mut self) {
        if let Some(i) = self.box_focus {
            self.next_in_row(i, -1);
            return;
        }
        self.focus = self.focus.saturating_sub(1);
    }

    /// From box `i` in the middle row to the one `by` to its right (or left), if shown.
    fn next_in_row(&mut self, i: usize, by: isize) {
        let at = MIDDLE_ROW.iter().position(|&b| b == i);
        let next = at.and_then(|at| at.checked_add_signed(by)).and_then(|at| MIDDLE_ROW.get(at));
        if let Some(&next) = next.filter(|&&next| self.hits.shows(Pane::Box(next))) {
            self.focus_pane(Pane::Box(next));
        }
    }

    pub(super) fn focus_column(&mut self, col: usize) {
        if col < self.columns.len() {
            self.focus = col;
        }
    }

    /// `v` (or the tick in its title): the songs played, or only the ones you liked.
    pub(super) fn toggle_liked_only(&mut self) {
        let liked = Source::Section(Section::Liked);
        let source = if self.boxes[PLAYED].source == liked { Source::Played } else { liked };
        self.boxes[PLAYED] = self.new_column(source);
        if self.hits.shows(Pane::Box(PLAYED)) {
            self.focus_pane(Pane::Box(PLAYED));
        }
    }
}
