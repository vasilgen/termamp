//! The help (`?`): every key, in two columns, with the settings as they are now. Every
//! key in it can be clicked, as if pressed.

use std::env::consts::{ARCH, OS};
use std::sync::LazyLock;
use std::time::Instant;

use ratatui::crossterm::event::KeyCode;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::Stylize;
use ratatui::text::Line;
use ratatui::widgets::Paragraph;
use termamp_app::jobs::Job;

use super::{POPUP_EDGES, Popup, open, popup_block};
use crate::action::Action;
use crate::lists::browse::Source;
use crate::pixels::Pixels;
use crate::player::state::Ffmpeg;
use crate::shared::{Ui, clickable, label_keys};
use crate::state::{Command, State, thousands};

/// A line of the help, and the keys in it that can be clicked (`""` for none).
type HelpLine = (Line<'static>, &'static str);

/// Where you can report a problem: a form on GitHub (`.github/ISSUE_TEMPLATE/problem.yml`),
/// with termamp's version and the system filled in.
static REPORT: LazyLock<String> = LazyLock::new(|| {
    let version = env!("CARGO_PKG_VERSION");
    format!("{STAR}/issues/new?template=problem.yml&version={version}&system={OS}+{ARCH}")
});
/// Where you can star termamp.
const STAR: &str = "https://github.com/vasilgen/termamp";
/// Where you can buy its author a coffee: a page of the website (`web/coffee/`) that goes
/// on to a service for tips. The service can change; a program you have can't.
const COFFEE: &str = "https://termamp.com/coffee/";

/// esc, ⏎, q or ? close it, !, * and $ open a page; other keys do nothing while it's open.
pub fn action_for(code: KeyCode) -> Option<Action> {
    match code {
        KeyCode::Esc | KeyCode::Enter | KeyCode::Char('q' | '?') => Some(Action::ClosePopup),
        KeyCode::Char('!') => Some(Action::OpenPage(&REPORT)),
        KeyCode::Char('*') => Some(Action::OpenPage(STAR)),
        KeyCode::Char('$') => Some(Action::OpenPage(COFFEE)),
        _ => None,
    }
}

impl State {
    /// `?`: the help. Opened from the introduction, the introduction is seen.
    pub(crate) fn open_help(&mut self) -> Vec<Command> {
        let commands = self.close_popup();
        self.popup = Some(Popup::Help);
        commands
    }

    /// A click in the help: a key does what it says; anywhere else closes the help. The
    /// keys whose setting it shows keep it open, so you see the setting change.
    pub(crate) fn on_help_click(&mut self, key: Option<KeyCode>, now: Instant) -> Vec<Command> {
        self.popup = None;
        let Some(code) = key else { return Vec::new() };
        if let Some(Action::OpenPage(page)) = action_for(code) {
            return self.open_page(page);
        }
        let commands = self.on_hint(code, now);
        if matches!(code, KeyCode::Char('e' | 'm' | 'w' | 'x' | 't' | 's' | 'b')) {
            self.popup = Some(Popup::Help);
        }
        commands
    }

    /// Opens a page in the browser, and closes the help.
    pub(crate) fn open_page(&mut self, page: &'static str) -> Vec<Command> {
        self.popup = None;
        let short = page.split('?').next().unwrap_or(page);
        self.say(format!("Opening {} in your browser…", short.trim_start_matches("https://").trim_end_matches('/')));
        vec![Command::Run(Job::OpenPage(page))]
    }
}

