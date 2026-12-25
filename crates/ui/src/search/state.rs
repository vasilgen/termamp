//! The search: what's typed, when to search, and the results, which show in the
//! playlist's box. Before the station list is ready, searches go online to
//! radio-browser; once it's there, they're done on it, as you type.

use std::sync::Arc;
use std::time::{Duration, Instant};

use termamp_app::jobs::Job;
use termamp_core::Station;
use termamp_core::index::StationRef;

use crate::lists::browse::{Column, Section, Source};
use crate::state::{Command, MINE, State, friendly_error};

/// Wait this long after the last keystroke before searching the directory online
/// (before the station list has downloaded) or the local station list.
pub const ONLINE_SEARCH_DELAY: Duration = Duration::from_millis(400);
pub const LOCAL_SEARCH_DELAY: Duration = Duration::from_millis(120);
pub const MIN_SEARCH_CHARS: usize = 2;

#[derive(Default)]
pub struct Search {
    /// What's typed in the search box.
    pub text: String,
    /// Whether the search box has the keys.
    pub active: bool,
    /// When to search, once typing has stopped for a moment.
    pub due: Option<Instant>,
    /// Counts the requests online: the answer to an older one is dropped.
    pub generation: u64,
    /// What the request online on its way asked for (nothing: the Top stations).
    pub pending: String,
    /// A request online is on its way.
    pub loading: bool,
    /// The last request online failed: the same search asks again.
    pub failed: bool,
    /// The results, shown in the playlist's box while there's a search.
    pub results: Option<Column>,
    /// Online results in their natural order, for re-sorting.
    pub online: Vec<StationRef>,
}

impl Search {
    /// The text changed: search once typing stops (sooner on the station list,
    /// `local`); with nothing typed, back to browsing.
    pub fn changed(&mut self, now: Instant, local: bool) {
        let text = self.text.trim();
        if text.is_empty() {
            self.due = None;
            self.results = None;
            self.failed = false;
            self.drop_request();
            return;
        }
        let delay = if local { LOCAL_SEARCH_DELAY } else { ONLINE_SEARCH_DELAY };
        let long_enough = text.trim_start_matches('#').chars().count() >= MIN_SEARCH_CHARS;
        self.due = long_enough.then(|| now + delay);
    }

    /// True once it's time to search, typing having stopped. It's then no longer due.
    pub fn is_due(&mut self, now: Instant) -> bool {
        let due = self.due.is_some_and(|due| now >= due);
        if due {
            self.due = None;
        }
        due
    }

    /// Asks radio-browser for the stations matching `query`, or with none, the Top
    /// stations.
    pub fn ask_online(&mut self, query: String) -> Command {
        self.generation += 1;
        self.loading = true;
        self.pending = query.clone();
        Command::Run(Job::Search { query, generation: self.generation })
    }

    /// Forgets the request online on its way: its answer will be dropped.
    pub fn drop_request(&mut self) {
        self.generation += 1;
        self.loading = false;
    }

    /// An answer from online: what it asked for, or None if it's to an older request.
    fn answered(&mut self, generation: u64) -> Option<String> {
        if generation != self.generation {
            return None;
        }
        self.loading = false;
        Some(std::mem::take(&mut self.pending))
    }
}

/// The search where it meets the rest: the lists, and the station list.
impl State {
    /// Lists the stations with this tag: searches `#tag`, there and then. Esc clears it.
    pub(crate) fn search_tag(&mut self, tag: &str) -> Vec<Command> {
        self.search.text = format!("#{tag}");
        self.search.active = false;
        self.search.due = None;
        self.search()
    }

    pub(crate) fn search(&mut self) -> Vec<Command> {
        let query = self.search.text.trim().to_string();
        let showing = self.search.results.as_ref().map(|results| &results.source);
        if showing == Some(&Source::Search(query.clone())) && !self.search.failed && !self.search.loading {
            return Vec::new();
        }
        let mut results = self.new_column(Source::Search(query.clone()));
        self.search.failed = false;
        self.search.online.clear();
        // The results show in the playlist's box, and it has the keys.
        self.lists.box_focus = Some(MINE);
        if self.index.is_some() {
            if !results.is_empty() {
                results.table.select(Some(0));
            }
            self.search.results = Some(results);
            self.search.loading = false;
            return Vec::new();
        }
        results.empty = "Searching…".into();
        self.search.results = Some(results);
        vec![self.search.ask_online(query)]
    }

    /// Online search results (only used until the station list is ready).
    pub fn on_results(&mut self, generation: u64, result: Result<Vec<Station>, String>) {
        // None: an older search finished after a newer one started.
        let Some(query) = self.search.answered(generation) else { return };
        match result {
            Ok(stations) => {
                let stations: Vec<StationRef> = stations.into_iter().map(Arc::new).collect();
                if query.is_empty() {
                    self.lists.api_top = stations;
                    self.refresh_where(|source| *source == Source::Section(Section::Top));
                } else if let Some(results) = &mut self.search.results {
                    results.empty = format!("No stations match “{query}”.");
                    results.resort(&stations, self.lists.sort);
                    if !results.is_empty() {
                        results.table.select(Some(0));
                    }
                    self.search.online = stations;
                }
            }
            Err(error) => {
                let error = format!("Couldn't load stations. {}", friendly_error(&error));
                for column in self.lists.columns.iter_mut().chain(&mut self.search.results) {
                    if matches!(column.source, Source::Section(Section::Top) | Source::Search(_)) {
                        column.empty.clone_from(&error);
                    }
                }
                self.search.failed = true;
            }
        }
    }
}
