//! The introduction, on the first start, in three steps: what you like, stations for it
//! to begin the playlist with, and how to use the app. With a playlist already, only the
//! last one. Closing it is remembered (see [`State::close_popup`]).

use std::collections::VecDeque;

use ratatui::crossterm::event::KeyCode;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::Stylize;
use ratatui::text::Line;
use ratatui::widgets::{Paragraph, Wrap};
use termamp_core::index::{GenreRef, StationRef};

use super::{POPUP_EDGES, Popup, open, popup_block, text_popup, tick_row};
use crate::action::Action;
use crate::shared::{Ui, clickable, key_hints, spinner, wrapped_rows};
use crate::state::{Command, IndexStatus, MINE, Pane, State, thousands};
use crate::theme::Theme;

/// What there is to like: genres, by their names in the directory's list (`genres.toml`).
const TASTES: [&str; 16] = [
    "Pop",
    "Rock",
    "Classic Rock",
    "Alternative & Indie",
    "Metal",
    "Jazz",
    "Soul, R&B & Funk",
    "Hip Hop",
    "Electronic",
    "House",
    "Ambient & Chill",
    "Lo-fi",
    "Classical",
    "Latin",
    "Reggae & Ska",
    "80s",
];
/// The row under them: stations from your country, once your city is found.
const LOCAL: usize = TASTES.len();
/// The most stations it adds, and how many more there are to swap them for.
const MOST: usize = 5;
const SPARE: usize = 45;
/// The width inside the steps with rows to tick: the welcome fits on a line.
const WIDTH: u16 = 64;
const WELCOME: &str = "Radio stations from all over the world, free, in your terminal.";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Tastes,
    Stations,
    Keys,
}

#[derive(Debug)]
pub struct Intro {
    pub step: Step,
    /// The playlist was empty: all three steps, not only the last.
    new: bool,
    /// The row with the cursor.
    pub cursor: usize,
    /// One for each of [`TASTES`], and [`LOCAL`].
    liked: [bool; LOCAL + 1],
    /// The stations to tick, and the ones to swap them for.
    offered: Vec<(StationRef, bool)>,
    spare: VecDeque<StationRef>,
}

impl Intro {
    pub fn new(new: bool) -> Self {
        let step = if new { Step::Tastes } else { Step::Keys };
        Self { step, new, cursor: 0, liked: [false; LOCAL + 1], offered: Vec::new(), spare: VecDeque::new() }
    }

    /// Ticks a row, or unticks it.
    pub fn tick(&mut self, row: usize) {
        self.cursor = row;
        let ticked = match self.step {
            Step::Tastes => self.liked.get_mut(row),
            _ => self.offered.get_mut(row).map(|(_, on)| on),
        };
        if let Some(on) = ticked {
            *on = !*on;
        }
    }

    /// `r`: other stations in place of the unticked ones, or of all if all are ticked.
    fn swap(&mut self) {
        let all = self.offered.iter().all(|(_, on)| *on);
        for slot in self.offered.iter_mut().filter(|(_, on)| all || !on) {
            if let Some(other) = self.spare.pop_front() {
                self.spare.push_back(std::mem::replace(slot, (other, true)).0);
            }
        }
    }
}

impl State {
    /// A key in the introduction. In the last step any key closes it; before, `esc` skips
    /// to that step.
    pub(crate) fn on_intro_key(&mut self, code: KeyCode) -> Vec<Command> {
        let local = self.places.home.is_some();
        let Some(Popup::Intro(intro)) = &mut self.popup else { return Vec::new() };
        let (across, rows) = match intro.step {
            Step::Tastes => (2, LOCAL + usize::from(local)),
            _ => (1, intro.offered.len()),
        };
        match (intro.step, code) {
            (Step::Keys, KeyCode::Char('?')) => return self.open_help(),
            (Step::Keys, KeyCode::Enter) if intro.new && !self.library.favorites.is_empty() => {
                let mut commands = self.close_popup();
                commands.extend(self.play_favorite(0));
                return commands;
            }
            (Step::Keys, _) => return self.close_popup(),
            (_, KeyCode::Esc | KeyCode::Char('q')) => intro.step = Step::Keys,
            (Step::Tastes, KeyCode::Enter) => {
                (intro.step, intro.cursor) = (Step::Stations, 0);
                intro.offered.clear();
                self.recommend();
            }
            (Step::Stations, KeyCode::Enter) if rows > 0 => return self.add_offered(),
            (Step::Stations, KeyCode::Left | KeyCode::Backspace) => (intro.step, intro.cursor) = (Step::Tastes, 0),
            (Step::Stations, KeyCode::Char('r')) => intro.swap(),
            (_, KeyCode::Char(' ')) => intro.tick(intro.cursor),
            (_, KeyCode::Up | KeyCode::Char('k')) => intro.cursor = intro.cursor.saturating_sub(across),
            (_, KeyCode::Left | KeyCode::Char('h')) => intro.cursor = intro.cursor.saturating_sub(1),
            (_, KeyCode::Down | KeyCode::Char('j')) => {
                intro.cursor = (intro.cursor + across).min(rows.saturating_sub(1));
            }
            (_, KeyCode::Right | KeyCode::Char('l')) => intro.cursor = (intro.cursor + 1).min(rows.saturating_sub(1)),
            _ => {}
        }
        Vec::new()
    }

