//! The introduction, on the first start, in four steps: what you like, local radio if you
//! want some, stations for them to begin the playlist with, and how to use the app. With a
//! playlist already, only the last one, unless you start over (see [`State::start_over`]).
//! Closing it is remembered (see [`State::close_popup`]).

use std::time::Instant;

use ratatui::crossterm::event::{KeyCode, MouseEventKind};
use ratatui::layout::{Constraint, Layout, Position, Rect};
use ratatui::style::Stylize;
use ratatui::text::Line;
use ratatui::widgets::{Paragraph, TableState, Wrap};
use termamp_app::places::Places;
use termamp_core::index::{GenreRef, StationRef, Suggestion};
use termamp_core::weather::Place;

use super::{POPUP_EDGES, Popup, open, popup_block, text_popup, tick_row};
use crate::action::Action;
use crate::shared::{Ui, clickable, draw_scroll_thumb, key_hints, spinner, window, wrapped_rows};
use crate::state::{Command, IndexStatus, MINE, PAGE, Pane, State, thousands};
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
/// The most stations it adds, and how many more there are to swap them for.
const MOST: usize = 10;
const SPARE: usize = 90;
/// The width inside the steps with rows: the longest line over them fits.
const WIDTH: u16 = 64;
/// Their rows, in every step, so the popup keeps its size and its keys their place.
const ROWS: u16 = MOST as u16;
/// Narrower than this, the genres are in one column, not two.
const TWO_COLUMNS: usize = 50;
const WELCOME: &str = "Radio stations from all over the world, free.";
/// Instead of it, when you start over with a playlist.
const RESET: &str = "Settings reset. Your playlist and songs are still here.";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Tastes,
    Local,
    /// Another country, picked from all of them: a part of [`Step::Local`].
    Country,
    Stations,
    Keys,
}

/// An answer to "Local radio too?".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Local {
    /// Near your city first, then the rest of your country.
    Near,
    Anywhere,
    Elsewhere,
    None,
}

#[derive(Debug)]
pub struct Intro {
    pub step: Step,
    /// The playlist was empty, or you start over: all the steps, not only the last.
    new: bool,
    /// The row with the cursor, and how many rows are scrolled out of sight.
    pub cursor: usize,
    pub offset: usize,
    /// One for each of [`TASTES`].
    liked: [bool; TASTES.len()],
    /// Local radio: from which country (its code), and whether near your city first.
    local: Option<(String, bool)>,
    /// What's typed to find a country.
    typed: String,
    /// The stations to tick, and the ones to swap them for.
    offered: Vec<(Suggestion, bool)>,
    spare: Vec<Suggestion>,
}

impl Intro {
    pub fn new(new: bool) -> Self {
        Self {
            step: if new { Step::Tastes } else { Step::Keys },
            new,
            cursor: 0,
            offset: 0,
            liked: Default::default(),
            local: None,
            typed: String::new(),
            offered: Vec::new(),
            spare: Vec::new(),
        }
    }

    fn go(&mut self, step: Step) {
        (self.step, self.cursor, self.offset) = (step, 0, 0);
        self.typed.clear();
    }

    /// `s`: another station in place of the one on `row`, ticked: for the same wish while
    /// there are any (a local one for a local one). The old one doesn't come back.
    fn swap(&mut self, row: usize) {
        let Some(old) = self.offered.get_mut(row) else { return };
        let same = self.spare.iter().position(|spare| spare.wish == old.0.wish);
        if !self.spare.is_empty() {
            *old = (self.spare.remove(same.unwrap_or(0)), true);
        }
    }

    /// `r`: others in place of the unticked ones, or of all if all are ticked.
    fn swap_unticked(&mut self) {
        let all = self.offered.iter().all(|(_, on)| *on);
        for row in 0..self.offered.len() {
            if all || !self.offered[row].1 {
                self.swap(row);
            }
        }
    }
}

/// Where you are, if it's known: the network may be slow or off, the time zone may name no
/// city, or `weather = false` says not to ask.
fn home(places: &Places) -> Option<&Place> {
    places.home.as_ref().filter(|home| !home.country_code.is_empty())
}

