//! The player's box, and how the top of the screen is laid out: which rows the player
//! gets, and My stations and the globe beside it. Before anything plays, a greeting.

use super::*;

/// A row of the player.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Part {
    /// `★ Station name`, or its first row in big letters.
    Name,
    /// The rest of the name's rows, when it's in big letters.
    NameMore,
    /// `its · tags`, under the name. Where the station is goes on the right when there's
    /// no globe.
    Tags,
    /// The equalizer.
    Eq,
    /// `♪ Song title`, and the format on the right.
    Song,
    /// Previous, Pause (or Play) and Next, how long it has played; the volume, unless it
    /// has a row of its own.
    Controls,
    /// The volume across the player, under the buttons: in a narrow window.
    Volume,
    /// Space between groups of rows.
    Gap,
    /// Space above and below everything, inside the border.
    Pad,
}

/// The top of the screen, under the header, planned from the window's size. A wide
/// window has a main row of boxes: the player three sixths, My stations two, the globe
/// one (My stations takes its place when it's off, or the window is short). The search
/// goes over My stations, and its results in My stations' box. A narrow one stacks
/// them: the player, My stations under it, then the lists, with no globe and no
/// middle row. Where the station is goes in the player when there's no
/// globe.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Top {
    /// The rows the player's box takes: in a wide window, the whole row of boxes.
    pub(super) height: u16,
    /// The player's rows, inside its border.
    pub(super) rows: Vec<Part>,
    /// Wide: the player's width and the globe's (0 with no globe). Narrow: None.
    pub(super) widths: Option<(u16, u16)>,
    /// Narrow: the rows the search and My stations take, under the player. Wide: 0.
    pub(super) mine: u16,
    /// The middle row's height (Recent, Played, More like this): none in a narrow or
    /// short window.
    pub(super) middle: u16,
}

impl Top {
    pub(super) fn plan(state: &State, area: Rect) -> Top {
        let search = search_rows(area.height);
        if area.width >= TOP_ROW_FROM {
            // Under the header, three rows of the same height: the main row, the middle
            // row (Recent, Played, More like this) and the lists; a row left over goes to
            // the main row, a second to the lists. In a short window there's no middle
            // row, and the main row and the lists share the height, the lists keeping
            // at least LISTS_KEEP rows. The same for every station, and before anything
            // plays, so nothing jumps.
            let room = area.height.saturating_sub(2);
            let (height, middle) = if area.height >= MIDDLE_FROM {
                (room.div_ceil(3), room / 3)
            } else {
                let most = area.height.saturating_sub(1 + LISTS_KEEP);
                (area.height.div_ceil(2).min(most).saturating_sub(1).max(3), 0)
            };
            let sixths = |n: u16| (area.width * n + GRID / 2) / GRID;
            let player = sixths(3);
            // The globe's box at its smallest: its borders, the globe and the caption.
            let map_least = 2 + MAP_ROWS_MIN + 2;
            let map = if state.map_style != MapStyle::Off && height >= map_least { sixths(1) } else { 0 };
            let rows = player_rows(state, player, player < PLAYER_NARROW, height - 2);
            return Top { height, rows, widths: Some((player, map)), mine: 0, middle };
        }
        // Stacked: the player two fifths, at most all its parts a row apart; the search
        // and My stations, as many rows as it has stations, up to half of what's left;
        // the lists the rest.
        let room = area.height.saturating_sub(2);
        let height = (room * 2 / 5).clamp(3, PLAYER_MOST);
        // None yet: room for what to do about it.
        let lines = match state.library.favorites.len() {
            0 => 5,
            count => count as u16,
        };
        let stations = lines + 2 + u16::from(area.height >= ROOMY_FROM);
        let mine = search + stations.min(room.saturating_sub(height + search) / 2).max(3);
        let rows = player_rows(state, area.width, area.width < PLAYER_NARROW, height - 2);
        Top { height, rows, widths: None, mine, middle: 0 }
    }
}