pub fn view(ui: &mut Ui, state: &State) {
    let t = ui.t;
    let heading = |text: &str| -> HelpLine { (Line::from(text.to_string().fg(t.accent).bold()), "") };
    let key = |key: &'static str, what: String| -> HelpLine {
        (Line::from(vec![format!("{key:<10}").fg(t.accent), what.into()]), key)
    };
    let note = |text: &str| -> HelpLine { (Line::from(text.to_string().fg(t.dim)), "") };
    let blank = || -> HelpLine { (Line::default(), "") };
    let left = vec![
        heading("Play"),
        key("⏎", "play the station".into()),
        key("space", "pause / play".into()),
        key("n  p", "Playlist: next, prev.".into()),
        key("1 – 9", "play that one of yours".into()),
        key("+ −", "volume".into()),
        blank(),
        heading("Playlist and songs"),
        key("f", "add / remove".into()),
        key("J K", "move down / up".into()),
        key("L", "like the song / unlike".into()),
        key("o", "open in Spotify, YouTube…".into()),
        key("u", "undo a removal".into()),
        key("c", "QR code, for your phone".into()),
    ];
    let mouse = vec![
        blank(),
        heading("Mouse"),
        note("click to select, again to play"),
        note("☆ adds to the playlist, ♡ likes"),
        note("‹ in a list's title to go back"),
        note("a tag under the name: its stations"),
        note("click a key, here or at the bottom"),
        note("wheel: scroll, or volume (player)"),
    ];
    let mut right = vec![
        heading("Browse"),
        key("↑↓  j k", "move".into()),
        key("←→  h l", "columns".into()),
        key("a y i d r", "go to a box: its letter".into()),
        key("PgUp PgDn", "a page".into()),
        key("g  G", "top, bottom".into()),
        key("s", format!("sort: {}", state.lists.sort.label(&Source::Library))),
        key("b", format!("best stream only: {}", if state.lists.best_streams { "on" } else { "off" })),
        key("/", "search, #tag by tag".into()),
        key("tab", "from box to box".into()),
        key("esc", "clear the search".into()),
        blank(),
        heading("Look"),
        key("e", format!("equalizer: {}", state.player.eq_style.label())),
        key("m", format!("globe: {}", state.look.map_style.label())),
        key("t", format!("theme: {}", t.name)),
        key("w", format!("weather: {}", state.units().label())),
        key("x", format!("motion: {}", if state.look.still { "off" } else { "on" })),
        key("q", "quit".into()),
    ];
    // In its own window; a terminal has its own. The window sees to it, so not a button.
    if matches!(state.pixels, Some(Pixels::Window { .. })) {
        let keys = if cfg!(target_os = "macos") { "cmd + −" } else { "ctrl + −" };
        right.insert(right.len() - 1, (key(keys, "text size, 0: default".into()).0, ""));
    }
    let support = [
        blank(),
        heading("Help termamp"),
        key("!", "report a problem".into()),
        key("*", "star it on GitHub".into()),
        key("$", "buy me a coffee".into()),
    ];
    let count =
        state.station_count().map_or_else(|| "Stations".into(), |count| format!("{} stations", thousands(count)));
    let ffmpeg = match &state.player.ffmpeg {
        Ffmpeg::Ready => "ffmpeg ✓".fg(t.dim),
        Ffmpeg::Downloading(percent) => format!("ffmpeg ↓ {percent}% (downloading)").fg(t.dim),
        Ffmpeg::Missing(_) => "ffmpeg ✗ (some stations won't play)".fg(t.warn),
    };
    let source = format!("{count} from radio-browser.info");
    let screen = ui.frame.area();
    let column_width = 36;
    let narrow = screen.width < column_width * 2 + POPUP_EDGES + 2; // with a column free at each side
    // One line in two columns; in one, two lines, so it isn't cut off.
    let mut footer = if narrow {
        vec![Line::from(ffmpeg), Line::from(format!("{count}: radio-browser.info").fg(t.dim))]
    } else {
        vec![Line::from(vec![ffmpeg, format!(" · {source}").fg(t.dim)])]
    };
    if state.config.weather {
        let credits: &[&str] = if narrow {
            &["Weather: open-meteo.com (CC BY 4.0)", "Towns: © OpenStreetMap contributors"]
        } else {
            &["Weather: open-meteo.com (CC BY 4.0), towns: © OpenStreetMap contributors"]
        };
        footer.extend(credits.iter().map(|&credit| Line::from(credit.fg(t.dim))));
    }
    footer.push(Line::from(vec!["esc".fg(t.accent), " close".fg(t.dim)]));
    // Too narrow for two columns: one. When it's too short as well, "Help termamp" makes
    // way, then the mouse notes, then the credits.
    if narrow {
        let room = usize::from(screen.height.saturating_sub(2));
        let with_mouse = left.len() + mouse.len() + 1 + right.len() + 1 + footer.len();
        let mut lines = left;
        if with_mouse + support.len() <= room {
            right.extend(support);
        }
        if with_mouse <= room {
            lines.extend(mouse);
        }
        if lines.len() + 1 + right.len() + 1 + footer.len() > room {
            footer.drain(..footer.len() - 1); // "esc close" stays
        }
        lines.push(blank());
        lines.extend(right);
        lines.push(blank());
        lines.extend(footer.into_iter().map(|line| (line, "")));
        let inner = open(ui, column_width + POPUP_EDGES, lines.len() as u16 + 2, popup_block("termamp · keys", t));
        column(ui, inner, lines);
        return;
    }
    let left: Vec<HelpLine> = left.into_iter().chain(mouse).collect();
    right.extend(support);
    let height = left.len().max(right.len()) as u16 + 1 + footer.len() as u16 + 2;
    let inner = open(ui, column_width * 2 + POPUP_EDGES, height, popup_block("termamp · keys", t));
    let [columns, _, footer_area] =
        Layout::vertical([Constraint::Fill(1), Constraint::Length(1), Constraint::Length(footer.len() as u16)])
            .areas(inner);
    let [left_area, _, right_area] =
        Layout::horizontal([Constraint::Length(column_width), Constraint::Length(2), Constraint::Fill(1)])
            .areas(columns);
    column(ui, left_area, left);
    column(ui, right_area, right);
    ui.text(footer_area, footer);
}

/// A column of the help, its keys clickable: each key, and the whole line for the first.
fn column(ui: &mut Ui, area: Rect, lines: Vec<HelpLine>) {
    for (i, (_, label)) in lines.iter().enumerate() {
        let row = Rect { y: area.y + i as u16, height: 1, ..area }.intersection(area);
        let spots = label_keys(label);
        if row.is_empty() || spots.is_empty() {
            continue;
        }
        let first = spots[0].2;
        clickable(&mut ui.hits.overlay_keys, row, spots);
        clickable(&mut ui.hits.overlay_keys, row, vec![(0, row.width, first)]);
    }
    ui.frame.render_widget(Paragraph::new(lines.into_iter().map(|(line, _)| line).collect::<Vec<_>>()), area);
}
