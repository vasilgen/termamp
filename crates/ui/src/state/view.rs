//! What's on screen (the columns, the boxes under them, the search results) and
//! moving around them.

use super::*;

impl State {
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
        if self.results.is_none() {
            self.open_next(col);
        }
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
    pub(super) fn focus_pane(&mut self, pane: Pane) {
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
    pub(super) fn cycle_pane(&mut self, by: isize) {
        let mut panes = vec![Pane::List(self.focus())];
        panes.extend([Pane::Box(PLAYED), Pane::Box(SIMILAR)].into_iter().filter(|&pane| self.hits.shows(pane)));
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

    /// Into the next column (Finder's →). Under the lists: to the box on the right.
    pub(super) fn go_right(&mut self) {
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

    pub(super) fn go_left(&mut self) {
        if self.box_focus.is_some() {
            self.focus_pane(Pane::Box(PLAYED));
            return;
        }
        if self.results.is_none() {
            self.focus = self.focus.saturating_sub(1);
        }
    }

    pub(super) fn focus_column(&mut self, col: usize) {
        if self.results.is_none() && col < self.columns.len() {
            self.focus = col;
        }
    }
}
