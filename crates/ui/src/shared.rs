//! What drawing components share: the screen, the theme and clickable areas.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::Stylize;
use ratatui::text::Line;
use ratatui::widgets::Paragraph;

use crate::action::Action;
use crate::state::Hits;
use crate::theme::Theme;

pub struct Ui<'a, 'f> {
    frame: &'a mut Frame<'f>,
    hits: &'a mut Hits,
    t: &'a Theme,
}

impl<'a, 'f> Ui<'a, 'f> {
    pub fn new(frame: &'a mut Frame<'f>, hits: &'a mut Hits, t: &'a Theme) -> Self {
        Self { frame, hits, t }
    }

    /// A text button, and the action a click sends.
    pub fn button(&mut self, area: Rect, label: &str, action: Action) {
        if area.is_empty() {
            return;
        }
        self.frame.render_widget(Paragraph::new(Line::from(label.fg(self.t.text))), area);
        self.hits.buttons.push((area, action));
    }

    /// The main button: its label on a block of colour, between two coloured ends.
    pub fn primary_button(&mut self, area: Rect, label: &str, action: Action) {
        if area.width < 2 || area.height == 0 {
            return;
        }
        let label = label.fg(self.t.on_accent).bg(self.t.accent).bold();
        let line = Line::from(vec!["▐".fg(self.t.accent), label, "▌".fg(self.t.accent)]);
        self.frame.render_widget(Paragraph::new(line), area);
        // The pointer lights up the label, not the ends.
        self.hits.buttons.push((Rect { x: area.x + 1, width: area.width - 2, ..area }, action));
    }
}