/// The answers about local radio, and what they say. Your city comes from your computer's
/// time zone, so it may be wrong (all of Germany has Berlin's): the whole country and
/// the others are there too.
fn answers(home: Option<&Place>) -> Vec<(Local, String)> {
    let mut answers = Vec::new();
    if let Some(home) = home {
        answers.push((Local::Near, format!("Near {}, {}", home.name, home.country)));
        answers.push((Local::Anywhere, "Anywhere in the country".into()));
    }
    let elsewhere = if home.is_some() { "In another country…" } else { "Choose your country…" };
    answers.push((Local::Elsewhere, elsewhere.into()));
    answers.push((Local::None, "No local radio, thanks".into()));
    answers
}

impl State {
    /// A key in the introduction. In the last step any key closes it; before, `esc` skips:
    /// local radio only, or else the rest up to that step.
    pub(crate) fn on_intro_key(&mut self, code: KeyCode) -> Vec<Command> {
        let Some(Popup::Intro(intro)) = &mut self.popup else { return Vec::new() };
        let rows = match intro.step {
            Step::Tastes => TASTES.len(),
            Step::Local => answers(home(&self.places)).len(),
            Step::Country => self.index.as_ref().map_or(0, |index| index.find_countries(&intro.typed).len()),
            Step::Stations => intro.offered.len(),
            Step::Keys => 0,
        };
        match (intro.step, code) {
            (Step::Keys, KeyCode::Char('?')) => return self.open_help(),
            (Step::Keys, KeyCode::Enter) if intro.new && !self.library.favorites.is_empty() => {
                let mut commands = self.close_popup();
                commands.extend(self.play_favorite(0));
                return commands;
            }
            (Step::Keys, _) => return self.close_popup(),
            // Letters look for a country: first, as they'd be other keys below.
            (Step::Country, KeyCode::Char(ch)) => {
                intro.typed.push(ch);
                (intro.cursor, intro.offset) = (0, 0);
            }
            (Step::Country, KeyCode::Backspace) if !intro.typed.is_empty() => {
                intro.typed.pop();
                (intro.cursor, intro.offset) = (0, 0);
            }
            (Step::Country, KeyCode::Esc) => intro.go(Step::Local),
            (Step::Local, KeyCode::Esc | KeyCode::Char('q')) => self.pick_in_intro(rows - 1), // the last answer: none
            (_, KeyCode::Esc | KeyCode::Char('q')) => intro.go(Step::Keys),
            (Step::Tastes, KeyCode::Enter) => intro.go(Step::Local),
            (Step::Stations, KeyCode::Enter) if rows > 0 => return self.add_offered(),
            (Step::Stations, KeyCode::Char('s')) => intro.swap(intro.cursor),
            (Step::Stations, KeyCode::Char('r')) => intro.swap_unticked(),
            (Step::Local, KeyCode::Left | KeyCode::Backspace) => intro.go(Step::Tastes),
            (Step::Country | Step::Stations, KeyCode::Left | KeyCode::Backspace) => intro.go(Step::Local),
            (Step::Local | Step::Country, KeyCode::Enter) | (_, KeyCode::Char(' ')) => {
                let row = intro.cursor;
                self.pick_in_intro(row);
            }
            _ => {
                // The genres are in columns: as many as were drawn on a row.
                let picks = &self.hits.picks;
                let across = match intro.step {
                    Step::Tastes => picks.iter().filter(|(area, _)| area.y == picks[0].0.y).count().max(1),
                    _ => 1,
                };
                let to = match code {
                    KeyCode::Up | KeyCode::Char('k') => intro.cursor.checked_sub(across),
                    KeyCode::Left | KeyCode::Char('h') => intro.cursor.checked_sub(1),
                    KeyCode::Down | KeyCode::Char('j') => Some(intro.cursor + across),
                    KeyCode::Right | KeyCode::Char('l') => Some(intro.cursor + 1),
                    KeyCode::PageUp => Some(intro.cursor.saturating_sub(PAGE)),
                    KeyCode::PageDown => Some((intro.cursor + PAGE).min(rows.saturating_sub(1))),
                    _ => None,
                };
                intro.cursor = to.filter(|&row| row < rows).unwrap_or(intro.cursor);
            }
        }
        Vec::new()
    }

    /// The mouse, until the last step: a click on a row ticks it or takes it for an answer,
    /// on a `key` does what the key does; the wheel moves the cursor.
    pub(crate) fn on_intro_mouse(
        &mut self,
        kind: MouseEventKind,
        at: Position,
        key: Option<KeyCode>,
        now: Instant,
    ) -> Vec<Command> {
        let row = self.hits.picks.iter().find(|(area, _)| area.contains(at)).map(|&(_, row)| row);
        match (kind, row, key) {
            (MouseEventKind::ScrollDown, ..) => self.on_hint(KeyCode::Down, now),
            (MouseEventKind::ScrollUp, ..) => self.on_hint(KeyCode::Up, now),
            (MouseEventKind::Down(_), Some(row), _) => self.update(Action::PickInIntro(row)),
            (MouseEventKind::Down(_), None, Some(code)) => self.on_hint(code, now),
            _ => Vec::new(),
        }
    }

