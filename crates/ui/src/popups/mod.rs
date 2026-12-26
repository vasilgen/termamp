//! The popups over the screen: the introduction on the first start, the help, the menu
//! that looks a song up, the QR picker that takes stations to your phone, and ffmpeg's.
//! One at a time; under it the rest is drawn faded (see [`Theme::faded`]). Each has its
//! file: what opens it, its keys and what they do, and its drawing. Here is what they
//! share: [`Popup`], the mouse while one is open, and the frame.

pub(crate) mod ffmpeg;
pub(crate) mod help;
pub(crate) mod intro;
pub(crate) mod qr;
pub(crate) mod song_menu;

use std::time::Instant;

use ratatui::crossterm::event::{KeyCode, MouseEventKind};
use ratatui::layout::{Constraint, Layout, Margin, Position, Rect};
use ratatui::style::{Style, Stylize};
use ratatui::text::Line;
use ratatui::widgets::{Block, BorderType, Clear, Padding, Paragraph, Wrap};

use crate::action::Action;
use crate::shared::{Ui, clickable, key_hints, truncate, wrapped_rows};
use crate::state::{Command, State};
use crate::theme::Theme;
use ffmpeg::FfmpegPopup;
use intro::{Intro, Step};
use qr::Picker;

/// Room inside a popup's frame, left and right.
const POPUP_PADDING: u16 = 2;
/// A popup's borders and padding, both sides.
const POPUP_EDGES: u16 = 2 + 2 * POPUP_PADDING;

/// The one popup open. A new one replaces the old one; none waits underneath.
pub enum Popup {
    Intro(Intro),
    Help,
    SongMenu(String),
    Qr(Picker),
    Ffmpeg(FfmpegPopup),
}

impl Popup {
    /// What a key does while the popup is open. None for the keys it ignores: they do
    /// nothing while it's open.
    pub fn action_for(&self, code: KeyCode) -> Option<Action> {
        match self {
            Self::Intro(_) => Some(intro::action_for(code)),
            Self::Help => help::action_for(code),
            Self::SongMenu(_) => song_menu::action_for(code),
            Self::Qr(_) => Some(qr::action_for(code)),
            Self::Ffmpeg(_) => ffmpeg::action_for(code),
        }
    }
}

impl State {
    /// Whether a popup is open: keys and clicks go to it, and the rest is faded.
    pub fn modal(&self) -> bool {
        self.popup.is_some()
    }

    /// Closes the popup. Closing the introduction is remembered, so it doesn't open again.
    pub(crate) fn close_popup(&mut self) -> Vec<Command> {
        let seen = matches!(self.popup, Some(Popup::Intro(_)));
        self.popup = None;
        if seen { vec![Command::SaveSettings] } else { Vec::new() }
    }

    /// The mouse while a popup is open: a click on one of its keys does what the key does.
    pub(crate) fn on_popup_mouse(&mut self, kind: MouseEventKind, at: Position, now: Instant) -> Vec<Command> {
        let key = self.hits.overlay_keys.iter().find(|(area, _)| area.contains(at)).map(|&(_, code)| code);
        // Rows to tick: the QR picker's, and the introduction's until its last step.
        if matches!(&self.popup, Some(Popup::Qr(_)))
            || matches!(&self.popup, Some(Popup::Intro(intro)) if intro.step != Step::Keys)
        {
            return self.on_picker_mouse(kind, at, key, now);
        }
        if !matches!(kind, MouseEventKind::Down(_)) {
            return Vec::new();
        }
        match &self.popup {
            Some(Popup::Ffmpeg(_)) => key.map(|code| self.on_hint(code, now)).unwrap_or_default(),
            // A click anywhere closes it, as a key does; its `?` opens the help.
            Some(Popup::Intro(_)) => self.on_hint(key.unwrap_or(KeyCode::Esc), now),
            // A service does what it says; anywhere else closes the menu.
            Some(Popup::SongMenu(_)) => match key {
                Some(code) => self.on_hint(code, now),
                None => self.close_popup(),
            },
            Some(Popup::Help) => self.on_help_click(key, now),
            Some(Popup::Qr(_)) | None => Vec::new(),
        }
    }
}

