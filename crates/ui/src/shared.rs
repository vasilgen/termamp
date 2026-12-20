//! What drawing components share: the screen, the theme and clickable areas, and
//! helpers for text that has to fit.

use std::time::Duration;

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::Stylize;
use ratatui::text::{Line, Span, Text};
use ratatui::widgets::Paragraph;
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

use crate::action::Action;
use crate::state::Hits;
use crate::theme::Theme;

/// Song titles too long for their row scroll by, after a pause.
pub const MARQUEE_SPEED: f64 = 5.0;
pub const MARQUEE_PAUSE: Duration = Duration::from_millis(1500);
pub const MARQUEE_GAP: &str = "     ";

/// What every component gets: the screen to draw on, the theme, and the list of what
/// can be clicked.
pub struct Ui<'a, 'f> {
    pub frame: &'a mut Frame<'f>,
    pub hits: &'a mut Hits,
    pub t: &'a Theme,
}

impl<'a, 'f> Ui<'a, 'f> {
    pub fn new(frame: &'a mut Frame<'f>, hits: &'a mut Hits, t: &'a Theme) -> Self {
        Self { frame, hits, t }
    }

    /// Text in `area`: a line, or lines.
    pub fn text<'t>(&mut self, area: Rect, text: impl Into<Text<'t>>) {
        self.frame.render_widget(Paragraph::new(text), area);
    }

    /// A text button, and the action a click sends.
    pub fn button(&mut self, area: Rect, label: &str, action: Action) {
        if area.is_empty() {
            return;
        }
        self.text(area, label.fg(self.t.text));
        self.hits.buttons.push((area, action));
    }

    /// The main button: its label on a block of colour, between two coloured ends.
    pub fn primary_button(&mut self, area: Rect, label: &str, action: Action) {
        if area.width < 2 || area.height == 0 {
            return;
        }
        let label = label.fg(self.t.on_accent).bg(self.t.accent).bold();
        self.text(area, Line::from(vec!["▐".fg(self.t.accent), label, "▌".fg(self.t.accent)]));
        // The pointer lights up the label, not the ends.
        self.hits.buttons.push((Rect { x: area.x + 1, width: area.width - 2, ..area }, action));
    }
}

/// Room inside the player's box on its right (see `ui::sides`): more in a wider box.
pub fn panel_padding(width: u16) -> u16 {
    match width {
        100.. => 5,
        70.. => 4,
        _ => 3,
    }
}

/// Cuts a line to `width` columns, ending in "…" if anything was cut.
pub fn truncate(line: Line<'static>, width: usize) -> Line<'static> {
    if line.width() <= width {
        return line;
    }
    let budget = width.saturating_sub(1);
    let mut used = 0;
    let mut spans = Vec::new();
    for span in line.spans {
        let span_width = span.width();
        if used + span_width <= budget {
            used += span_width;
            spans.push(span);
            continue;
        }
        let mut text = String::new();
        for ch in span.content.chars() {
            let ch_width = ch.width().unwrap_or(0);
            if used + ch_width > budget {
                break;
            }
            used += ch_width;
            text.push(ch);
        }
        spans.push(Span::styled(text, span.style));
        spans.push(Span::styled("…", span.style));
        break;
    }
    Line::from(spans)
}

/// The part of `text` to show in `width` columns: all of it if it fits, otherwise a
/// window that scrolls along `elapsed` after the title appeared, round and round.
pub fn marquee(text: &str, width: usize, elapsed: Duration) -> (String, usize) {
    if text.width() <= width {
        return (text.to_string(), 0);
    }
    let chars: Vec<char> = text.chars().chain(MARQUEE_GAP.chars()).collect();
    let moved = elapsed.saturating_sub(MARQUEE_PAUSE).as_secs_f64() * MARQUEE_SPEED;
    let start = moved as usize % chars.len();
    let mut out = String::new();
    let mut used = 0;
    for &ch in chars.iter().cycle().skip(start) {
        let ch_width = ch.width().unwrap_or(0);
        if used + ch_width > width {
            break;
        }
        used += ch_width;
        out.push(ch);
    }
    (out, start)
}
