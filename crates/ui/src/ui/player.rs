//! The player's box, and how the top of the screen is laid out: which rows the player
//! gets, and the map beside it. Before anything plays, a greeting and your favorites.

use super::*;

/// A row of the player.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Part {
    /// `★ Station name`, or its first row in big letters.
    Name,
    /// The rest of the name's rows, when it's in big letters.
    NameMore,
    /// `its · tags`, under the name.
    Tags,
    /// `▶ LIVE  01:51`: what's happening and how long it has played. Where the station
    /// is goes on its right when there's no map.
    Live,
    /// The equalizer.
    Eq,
    /// `♪ Song title`, and the format on the right.
    Song,
    /// Previous, Pause (or Play) and Next; the volume, unless it has a row of its own.
    Controls,
    /// The volume across the player, under the buttons: in a narrow window.
    Volume,
    /// Space between groups of rows.
    Gap,
    /// Space above and below everything, inside the border.
    Pad,
}

/// The top of the screen, under the header, planned from the window's size: the
/// player's box, and the map's box beside it when the window is wide enough and the
/// globe is on. A narrow or short window has no map: where the station is goes in the
/// player instead.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Top {
    /// The rows the boxes take.
    pub(super) height: u16,
    /// The player's rows, inside its border.
    pub(super) rows: Vec<Part>,
    /// The map's width, beside the player on the right.
    pub(super) map: Option<u16>,
}

impl Top {
    /// `under`: the rows the boxes under the lists take (none in a short window).
    pub(super) fn plan(state: &State, area: Rect, under: u16) -> Top {
        // Two fifths of the window for the top, its header line included, two for the
        // lists and one for the boxes under them; with no boxes, half for the top and
        // half for the lists. The lists keep at least LISTS_KEEP rows: favorites are what
        // you come back to. The same for every station, and before anything plays, so
        // the lists don't jump.
        let roomy = u16::from(area.height >= ROOMY_FROM);
        let share = if under > 0 { (area.height * 2 + 2) / 5 } else { area.height.div_ceil(2) };
        let most = area.height.saturating_sub(roomy + 1 + 1 + LISTS_KEEP + under);
        let height = share.min(most).saturating_sub(1).max(3);
        let inner = height - 2;
        // The map's box at its smallest: its borders, the map and the caption.
        let map_least = 2 + MAP_ROWS_MIN + 1;
        if state.map_style != MapStyle::Off && area.width >= SIDE_BY_SIDE_FROM && height >= map_least {
            let player = (area.width * 4 + GRID / 2) / GRID;
            return Top { height, rows: player_rows(state, player, false, inner), map: Some(area.width - player) };
        }
        Top { height, rows: player_rows(state, area.width, area.width < SIDE_BY_SIDE_FROM, inner), map: None }
    }
}

/// The player's rows in a box `width` columns wide, each with how much it matters: in a
/// short window the least important make way, the padding first, then the space between
/// groups, the big equalizer's lower rows, then the big letters of the name. In a
/// `narrow` window the volume has a row of its own, under the buttons.
pub(super) fn player_parts(state: &State, width: u16, narrow: bool) -> Vec<(Part, u8)> {
    use Part::*;
    let eq_rows = match state.eq_style {
        equalizer::Style::Big => EQ_BIG_ROWS,
        equalizer::Style::Bar => EQ_SMALL_ROWS,
        equalizer::Style::Off => 1,
    };
    let off = state.eq_style == equalizer::Style::Off;
    let mut rows = vec![(Pad, 2), (Name, 20)];
    if let Some(letters) = big_name(state, width) {
        rows.extend(std::iter::repeat_n((NameMore, 8), letters.len() - 1));
    }
    if state.now.is_some() {
        rows.push((Tags, 9));
    }
    rows.extend([(Gap, 5), (Live, 17), (Gap, 4)]);
    rows.extend((0..eq_rows).map(|i| {
        (
            Eq,
            match i {
                0 if off => 10,
                0 => 12,
                1 => 7,
                _ => 6,
            },
        )
    }));
    rows.extend([(Gap, 3), (Song, 18), (Gap, 4), (Controls, 19)]);
    if narrow {
        // A row apart from the buttons; it goes before the equalizer, back beside them.
        rows.extend([(Gap, 2), (Volume, 11)]);
    }
    rows.push((Pad, 1));
    rows
}