    /// Space, ⏎ or a click on a row: ticks it or unticks it, or takes it for an answer.
    pub(crate) fn pick_in_intro(&mut self, row: usize) {
        let Some(Popup::Intro(intro)) = &mut self.popup else { return };
        intro.cursor = row;
        let home = home(&self.places);
        let from_home = |near| home.map(|home| (home.country_code.clone(), near));
        let local = match intro.step {
            Step::Tastes => return intro.liked.iter_mut().skip(row).take(1).for_each(|on| *on = !*on),
            Step::Stations => return intro.offered.iter_mut().skip(row).take(1).for_each(|(_, on)| *on = !*on),
            Step::Keys => return,
            Step::Local => match answers(home).get(row) {
                Some((Local::Near, _)) => from_home(true),
                Some((Local::Anywhere, _)) => from_home(false),
                Some((Local::Elsewhere, _)) => return intro.go(Step::Country),
                Some((Local::None, _)) => None,
                None => return,
            },
            Step::Country => {
                let found = self.index.iter().flat_map(|index| index.find_countries(&intro.typed)).nth(row);
                let Some(country) = found else { return };
                Some((country.code.clone(), false))
            }
        };
        intro.local = local;
        intro.offered.clear();
        intro.go(Step::Stations);
        self.recommend();
    }

    /// Your city was found, or not. If it was, its answers come first, over the others: the
    /// cursor stays on the one it was moved to.
    pub(crate) fn intro_located(&mut self) {
        let Some(Popup::Intro(intro)) = &mut self.popup else { return };
        if intro.step == Step::Local && intro.cursor > 0 {
            intro.cursor += answers(home(&self.places)).len() - answers(None).len();
        }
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
        let (country, near) = intro.local.as_ref().map_or((None, false), |(code, near)| (Some(code.as_str()), *near));
        let city = home(&self.places).filter(|_| near);
        let mut found = index.recommend(&genres, country, city, MOST + SPARE);
        found.retain(|found| !self.library.is_favorite(&found.station.stationuuid));
        intro.spare = found.split_off(found.len().min(MOST));
        intro.offered = found.into_iter().map(|suggestion| (suggestion, true)).collect();
    }

