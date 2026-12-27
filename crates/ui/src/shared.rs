//! What drawing components share: the screen, the theme and clickable areas; the
//! boxes' frames; text that has to fit; key hints; and lists that scroll.

use std::ops::Range;
use std::time::{Duration, Instant};

use ratatui::Frame;
use ratatui::crossterm::event::KeyCode;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Style, Stylize};
use ratatui::symbols::border;
use ratatui::text::{Line, Span, Text};
use ratatui::widgets::{Block, Padding, Paragraph, Scrollbar, ScrollbarOrientation, ScrollbarState, TableState};
use unicode_truncate::UnicodeTruncateStr;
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

/// Room inside the player's box on its right (see [`sides`]): more in a wider box.
pub fn panel_padding(width: u16) -> u16 {
    match width {
        100.. => 5,
        70.. => 4,
        _ => 3,
    }
}

/// Cuts a line to `width` columns, ending in "…" if anything was cut.
pub fn truncate(mut line: Line<'static>, width: usize) -> Line<'static> {
    if line.width() <= width {
        return line;
    }
    let (mut room, mut last) = (width.saturating_sub(1), 0);
    while line.spans[last].width() <= room {
        room -= line.spans[last].width();
        last += 1; // the line is wider than the room, so there's a span that doesn't fit
    }
    line.spans.truncate(last + 1);
    let text = line.spans[last].content.unicode_truncate(room).0;
    line.spans[last].content = format!("{text}…").into();
    line
}

/// The rows `line` takes, wrapped at spaces to `width` columns.
pub fn wrapped_rows(line: &Line, width: usize) -> usize {
    let text: String = line.spans.iter().map(|span| span.content.as_ref()).collect();
    let (mut rows, mut used) = (1, 0);
    for word in text.split(' ') {
        let word = word.width();
        if used > 0 && used + 1 + word > width {
            rows += 1 + word.saturating_sub(1) / width;
            used = word % width;
        } else {
            used += word + usize::from(used > 0);
        }
    }
    rows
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

/// The spinner's frames, a frame each 80 ms.
pub const SPINNER: [&str; 10] = ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"];

/// Room inside the lists' borders on each side (the selection's accent bar takes the
/// first column of it).
pub const LIST_PADDING: u16 = 3;
/// The key hints start where the lists' text does.
pub const INDENT: &str = "   ";

/// A box: the panel colour inside, on the page, in a thin rounded frame: faint around
/// the boxes you're not in (see [`Palette::faded_border`]), in the focus colour around
/// the one you're in. The two differ by 3:1 or more, so focus shows by brightness, not
/// only by hue.
///
/// [`Palette::faded_border`]: crate::theme::Palette::faded_border
pub fn framed(focused: bool, t: &Theme) -> Block<'static> {
    let mut frame = Style::new().fg(if focused { t.border_focus } else { t.border_faint });
    frame.bg = t.background;
    let mut inside = Style::new();
    inside.bg = t.panel;
    Block::bordered().border_set(LEFT_ONLY).border_style(frame).style(inside)
}

/// A box's frame: only a line on its left, along what's in it; the rest left blank.
pub const LEFT_ONLY: border::Set = border::Set { vertical_left: "│", ..border::EMPTY };

/// The same for a box with a title: its top corner curves into the title.
pub const LEFT_TITLED: border::Set = border::Set { top_left: "╭", ..LEFT_ONLY };

/// Room inside a box, left and right: `side` columns on the right, one less on the
/// left, after its line.
pub fn sides(side: u16) -> Padding {
    Padding::new(side - 1, side, 0, 0)
}

/// A spinner, turning with the `clock`: for what's under way.
pub fn spinner(clock: Instant) -> &'static str {
    SPINNER[(clock.elapsed().as_millis() / 80) as usize % SPINNER.len()]
}

/// One row with text on the left and on the right. The left side gives way (it's cut
/// short with "…") so the right side always shows in full.
pub fn split_row(frame: &mut Frame, area: Rect, left: Line<'static>, right: Line<'static>) {
    let right_width = right.width() as u16 + 1;
    let [left_area, right_area] =
        Layout::horizontal([Constraint::Fill(1), Constraint::Length(right_width)]).areas(area);
    let room = usize::from(left_area.width).saturating_sub(2);
    frame.render_widget(Paragraph::new(truncate(left, room)), left_area);
    frame.render_widget(Paragraph::new(right), right_area);
}