/// The player's rows in `budget` rows. In a short window the least important make
/// way; in a tall one the space between groups grows to two rows, and what's left
/// goes above and below, so it all sits in the middle.
pub(super) fn player_rows(state: &State, width: u16, narrow: bool, budget: u16) -> Vec<Part> {
    let budget = usize::from(budget);
    let mut rows = player_parts(state, width, narrow);
    let letters = rows.iter().filter(|(part, _)| *part == Part::NameMore).count();
    while rows.len() > budget {
        // The last of the least important.
        let least = rows.iter().enumerate().rev().min_by_key(|(_, (_, matters))| *matters).map_or(0, |(i, _)| i);
        rows.remove(least);
    }
    // Big letters need all their rows: with some gone, the name is in plain letters.
    if rows.iter().filter(|(part, _)| *part == Part::NameMore).count() < letters {
        rows.retain(|(part, _)| *part != Part::NameMore);
    }
    let mut rows: Vec<Part> = rows.into_iter().map(|(part, _)| part).collect();
    // Every gap grows, or none: the groups stay evenly apart.
    let gaps: Vec<usize> = rows.iter().enumerate().filter(|(_, part)| **part == Part::Gap).map(|(i, _)| i).collect();
    if rows.len() + gaps.len() <= budget {
        for &i in gaps.iter().rev() {
            rows.insert(i, Part::Gap);
        }
    }
    let spare = budget - rows.len();
    rows.splice(0..0, std::iter::repeat_n(Part::Pad, spare / 2));
    rows.extend(std::iter::repeat_n(Part::Pad, spare - spare / 2));
    rows
}

/// The top of the screen: the player, and the map beside it.
pub(super) fn draw_top(frame: &mut Frame, area: Rect, state: &mut State, t: &Theme, top: &Top) {
    state.hits.player = area;
    let Some(width) = top.map else {
        draw_player(frame, area, state, t, &top.rows, true);
        return;
    };
    let [player, map] = Layout::horizontal([Constraint::Fill(1), Constraint::Length(width)]).areas(area);
    draw_player(frame, player, state, t, &top.rows, false);
    draw_map_box(frame, map, state, t);
}

/// The player: the station, how long it has played, the equalizer, the song and the
/// controls, one under the other. `with_place`: there's no map, so where the station
/// is goes on the right of the second row.
pub(super) fn draw_player(
    frame: &mut Frame,
    area: Rect,
    state: &mut State,
    t: &Theme,
    rows: &[Part],
    with_place: bool,
) {
    let block = Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(Style::new().fg(t.border))
        .padding(Padding::horizontal(panel_padding(area.width)));
    let inner = block.inner(area);
    frame.render_widget(block, area);
    if inner.height == 0 || inner.width == 0 {
        return;
    }
    let row_at = |i: usize| Rect { y: inner.y + i as u16, height: 1, ..inner }.intersection(inner);

    // Before anything plays, the same rows welcome you: a greeting, your favorites,
    // the keys, and the station you played last.
    let welcome = state.now.is_none();
    for (i, part) in rows.iter().enumerate() {
        let row = row_at(i);
        match part {
            Part::Name if welcome => draw_greeting(frame, row, state, t, with_place),
            Part::Live if welcome => draw_favorite_chips(frame, row, state, t),
            Part::Song if welcome => {
                let keys = [("↑↓ ←→", "browse"), ("⏎", "play"), ("f", "favorite"), ("/", "search"), ("?", "every key")];
                let (line, spots) = key_hints(&keys, usize::from(row.width), "", t);
                frame.render_widget(Paragraph::new(line), row);
                clickable(&mut state.hits.keys, row, spots);
            }
            Part::Name => {
                let more = rows[i + 1..].iter().take_while(|part| **part == Part::NameMore).count();
                match big_name(state, area.width).filter(|letters| more > 0 && letters.len() == more + 1) {
                    Some(letters) => {
                        let height = letters.len() as u16;
                        draw_big_name(frame, Rect { height, ..row }.intersection(inner), state, t, letters);
                    }
                    None => draw_name(frame, row, state, t),
                }
            }
            Part::Tags => draw_tags(frame, row, state, t),
            Part::Live => draw_live(frame, row, state, t, with_place),
            Part::Song => draw_song(frame, row, state, t),
            Part::Controls => draw_controls(frame, row, state, t, !rows.contains(&Part::Volume)),
            Part::Volume => draw_volume(frame, row, state, t),
            Part::NameMore | Part::Eq | Part::Gap | Part::Pad => {}
        }
    }

    // The equalizer, across the whole width.
    let Some(eq_first) = rows.iter().position(|part| *part == Part::Eq) else { return };
    let eq_rows = rows.iter().filter(|part| **part == Part::Eq).count() as u16;
    let eq_area = Rect { y: inner.y + eq_first as u16, height: eq_rows, ..inner }.intersection(inner);
    state.hits.equalizer = match state.eq_style {
        equalizer::Style::Bar => draw_bars(frame, eq_area, state, t, 1, 0, EQ_MAX_BARS),
        equalizer::Style::Big => draw_bars(frame, eq_area, state, t, 2, 1, EQ_MAX_BARS),
        equalizer::Style::Off => {
            let note = Line::from(vec!["equalizer off · ".fg(t.dim), "e".fg(t.accent), " or click to show".fg(t.dim)]);
            let note_area = Rect { width: (note.width() as u16).min(eq_area.width), height: 1, ..eq_area };
            frame.render_widget(Paragraph::new(note), note_area);
            note_area
        }
    };
}