    /// Finds the stations to offer, if the introduction waits for them and the station
    /// list is here: on a first start it's still downloading.
    pub(crate) fn recommend(&mut self) {
        let (Some(Popup::Intro(intro)), Some(index)) = (&mut self.popup, &self.index) else { return };
        if intro.step != Step::Stations || !intro.offered.is_empty() {
            return;
        }
        let genres: Vec<&str> =
            TASTES.into_iter().zip(intro.liked).filter(|&(_, on)| on).map(|(name, _)| name).collect();
        let home = self.places.home.as_ref().filter(|_| intro.liked[LOCAL]);
        let mut found = index.recommend(&genres, home.map(|home| home.country_code.as_str()), MOST + SPARE);
        intro.spare = found.split_off(found.len().min(MOST)).into();
        intro.offered = found.into_iter().map(|station| (station, true)).collect();
    }

    /// The ticked stations go to the playlist, which gets the keys, and the last step.
    fn add_offered(&mut self) -> Vec<Command> {
        let Some(Popup::Intro(intro)) = &mut self.popup else { return Vec::new() };
        intro.step = Step::Keys;
        let ticked: Vec<StationRef> =
            intro.offered.drain(..).filter(|(_, on)| *on).map(|(station, _)| station).collect();
        let mut commands = Vec::new();
        for station in ticked {
            commands = self.toggle_favorite(station); // each saves the whole playlist: once is enough
        }
        self.message = None; // the last step says it
        if !commands.is_empty() {
            self.focus_pane(Pane::Box(MINE));
        }
        commands
    }
}

pub fn view(ui: &mut Ui, state: &State, intro: &Intro) {
    let t = ui.t;
    let title = if intro.new {
        format!("Welcome to termamp · {} of 3", intro.step as u8 + 1)
    } else {
        "Welcome to termamp".into()
    };
    match intro.step {
        Step::Tastes => {
            let mut rows: Vec<(bool, Line)> =
                TASTES.into_iter().zip(intro.liked).map(|(name, on)| (on, name.into())).collect();
            let ask = "What do you like? Tick a few, and get stations to begin with.";
            if let Some(home) = &state.places.home {
                rows.push((intro.liked[LOCAL], format!("Stations from {}", home.country).into()));
            }
            let keys = [("↑↓←→", "move"), ("space", "tick"), ("⏎", "next"), ("esc", "skip")];
            let head = vec![WELCOME.fg(t.dim).into(), ask.into()];
            tick_rows(ui, &title, head, rows, (intro.cursor, 2, LOCAL / 2 + 1), &keys);
        }
        Step::Stations => {
            let row = |(station, on): &(StationRef, bool)| {
                let genres = state.index.iter().flat_map(|index| {
                    index.genres().of(station).into_iter().take(3).map(|id| index.genre_name(&GenreRef::Genre(id)))
                });
                let about: Vec<String> = [station.countrycode.trim().to_string()].into_iter().chain(genres).collect();
                let name = station.display_name().to_string();
                (*on, Line::from(vec![name.into(), format!("  {}", about.join(" · ")).fg(t.dim)]))
            };
            let rows: Vec<_> = intro.offered.iter().map(row).collect();
            let waiting =
                |count| format!("{} Getting the station list: {} so far.", spinner(state.clock), thousands(count));
            let head = match &state.index_status {
                _ if !rows.is_empty() => "To begin your playlist with. Untick the ones you don't want.".to_string(),
                IndexStatus::Failed(error) => format!("Couldn't get the station list. {error}"),
                IndexStatus::Downloading(count) => waiting(*count),
                _ => waiting(0),
            };
            let keys = [("space", "tick"), ("r", "others"), ("⏎", "add them"), ("←", "back"), ("esc", "skip")];
            let keys = if rows.is_empty() { &keys[3..] } else { &keys };
            tick_rows(ui, &title, vec![head.into()], rows, (intro.cursor, 1, MOST), keys);
        }
        Step::Keys => {
            let ready = intro.new && !state.library.favorites.is_empty();
            let head = if ready { "Your playlist is ready, at the top. Here's how it works:" } else { WELCOME };
            text_popup(ui, &title, how_it_works(t, head), &[("⏎", "start listening"), ("?", "all the keys")]);
        }
    }
}