/// A number that looks random, from `n`, always the same one (splitmix64).
pub fn scatter(n: u64) -> u64 {
    let mut z = n.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// Records keys that can be clicked on `row`, from `key_hints` or `label_keys`.
pub fn clickable(keys: &mut Vec<(Rect, KeyCode)>, row: Rect, spots: Vec<(u16, u16, KeyCode)>) {
    for (x, width, code) in spots {
        let area = Rect { x: row.x.saturating_add(x), width, height: 1, ..row }.intersection(row);
        if !area.is_empty() {
            keys.push((area, code));
        }
    }
}

/// `↑↓ move · ⏎ play · …` after `indent`, leaving out whole hints that don't fit in
/// `width`; and where their keys are, from the line's start, so they can be clicked:
/// each key in a hint (`J` and `K` in `J/K reorder`), then the whole hint, for its first.
pub fn key_hints(
    keys: &[(&str, &str)],
    width: usize,
    indent: &'static str,
    t: &Theme,
) -> (Line<'static>, Vec<(u16, u16, KeyCode)>) {
    let mut spans = vec![Span::raw(indent)];
    let mut used = indent.width();
    let mut spots = Vec::new();
    for (key, label) in keys {
        // The hint, and the dot after it: the last one's hangs off the edge.
        let hint_width = key.width() + label.width() + 4;
        if used + hint_width > width.saturating_add(3) {
            break;
        }
        let keys_here = label_keys(key);
        spots.extend(keys_here.iter().map(|&(x, width, code)| (used as u16 + x, width, code)));
        if let Some(&(_, _, code)) = keys_here.first() {
            spots.push((used as u16, (key.width() + 1 + label.width()) as u16, code));
        }
        if used > indent.width() {
            spans.push(" · ".fg(t.dim));
        }
        used += hint_width;
        spans.push(key.to_string().fg(t.accent));
        spans.push(format!(" {label}").fg(t.dim));
    }
    (Line::from(spans), spots)
}

/// The keys a key's label stands for, and where each is in it, in columns: `"J/K"` is J
/// at 0 and K at 2, `"⏎"` Enter, `"space"` the space bar. Labels that aren't keys
/// (`1–9`, `#tag`, `type`) give none.
pub fn label_keys(label: &str) -> Vec<(u16, u16, KeyCode)> {
    let mut keys = Vec::new();
    let mut at = 0;
    for piece in label.split(' ') {
        let parts: Vec<&str> = if piece == "/" { vec![piece] } else { piece.split('/').collect() };
        let mut x = at;
        for part in parts {
            let width = part.width() as u16;
            match part {
                "esc" => keys.push((x, width, KeyCode::Esc)),
                "tab" => keys.push((x, width, KeyCode::Tab)),
                "space" => keys.push((x, width, KeyCode::Char(' '))),
                "PgUp" => keys.push((x, width, KeyCode::PageUp)),
                "PgDn" => keys.push((x, width, KeyCode::PageDown)),
                _ if part.chars().count() == 1 || part.chars().all(|ch| "←→↑↓".contains(ch)) => {
                    for (i, ch) in part.chars().enumerate() {
                        let code = match ch {
                            '⏎' => KeyCode::Enter,
                            '←' => KeyCode::Left,
                            '→' => KeyCode::Right,
                            '↑' => KeyCode::Up,
                            '↓' => KeyCode::Down,
                            '−' => KeyCode::Char('-'),
                            ch if ch.is_ascii_alphabetic() || ch.is_ascii_punctuation() => KeyCode::Char(ch),
                            '0' => KeyCode::Char('0'),
                            _ => continue, // the other digits: 1–9 is a range, not a key
                        };
                        keys.push((x + i as u16, 1, code));
                    }
                }
                _ => {}
            }
            x += width + 1; // and the "/" after it
        }
        at += piece.width() as u16 + 1;
    }
    keys
}

/// The rows that fit, scrolled so the selection is visible. Updates the offset.
pub fn window(table: &mut TableState, len: usize, height: usize) -> Range<usize> {
    let height = height.max(1);
    let mut offset = table.offset().min(len.saturating_sub(height));
    if let Some(selected) = table.selected() {
        if selected < offset {
            offset = selected;
        } else if selected >= offset + height {
            offset = selected + 1 - height;
        }
    }
    *table.offset_mut() = offset;
    offset..(offset + height).min(len)
}

/// A scroll thumb on the column's right border, beside the rows (`area`), for lists
/// longer than the column. Half a cell wide, from the frame's line inwards: the focus
/// colour in the box you're in; in the others, a shade brighter than their faint frame, so
/// it shows but stays quiet.
pub fn draw_scroll_thumb(frame: &mut Frame, area: Rect, offset: usize, len: usize, focused: bool, t: &Theme) {
    let height = usize::from(area.height);
    if len <= height {
        return;
    }
    let bar = Scrollbar::new(ScrollbarOrientation::VerticalRight)
        .begin_symbol(None)
        .end_symbol(None)
        .track_symbol(None)
        .thumb_symbol("▌")
        .thumb_style(if focused { t.border_focus } else { t.scroll });
    // Its length is the places the list can be scrolled to.
    let mut state = ScrollbarState::new(len - height + 1).position(offset).viewport_content_length(height);
    frame.render_stateful_widget(bar, area, &mut state);
}