    /// The ticked stations go to the playlist, which gets the keys, and the last step.
    fn add_offered(&mut self) -> Vec<Command> {
        let Some(Popup::Intro(intro)) = &mut self.popup else { return Vec::new() };
        intro.go(Step::Keys);
        let ticked: Vec<StationRef> =
            intro.offered.drain(..).filter(|(_, on)| *on).map(|(suggestion, _)| suggestion.station).collect();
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
    let number = match intro.step {
        Step::Tastes => 1,
        Step::Local | Step::Country => 2,
        Step::Stations => 3,
        Step::Keys => 4,
    };
    let title = if intro.new { format!("Welcome to termamp · {number} of 4") } else { "Welcome to termamp".into() };
    // For the steps that need the station list, until it's here.
    let waiting = || match &state.index_status {
        IndexStatus::Failed(error) => format!("Couldn't get the station list. {error}"),
        status => {
            let count = if let IndexStatus::Downloading(count) = status { *count } else { 0 };
            format!("{} Getting the station list: {} so far.", spinner(state.clock), thousands(count))
        }
    };
    match intro.step {
        Step::Tastes => {
            let rows = TASTES.into_iter().zip(intro.liked).map(|(name, on)| (Some(on), name.into())).collect();
            let welcome = if state.library.favorites.is_empty() { WELCOME } else { RESET };
            let ask = "What do you like? Tick a few, and get stations to begin with.";
            let keys = [("space", "tick"), ("⏎", "next"), ("esc", "skip"), ("↑↓←→", "move")];
            step(ui, &title, [welcome.fg(t.dim).into(), ask.into()], rows, intro, &keys);
        }
        Step::Local => {
            let rows = answers(home(&state.places)).into_iter().map(|(_, answer)| (None, answer.into())).collect();
            let why = "If you like, some of your stations can be from where you live.";
            let keys = [("⏎", "choose"), ("esc", "no, thanks"), ("←", "back"), ("↑↓", "move")];
            step(ui, &title, ["Local radio too?".into(), why.fg(t.dim).into()], rows, intro, &keys);
        }
        Step::Country => {
            let countries = state.index.as_ref().map(|index| index.find_countries(&intro.typed));
            let note = match &countries {
                None => waiting(),
                Some(found) if found.is_empty() => "No country is called that.".into(),
                Some(_) => "Type a part of its name.".into(),
            };
            let rows = countries.into_iter().flatten().map(|country| (None, country.name.clone().into())).collect();
            let ask = Line::from(vec!["Which country?  ".into(), intro.typed.clone().bold(), "▏".fg(t.accent)]);
            let keys = [("⏎", "choose"), ("esc", "back"), ("↑↓", "move")];
            step(ui, &title, [ask, note.fg(t.dim).into()], rows, intro, &keys);
        }
        Step::Stations => {
            let row = |(Suggestion { station, .. }, on): &(Suggestion, bool)| {
                let genres = state.index.iter().flat_map(|index| {
                    index.genres().of(station).into_iter().take(3).map(|id| index.genre_name(&GenreRef::Genre(id)))
                });
                let about: Vec<String> = [station.countrycode.trim().to_string()].into_iter().chain(genres).collect();
                let name = station.display_name().to_string();
                (Some(*on), Line::from(vec![name.into(), format!("  {}", about.join(" · ")).fg(t.dim)]))
            };
            let rows: Vec<_> = intro.offered.iter().map(row).collect();
            let (head, note) = if rows.is_empty() {
                (waiting(), "")
            } else {
                let head = "For your playlist. Untick the ones you don't want.";
                (head.to_string(), "Press s to swap the one under the cursor for another like it.")
            };
            let keys =
                [("space", "tick"), ("⏎", "add them"), ("s", "swap"), ("r", "others"), ("←", "back"), ("esc", "skip")];
            let keys = if rows.is_empty() { &keys[4..] } else { &keys };
            step(ui, &title, [head.into(), note.fg(t.dim).into()], rows, intro, keys);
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

/// A step with rows to tick or to choose from (see [`tick_row`]), under two lines of text:
/// one column of them, or two for the genres where they fit. In a short window the blank
/// rows go first, and the rows scroll.
fn step(
    ui: &mut Ui,
    title: &str,
    head: [Line<'static>; 2],
    rows: Vec<(Option<bool>, Line<'static>)>,
    intro: &Intro,
    keys: &[(&str, &str)],
) {
    let width = (WIDTH + POPUP_EDGES).min(ui.frame.area().width.saturating_sub(2));
    let room = usize::from(width.saturating_sub(POPUP_EDGES)).max(1);
    let head_rows = head.iter().map(|line| wrapped_rows(line, room)).sum::<usize>() as u16;
    let inner = open(ui, width, head_rows + ROWS + 6, popup_block(title, ui.t));
    let gap = u16::from(inner.height >= head_rows + ROWS + 4);
    let head_rows = head_rows.min(inner.height.saturating_sub(4)); // three rows and the keys
    let [_, head_area, _, list, _, keys_row] = Layout::vertical([
        Constraint::Length(gap),
        Constraint::Length(head_rows),
        Constraint::Length(gap),
        Constraint::Fill(1),
        Constraint::Length(gap),
        Constraint::Length(1),
    ])
    .areas(inner);
    ui.frame.render_widget(Paragraph::new(head.to_vec()).wrap(Wrap { trim: false }), head_area);
    let across = if intro.step == Step::Tastes && room >= TWO_COLUMNS { 2 } else { 1 };
    let down = rows.len().div_ceil(across);
    let mut table = TableState::default().with_offset(intro.offset).with_selected(intro.cursor / across);
    let shown = if list.is_empty() { 0..0 } else { window(&mut table, down, usize::from(list.height)) };
    ui.hits.intro_scrolled = Some(shown.start);
    let column = list.width / across as u16;
    for (i, (ticked, what)) in rows.into_iter().enumerate().filter(|(i, _)| shown.contains(&(i / across))) {
        let (x, y) = (list.x + (i % across) as u16 * column, list.y + (i / across - shown.start) as u16);
        tick_row(ui, Rect { x, y, width: column, height: 1 }, i, ticked, i == intro.cursor, what);
    }
    draw_scroll_thumb(ui.frame, list, shown.start, down, true, ui.t);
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