/// The last step: the few keys to begin with.
fn how_it_works(t: &Theme, head: &'static str) -> Vec<Line<'static>> {
    // `Keys` in backticks are in the accent colour.
    let marked = |text: &str| {
        let part = |(i, part): (usize, &str)| match i % 2 {
            1 => part.to_string().fg(t.accent).bold(),
            _ => part.to_string().into(),
        };
        Line::from(text.split('`').enumerate().map(part).collect::<Vec<_>>())
    };
    let step = |what: &str, how: &str| {
        let mut line = marked(how);
        line.spans.insert(0, format!("{what:<8}").bold());
        line
    };
    vec![
        Line::default(),
        Line::from(head.fg(t.dim)),
        Line::default(),
        step("Play", "`⏎`, or click a station twice; `space` pauses"),
        step("Volume", "`+` and `-`, or click its line"),
        step("Switch", "`n` and `p` go through the playlist, like a radio's buttons"),
        step("Find", "browse the Library with `↑↓` and `→`, or press `/` to search"),
        step("Add", "`f` on any station, or click its `☆`"),
        step("Remove", "`f` again, or click its `★`; `u` brings it back"),
        step("Order", "`J` and `K` move a station down and up the playlist"),
        step("Songs", "`L` likes the song playing, `o` opens it in Spotify, YouTube…"),
        Line::default(),
        marked("The mouse works too: what lights up can be clicked."),
        marked("`?` shows every key, any time."),
        Line::default(),
    ]
}

/// A step with rows to tick, `across` columns of them and room for `down`; the `cursor`
/// is on one.
fn tick_rows(
    ui: &mut Ui,
    title: &str,
    head: Vec<Line<'static>>,
    rows: Vec<(bool, Line<'static>)>,
    (cursor, across, down): (usize, usize, usize),
    keys: &[(&str, &str)],
) {
    let width = (WIDTH + POPUP_EDGES).min(ui.frame.area().width.saturating_sub(2));
    let room = usize::from(width.saturating_sub(POPUP_EDGES)).max(1);
    let head_rows = head.iter().map(|line| wrapped_rows(line, room)).sum::<usize>() as u16;
    let inner = open(ui, width, head_rows + down as u16 + 6, popup_block(title, ui.t));
    let [_, head_area, _, list, _, keys_row] =
        Layout::vertical([1, head_rows, 1, down as u16, 1, 1].map(Constraint::Length)).areas(inner);
    ui.frame.render_widget(Paragraph::new(head).wrap(Wrap { trim: false }), head_area);
    let column = list.width / across as u16;
    for (i, (on, what)) in rows.into_iter().enumerate() {
        let (x, y) = (list.x + (i % across) as u16 * column, list.y + (i / across) as u16);
        let area = Rect { x, y, width: column, height: 1 }.intersection(list);
        if !area.is_empty() {
            tick_row(ui, area, i, on, i == cursor, what);
        }
    }
    let (hints, spots) = key_hints(keys, room, "", ui.t);
    ui.text(keys_row, hints);
    clickable(&mut ui.hits.overlay_keys, keys_row, spots);
}

/// Every key goes to [`State::on_intro_key`].
pub fn action_for(code: KeyCode) -> Action {
    Action::IntroKey(code)
}

#[cfg(test)]
mod tests {
    use termamp_core::genres::Genres;

    use super::*;

    #[test]
    fn asks_for_genres_the_directory_has() {
        let genres = Genres::builtin();
        for taste in TASTES {
            assert!(genres.list.iter().any(|genre| genre.name == taste), "{taste}");
        }
    }
}