/// `Good evening   pick a station to start`. With `with_place` (there's no map), your
/// city, its time and weather on the right.
pub(super) fn draw_greeting(frame: &mut Frame, row: Rect, state: &State, t: &Theme, with_place: bool) {
    let hour = (state.now_unix + i64::from(state.local_offset)).rem_euclid(86_400) / 3600;
    let greeting = match hour {
        5..=11 => "Good morning",
        12..=17 => "Good afternoon",
        18..=22 => "Good evening",
        _ => "Late-night radio",
    };
    let left = Line::from(vec![greeting.fg(t.text).bold(), "   pick a station to start".fg(t.dim)]);
    let room = usize::from(row.width).saturating_sub(left.width() + 4);
    if let Some(place) = with_place.then(|| place_line(state, t, room)).flatten() {
        let width = place.width() as u16;
        frame.render_widget(Paragraph::new(place), Rect { x: row.right() - width, width, ..row });
    }
    let width = row.width.min(left.width() as u16);
    frame.render_widget(Paragraph::new(truncate(left, usize::from(row.width))), Rect { width, ..row });
}

/// Your first favorites as buttons, ` 1 Onda Libera FM `, as many as fit; a click
/// plays one. Without favorites, how to get some.
pub(super) fn draw_favorite_chips(frame: &mut Frame, row: Rect, state: &mut State, t: &Theme) {
    if state.library.favorites.is_empty() {
        let line =
            Line::from(vec!["★ ".fg(t.star), "Your favorites show here: select a station and press f.".fg(t.dim)]);
        frame.render_widget(Paragraph::new(truncate(line, usize::from(row.width))), row);
        return;
    }
    frame.render_widget(Paragraph::new("★".fg(t.star)), row);
    let chip = Style::new().bg(t.selection);
    let shown = state.library.favorites.len().min(9);
    let mut x = row.x + 2;
    for (i, station) in state.library.favorites.iter().take(shown).enumerate() {
        let name = station.display_name();
        let name = if name.width() > CHIP_NAME {
            format!("{}…", name.chars().take(CHIP_NAME - 1).collect::<String>())
        } else {
            name.to_string()
        };
        let label = Line::from(vec![
            Span::styled(format!(" {} ", i + 1), chip.fg(t.accent).bold()),
            Span::styled(format!("{name} "), chip.fg(t.text)),
        ]);
        let width = label.width() as u16;
        // Room to say how many more there are, unless this is the last.
        let more = shown - i;
        let after = if more > 1 { 9 } else { 0 };
        if x + width + after > row.right() {
            let rest = Line::from(format!("+{more} more").fg(t.dim));
            let rest_width = rest.width() as u16;
            if x + rest_width <= row.right() {
                frame.render_widget(Paragraph::new(rest), Rect { x, width: rest_width, ..row });
            }
            break;
        }
        let area = Rect { x, width, ..row };
        frame.render_widget(Paragraph::new(label), area);
        state.hits.buttons.push((area, Button::PlayFavorite(i)));
        x += width + 2;
    }
}