/// The popup that's open, over the rest.
pub fn popup(ui: &mut Ui, state: &State) {
    let Some(popup) = &state.popup else { return };
    match popup {
        Popup::Intro(intro) => intro::view(ui, state, intro),
        Popup::Help => help::view(ui, state),
        Popup::SongMenu(title) => song_menu::view(ui, title),
        Popup::Qr(picker) => {
            let message = state.message.as_ref().map(|(text, _)| text.as_str());
            ui.hits.picker = Some(qr::view(ui, picker, &state.library.favorites, message));
        }
        Popup::Ffmpeg(popup) => ffmpeg::view(ui, popup, &state.player.ffmpeg),
    }
}

/// A popup's frame, with its `title`, in the accent colour.
fn popup_block(title: &str, t: &Theme) -> Block<'static> {
    let mut block = Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(Style::new().fg(t.accent))
        .padding(Padding::horizontal(POPUP_PADDING))
        .title(Line::from(format!(" {title} ").fg(t.accent).bold()));
    if let Some(panel) = t.panel {
        block = block.style(Style::new().bg(panel).fg(t.text));
    }
    block
}

/// A popup of text with its keys on the last row, where they can be clicked. As wide as
/// the longest line, if the window is; on a narrow one long lines wrap.
fn text_popup(ui: &mut Ui, title: &str, lines: Vec<Line>, keys: &[(&str, &str)]) {
    let t = ui.t;
    let screen = ui.frame.area();
    let (hints, spots) = key_hints(keys, usize::MAX, "", t);
    let longest = lines.iter().chain([&hints]).map(Line::width).max().unwrap_or(0) as u16;
    let width = (longest + POPUP_EDGES).max(40).min(screen.width.saturating_sub(2));
    let inner_width = usize::from(width.saturating_sub(POPUP_EDGES)).max(1);
    let text_height = lines.iter().map(|line| wrapped_rows(line, inner_width)).sum::<usize>() as u16;
    let inner = open(ui, width, text_height + 1 + 2, popup_block(title, t));
    let [text, keys_row] = Layout::vertical([Constraint::Fill(1), Constraint::Length(1)]).areas(inner);
    ui.frame.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), text);
    ui.text(keys_row, hints);
    clickable(&mut ui.hits.overlay_keys, keys_row, spots);
}

/// Clears room for a popup, `width` by `height` in the middle of the screen, a column clear
/// of its sides, and draws its frame there. Returns the room inside it.
fn open(ui: &mut Ui, width: u16, height: u16, block: Block<'static>) -> Rect {
    let screen = ui.frame.area().inner(Margin::new(1, 0));
    let area = screen.centered(Constraint::Length(width), Constraint::Length(height));
    ui.frame.render_widget(Clear, area);
    let inner = block.inner(area);
    ui.frame.render_widget(block, area);
    inner
}

/// A row to tick, number `row`: the cursor's bar, whether it's `ticked` (None for a row to
/// choose, not to tick) and `what` it is, cut to fit. A click ticks or chooses it.
fn tick_row(ui: &mut Ui, area: Rect, row: usize, ticked: Option<bool>, cursor: bool, what: Line<'static>) {
    let t = ui.t;
    let mut line = Line::from(vec![if cursor { "▌".fg(t.accent) } else { " ".into() }, " ".into()]);
    line.spans.extend(ticked.map(|on| if on { "✓ ".fg(t.accent).bold() } else { "· ".fg(t.dim) }));
    line.spans.extend(what.spans);
    let style = if cursor { Style::new().bg(t.selection) } else { Style::new() };
    // The last two columns are the scroll bar's, and room before it.
    let line = truncate(line, usize::from(area.width.saturating_sub(2)));
    ui.frame.render_widget(Paragraph::new(line).style(style), area);
    ui.hits.picks.push((area, row));
}
