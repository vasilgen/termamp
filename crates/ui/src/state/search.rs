//! Searching, the station list as it loads, and where the station playing is.

use super::*;

impl State {
    /// Search box changed: schedule a search, or go back to browsing.
    pub(super) fn text_changed(&mut self, now: Instant) -> Vec<Command> {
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
        let at = self.playing_location();
        let mut commands: Vec<Command> = self.places.due(now, at).into_iter().map(Command::Run).collect();
        if self.search_due.is_some_and(|due| now >= due) {
            self.search_due = None;
            commands.extend(self.search());
        }
        commands
    }

    /// Where the station playing is, exactly or roughly.
    pub fn playing_location(&self) -> Option<Location> {
        let station = self.player.station()?;
        match &self.index {
            Some(index) => index.location(station),
            None => station.coordinates().map(|(latitude, longitude)| Location { latitude, longitude, exact: true }),
        }
    }

    /// What to call where the station playing is: its town, when its coordinates are
    /// known and the town has been found; otherwise its region, if the directory has one.
    pub fn playing_place_name(&self) -> Option<String> {
        let now = self.player.now.as_ref()?;
        let town = self.playing_location().and_then(|place| self.places.town_at(place));
        town.or_else(|| now.station.region().map(str::to_string))
    }

    /// Lists the stations with this tag: searches `#tag`, there and then. Esc clears it.
    pub(super) fn search_tag(&mut self, tag: &str) -> Vec<Command> {
        self.search_text = format!("#{tag}");
        self.search_active = false;
        self.search_due = None;
        self.search()
    }

    pub(super) fn search(&mut self) -> Vec<Command> {
        let query = self.search_text.trim().to_string();
        let showing = self.results.as_ref().map(|results| &results.source);
        if showing == Some(&Source::Search(query.clone())) && self.list_error.is_none() && !self.loading {
            return Vec::new();
        }
        let mut results = self.new_column(Source::Search(query.clone()));
        self.list_error = None;
        // The results show in the playlist's box, and it has the keys.
        self.box_focus = Some(MINE);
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
        vec![Command::Run(Job::Search { query, generation: self.generation })]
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
        let changed = self.library.refresh_favorites(&index);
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
}