/// The player's rows in a box `width` columns wide, each with how much it matters: in a
/// short window the least important make way, the padding first, then the song's second
/// rows of room, the equalizer's fourth row, the song's first rows of room, then the big
/// letters of the name. In a
/// `narrow` window the volume has a row of its own, under the buttons.
pub(super) fn player_parts(state: &State, width: u16, narrow: bool) -> Vec<(Part, u8)> {
    use Part::*;
    let off = state.eq_style == equalizer::Style::Off;
    let eq_rows = if off { 1 } else { EQ_ROWS };
    let mut rows = vec![(Pad, 2), (Name, 20)];
    if let Some(letters) = big_name(state, width) {
        rows.extend(std::iter::repeat_n((NameMore, 8), letters.len() - 1));
    }
    if state.now.is_some() {
        rows.push((Tags, 9));
    }
    rows.push((Gap, 5));
    // The equalizer keeps three rows before the song loses its room; its fourth goes early.
    rows.extend((0..eq_rows).map(|i| {
        (
            Eq,
            match i {
                0 if off => 10,
                0 => 12,
                1 => 11,
                2 => 10,
                _ => 6,
            },
        )
    }));
    // The song, with room above and below it: two rows each when there's room.
    rows.extend([(Gap, 4), (Gap, 7), (Song, 18), (Gap, 7), (Gap, 3), (Controls, 19)]);
    if narrow {
        // A row apart from the buttons; it goes before the equalizer, back beside them.
        rows.extend([(Gap, 2), (Volume, 11)]);
    }
    rows.push((Pad, 1));
    rows
}

/// The player's rows in `budget` rows. In a short window the least important make
/// way; in a tall one the room left goes under the name, so the name sits at the top
/// and the buttons at the bottom.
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
    // The name and its tags at the top, the buttons at the bottom; what's spare between.
    let spare = budget - rows.len();
    let top =
        rows.iter().rposition(|part| matches!(part, Part::Name | Part::NameMore | Part::Tags)).map_or(0, |i| i + 1);
    rows.splice(top..top, std::iter::repeat_n(Part::Gap, spare));
    rows
}

/// The top of the screen: the player, the search over My stations, and the globe in a
/// row; or in a narrow window the player, with the search and My stations in `below`.
pub(super) fn draw_top(frame: &mut Frame, area: Rect, below: Rect, state: &mut State, t: &Theme, top: &Top) {
    let search_rows = search_rows(frame.area().height);
    let Some((player, map)) = top.widths else {
        state.hits.player = area;
        draw_player(frame, area, state, t, &top.rows, true);
        draw_search_and_mine(frame, below, state, t, search_rows);
        return;
    };
    let [player_area, mine, map_area] =
        Layout::horizontal([Constraint::Length(player), Constraint::Fill(1), Constraint::Length(map)]).areas(area);
    state.hits.player = player_area;
    draw_player(frame, player_area, state, t, &top.rows, map == 0);
    draw_search_and_mine(frame, mine, state, t, search_rows);
    if map > 0 {
        draw_map_box(frame, map_area, state, t);
    }
}

/// The search, and under it My stations' box, where its results show.
fn draw_search_and_mine(frame: &mut Frame, area: Rect, state: &mut State, t: &Theme, search_rows: u16) {
    let [search, mine] = Layout::vertical([Constraint::Length(search_rows), Constraint::Fill(1)]).areas(area);
    draw_search(frame, search, state, t);
    draw_column(frame, mine, state, t, Pane::Box(MINE), None);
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
        .border_type(MAIN_BORDER)
        .border_style(Style::new().fg(t.border))
        .padding(Padding::horizontal(panel_padding(area.width)));
    let inner = block.inner(area);
    frame.render_widget(block, area);
    if inner.height == 0 || inner.width == 0 {
        return;
    }
    let row_at = |i: usize| Rect { y: inner.y + i as u16, height: 1, ..inner }.intersection(inner);

    // Before anything plays, the same rows welcome you: a greeting, the keys, and the
    // station you played last.
    let welcome = state.now.is_none();
    for (i, part) in rows.iter().enumerate() {
        let row = row_at(i);
        match part {
            Part::Name if welcome => draw_greeting(frame, row, state, t, with_place),
            Part::Song if welcome => {
                let keys = [("↑↓ ←→", "browse"), ("⏎", "play"), ("n p", "station"), ("/", "search"), ("?", "keys")];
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
            Part::Tags => draw_tags(frame, row, state, t, with_place),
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
        equalizer::Style::Bar => draw_bars(frame, eq_area, state, t, 1, 0, false),
        equalizer::Style::Big => draw_bars(frame, eq_area, state, t, 2, 1, false),
        equalizer::Style::Led => draw_bars(frame, eq_area, state, t, 2, 1, true),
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
    if let Some(place) = with_place.then(|| place_line(state, t, room, Caption::Both)).flatten() {
        let width = place.width() as u16;
        frame.render_widget(Paragraph::new(place), Rect { x: row.right() - width, width, ..row });
    }
    let width = row.width.min(left.width() as u16);
    frame.render_widget(Paragraph::new(truncate(left, usize::from(row.width))), Rect { width, ..row });
}
