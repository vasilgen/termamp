//! The search box.

use std::time::Instant;

use ratatui::crossterm::event::KeyCode;
use ratatui::layout::Rect;
use ratatui::style::Stylize;
use ratatui::text::Line;
use unicode_truncate::UnicodeTruncateStr;
use unicode_width::UnicodeWidthStr;

use super::state::Search;
use crate::shared::{INDENT, LIST_PADDING, Ui, clickable, framed, sides, spinner, split_row};
use crate::state::found;

/// The search, in a box like the lists' (its line lights up while you type); in a short
/// window, a line without one. On the right, how many it found, or a spinner while it
/// searches online.
pub fn search_box(ui: &mut Ui, area: Rect, search: &Search, clock: Instant) {
    let t = ui.t;
    ui.hits.search = area;
    let area = if area.height >= 3 {
        let block = framed(search.active, t).padding(sides(LIST_PADDING));
        let inner = block.inner(area);
        ui.frame.render_widget(block, area);
        inner
    } else {
        let indent = (INDENT.len() as u16).min(area.width);
        Rect { x: area.x + indent, width: area.width - indent, ..area }
    };
    let right = match &search.results {
        Some(_) if search.loading => Line::from(vec![spinner(clock).fg(t.accent), " searching".fg(t.dim)]),
        Some(results) => Line::from(format!("{} found", found(results.len())).fg(t.dim)),
        None => Line::default(),
    };
    let left = if search.active {
        // The end of one too long for the box, where you type.
        let room = usize::from(area.width).saturating_sub(right.width() + 6);
        let typed = search.text.unicode_truncate_start(room).0.to_string();
        Line::from(vec!["/ ".fg(t.accent).bold(), typed.into(), "▏".fg(t.accent)])
    } else if search.text.is_empty() {
        let mut hint =
            vec!["/".fg(t.accent), " search stations   ".fg(t.dim), "#tag".fg(t.accent), " for tags".fg(t.dim)];
        if Line::from(hint.clone()).width() + 3 > usize::from(area.width) {
            hint.pop(); // whole or not at all; `split_row` keeps three columns
        }
        Line::from(hint)
    } else {
        let x = (2 + search.text.width() + 3) as u16;
        clickable(&mut ui.hits.keys, area, vec![(x, 10, KeyCode::Esc)]);
        Line::from(vec!["/ ".fg(t.dim), search.text.clone().into(), "   esc clears".fg(t.dim)])
    };
    split_row(ui.frame, area, left, right);
}
