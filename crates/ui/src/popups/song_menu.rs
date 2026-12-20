//! The song menu (`o`): where to look a song up, on Spotify, YouTube and the others.

use ratatui::crossterm::event::KeyCode;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::Stylize;
use ratatui::text::Line;
use termamp_app::jobs::{Job, Service, song_query};
use unicode_width::UnicodeWidthStr;

use super::{POPUP_EDGES, Popup, centered, open, popup_block};
use crate::action::Action;
use crate::shared::{Ui, clickable, key_hints, truncate};
use crate::state::{Command, State};

/// A service's letter looks the song up there; esc, q or o close the menu.
pub fn action_for(code: KeyCode) -> Option<Action> {
    match code {
        KeyCode::Esc | KeyCode::Char('q' | 'o') => Some(Action::ClosePopup),
        KeyCode::Char(ch) => {
            Service::ALL.into_iter().find(|service| service.key() == ch.to_ascii_lowercase()).map(Action::LookupSong)
        }
        _ => None,
    }
}

impl State {
    /// `o`: asks where to look the song up: the liked song under the cursor, or the one
    /// playing.
    pub(crate) fn open_song_menu(&mut self) -> Vec<Command> {
        let title = match self.selected_song() {
            Some(song) => Some(song.title.clone()),
            None => self.player.song().map(str::to_string),
        };
        let Some(title) = title else {
            self.say("No song to look up: pick a liked song, or play a station that says what's on.".into());
            return Vec::new();
        };
        self.popup = Some(Popup::SongMenu(title));
        Vec::new()
    }

    /// The song playing, double-clicked: where to look it up.
    pub(crate) fn open_playing_song(&mut self) -> Vec<Command> {
        self.popup = self.player.song().map(|title| Popup::SongMenu(title.to_string()));
        Vec::new()
    }

    /// Looks the song up on `service`, in the browser, and closes the menu.
    pub(crate) fn lookup_song(&mut self, service: Service) -> Vec<Command> {
        let Some(Popup::SongMenu(title)) = self.popup.take() else { return Vec::new() };
        self.say(format!("Looking up “{title}” on {}…", service.name()));
        vec![Command::Run(Job::OpenSong { service, query: song_query(&title) })]
    }
}

/// The song, and where to look it up, two services to a row. Each can be clicked.
pub fn view(ui: &mut Ui, title: &str) {
    let t = ui.t;
    let screen = ui.frame.area();
    let rows = Service::ALL.len().div_ceil(2);
    let width = (title.width() as u16 + POPUP_EDGES).max(40).min(screen.width.saturating_sub(2));
    let area = centered(screen, width, rows as u16 + 6);
    let inner = open(ui, area, popup_block("Look the song up on", t));
    let [name, _, services, _, close] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Fill(1),
        Constraint::Length(1),
        Constraint::Length(1),
    ])
    .areas(inner);
    ui.text(name, truncate(Line::from(title.to_string().fg(t.text).bold()), usize::from(name.width)));
    let mut hint = |key: &str, what: &str, row: Rect| {
        let (hints, spots) = key_hints(&[(key, what)], usize::MAX, "", t);
        ui.text(row, hints);
        clickable(&mut ui.hits.overlay_keys, row, spots);
    };
    let columns: [Rect; 2] = Layout::horizontal([Constraint::Fill(1); 2]).areas(services);
    for (i, service) in Service::ALL.iter().enumerate() {
        let column = columns[i % 2];
        let row = Rect { y: column.y + (i / 2) as u16, height: 1, ..column }.intersection(column);
        hint(&service.key().to_string(), service.name(), row);
    }
    hint("esc", "close", close);
}
