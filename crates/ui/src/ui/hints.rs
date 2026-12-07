//! The hint line at the bottom: the keys that work here, each one clickable.

use super::*;

pub(super) fn draw_hints(frame: &mut Frame, area: Rect, state: &mut State, t: &Theme) {
    // On the app frame's bottom edge, each part with a space either side.
    let area = Rect { x: area.x + EDGE, width: area.width.saturating_sub(2 * EDGE), ..area };
    let width = usize::from(area.width);
    // Messages sit on the right, so the hints stay where they are.
    let message = state.message.as_ref().map(|(message, _)| {
        let mut line = truncate(Line::from(message.clone().fg(t.accent)), width.saturating_sub(4));
        line.spans.insert(0, " ".into());
        line.push_span(" ");
        line
    });
    let message_width = message.as_ref().map_or(0, |message| message.width() + 1);

    let focused = state.focused();
    let keys: &[(&str, &str)] = if state.search_active {
        &[("type", "search"), ("#tag", "tags"), ("⏎", "done"), ("esc", "close"), ("↑↓", "move")]
    } else if state.results.is_some() && state.pane() == Pane::Box(MINE) {
        &[
            ("⏎", "play"),
            ("f", "add"),
            ("s", "sort"),
            ("esc", "clear"),
            ("/", "search"),
            ("space", "pause"),
            ("?", "help"),
            ("q", "quit"),
        ]
    } else if focused.is_some_and(|column| column.source.is_favorites()) {
        &[
            ("⏎", "play"),
            ("←→", "station"),
            ("f", "remove"),
            ("J/K", "reorder"),
            ("u", "undo"),
            ("space", "pause"),
            ("/", "search"),
            ("?", "help"),
            ("q", "quit"),
        ]
    } else if focused.is_some_and(|column| column.source == Source::Played) {
        &[
            ("⏎", "open the song"),
            ("L", "like"),
            ("v", "liked only"),
            ("tab", "next"),
            ("esc", "back"),
            ("space", "pause"),
            ("?", "help"),
            ("q", "quit"),
        ]
    } else if state.pane() == Pane::Box(RECENT) {
        &[
            ("⏎", "play"),
            ("f", "add"),
            ("s", "sort"),
            ("tab", "next"),
            ("esc", "back"),
            ("space", "pause"),
            ("?", "help"),
            ("q", "quit"),
        ]
    } else if focused.is_some_and(|column| column.source == Source::Similar) {
        &[
            ("⏎", "play"),
            ("f", "add"),
            ("r", "refresh"),
            ("tab", "next"),
            ("esc", "back"),
            ("space", "pause"),
            ("?", "help"),
            ("q", "quit"),
        ]
    } else if focused.is_some_and(|column| column.source.is_liked()) {
        &[
            ("⏎", "open the song"),
            ("L", "unlike"),
            ("v", "all played"),
            ("u", "undo"),
            ("space", "pause"),
            ("/", "search"),
            ("?", "help"),
            ("q", "quit"),
        ]
    } else if focused.is_some_and(Column::lists_stations) {
        &[
            ("⏎", "play"),
            ("f", "add"),
            ("←→", "columns"),
            ("s", "sort"),
            ("space", "pause"),
            ("n/p", "station"),
            ("/", "search"),
            ("?", "help"),
            ("q", "quit"),
        ]
    } else {
        &[("↑↓", "move"), ("→", "open"), ("n/p", "station"), ("/", "search"), ("?", "help"), ("q", "quit")]
    };
    let room = width.saturating_sub(message_width + 2);
    let (mut line, spots) = key_hints(keys, room, " ", t);
    line.push_span(" "); // before the frame's line goes on
    frame.render_widget(Paragraph::new(line), area);
    clickable(&mut state.hits.keys, area, spots);
    if let Some(message) = message {
        let width = message.width() as u16;
        let message_area = Rect { x: area.right().saturating_sub(width), width, ..area };
        frame.render_widget(Paragraph::new(message), message_area.intersection(area));
    }
}

/// `↑↓ move · ⏎ play · …` after `indent`, leaving out whole hints that don't fit in
/// `width`; and where their keys are, from the line's start, so they can be clicked:
/// each key in a hint (`J` and `K` in `J/K reorder`), then the whole hint, for its first.
pub(super) fn key_hints(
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
pub(super) fn label_keys(label: &str) -> Vec<(u16, u16, KeyCode)> {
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
                            ch if ch.is_ascii_alphabetic() || "/?+-".contains(ch) => KeyCode::Char(ch),
                            _ => continue, // digits: 1–9 is a range, not a key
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

/// Records keys that can be clicked on `row`, from [`key_hints`] or [`label_keys`].
pub(super) fn clickable(keys: &mut Vec<(Rect, KeyCode)>, row: Rect, spots: Vec<(u16, u16, KeyCode)>) {
    for (x, width, code) in spots {
        let area = Rect { x: row.x.saturating_add(x), width, height: 1, ..row }.intersection(row);
        if !area.is_empty() {
            keys.push((area, code));
        }
    }
}
