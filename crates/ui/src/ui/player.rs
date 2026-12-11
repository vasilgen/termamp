//! The player's box, and how the top of the screen is laid out: which rows the player
//! gets, and the playlist and the globe beside it. Before anything plays, a greeting.

use super::*;

/// A row of the player.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Part {
    /// The first row of the station's name.
    Name,
    /// The rest of its rows: room for two lines of big letters, or one. The same for every
    /// station, so nothing moves.
    NameMore,
    /// `its · tags`, under the name. Where the station is goes on the right when there's
    /// no globe.
    Tags,
    /// The equalizer.
    Eq,
    /// `♪ Song title`, and the format on the right.
    Song,
    /// Pause (or Play), Previous and Next, how long it has played; the volume, unless it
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
/// window has a main row of boxes: the player three sixths, the playlist two, the globe
/// one (the playlist takes its place when it's off, or the window is short). The search
/// goes over the playlist, and its results in the playlist's box. A narrow one stacks
/// them, 2/2/1 as the wide one's rows: the player, the playlist under it, then the
/// lists, with no globe and no middle row. Where the station is goes in the player when
/// there's no globe. A very short window has only the player and the playlist.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Top {
    /// The rows the player's box takes: in a wide window, the whole row of boxes.
    pub(super) height: u16,
    /// The player's rows, inside its border.
    pub(super) rows: Vec<Part>,
    /// Wide: the player's width and the globe's (0 with no globe). Narrow: None.
    pub(super) widths: Option<(u16, u16)>,
    /// Narrow: the rows the search and the playlist take, under the player. Wide: 0.
    pub(super) mine: u16,
    /// The middle row's height (Recent, Played, More like this): none in a narrow or
    /// short window.
    pub(super) middle: u16,
    /// Whether the lists show: not in a very short window.
    pub(super) lists: bool,
}

impl Top {
    pub(super) fn plan(state: &State, area: Rect) -> Top {
        let search = search_rows(area.height);
        let lists = area.height >= LISTS_FROM;
        if area.width >= TOP_ROW_FROM {
            // Under the header: two fifths for the main row, two for the middle row
            // (Recent, Played, More like this) and one for the lists, which keep at least
            // LISTS_KEEP rows (the middle row makes way). With no middle row, the main
            // row and the lists share the window. The same for every station, and before
            // anything plays, so nothing jumps.
            let room = area.height.saturating_sub(2);
            let (height, middle) = if !lists {
                (room.max(3), 0) // all of it, for the player and the playlist
            } else if area.height >= MIDDLE_FROM {
                let two_fifths = (room * 2 + 2) / 5;
                (two_fifths, two_fifths.min(room.saturating_sub(two_fifths + LISTS_KEEP)))
            } else {
                let most = area.height.saturating_sub(1 + LISTS_KEEP);
                (area.height.div_ceil(2).min(most).saturating_sub(1).max(3), 0)
            };
            let sixths = |n: u16| (area.width * n + GRID / 2) / GRID;
            let player = sixths(3);
            // The globe's box at its smallest: its borders, the globe and the caption.
            let map_least = 2 + MAP_ROWS_MIN + 2;
            let map = if lists && state.map_style != MapStyle::Off && height >= map_least { sixths(1) } else { 0 };
            let rows = player_rows(state, player < PLAYER_NARROW, height - 2);
            return Top { height, rows, widths: Some((player, map)), mine: 0, middle, lists };
        }
        // Stacked, 2/2/1 as in a wide window: two fifths for the player, two for the
        // search and the playlist, one for the lists, which keep LISTS_KEEP rows when
        // they can (the playlist makes way, down to three rows of its own).
        let room = area.height.saturating_sub(2);
        let two_fifths = (room * 2 + 2) / 5;
        let height = if lists { two_fifths } else { room / 2 }.max(3);
        let mine = if lists {
            two_fifths.min(room.saturating_sub(height + LISTS_KEEP)).max(search + 3)
        } else {
            room.saturating_sub(height) // the rest, with no lists under it
        };
        let rows = player_rows(state, area.width < PLAYER_NARROW, height - 2);
        Top { height, rows, widths: None, mine, middle: 0, lists }
    }
}

/// The player's rows, each with how much it matters: in a short window the least
/// important make way, the padding first, then the song's second rows of room, the
/// equalizer's fourth row, the song's first rows of room, then the big letters of the
/// name. In a `narrow` window the volume has a row of its own, under the buttons. The
/// name in big letters and its tags always count, playing or not, in big letters or
/// not, so the rows under them stay where they are when a station starts.
pub(super) fn player_parts(state: &State, narrow: bool) -> Vec<(Part, u8)> {
    use Part::*;
    let mut rows = vec![(Pad, 2), (Name, 20)];
    rows.extend(std::iter::repeat_n((NameMore, 8), bigtext::LINE * bigtext::LINES - 1));
    rows.extend([(Tags, 9), (Gap, 5)]);
    // The equalizer keeps three rows before the song loses its room; its fourth goes
    // early. Off, it keeps its place, so nothing moves, but all rows but one go early.
    let off = state.eq_style == equalizer::Style::Off;
    let eq: [u8; EQ_ROWS as usize] = if off { [10, 6, 6, 6] } else { [12, 11, 10, 6] };
    rows.extend(eq.map(|matters| (Eq, matters)));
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
pub(super) fn player_rows(state: &State, narrow: bool, budget: u16) -> Vec<Part> {
    let budget = usize::from(budget);
    let mut rows = player_parts(state, narrow);
    while rows.len() > budget {
        // The last of the least important.
        let least = rows.iter().enumerate().rev().min_by_key(|(_, (_, matters))| *matters).map_or(0, |(i, _)| i);
        rows.remove(least);
    }
    let mut rows: Vec<Part> = rows.into_iter().map(|(part, _)| part).collect();
    // What isn't there leaves its rows spare: big letters need whole lines of rows, and
    // before anything plays there's no name, and no tags.
    let name = 1 + rows.iter().filter(|part| **part == Part::NameMore).count();
    let keep = if state.now.is_some() { (name / bigtext::LINE * bigtext::LINE).saturating_sub(1) } else { 0 };
    let mut more = 0;
    rows.retain(|part| {
        more += usize::from(*part == Part::NameMore);
        *part != Part::NameMore || more <= keep
    });
    if state.now.is_none() {
        rows.retain(|part| *part != Part::Tags);
    }
    // The name and its tags at the top, the buttons at the bottom; what's spare between.
    let spare = budget - rows.len();
    let top =
        rows.iter().rposition(|part| matches!(part, Part::Name | Part::NameMore | Part::Tags)).map_or(0, |i| i + 1);
    rows.splice(top..top, std::iter::repeat_n(Part::Gap, spare));
    rows
}

/// The top of the screen: the player, the search over the playlist, and the globe in a
/// row; or in a narrow window the player, with the search and the playlist in `below`.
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

/// The search, and under it the playlist's box, where its results show.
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
    let block = framed(false, t).padding(sides(panel_padding(area.width)));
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
                // The name is right over the tags; a second line goes on top of it.
                let last = row.y + more as u16;
                match big_name(state, area.width, more + 1) {
                    Some(letters) => {
                        let height = letters.len() as u16;
                        let at = Rect { y: last + 1 - height, height, ..row };
                        draw_big_name(frame, at.intersection(inner), state, t, letters);
                    }
                    None => draw_name(frame, Rect { y: last, ..row }, state, t),
                }
            }
            Part::Tags => draw_tags(frame, row, state, t, with_place),
            Part::Song => draw_song(frame, row, state, t),
            Part::Controls => draw_controls(frame, row, state, t, !rows.contains(&Part::Volume)),
            Part::Volume => draw_volume(frame, row, state, t),
            Part::NameMore | Part::Eq | Part::Gap | Part::Pad => {}
        }
    }

    // A line between the station and the sound, in the middle of the spare rows between
    // them (in a window 44 rows tall, there's one; under that, none).
    let station_end =
        rows.iter().rposition(|part| matches!(part, Part::Name | Part::NameMore | Part::Tags)).map_or(0, |i| i + 1);
    let gaps = rows[station_end..].iter().take_while(|part| **part == Part::Gap).count();
    if gaps > 0 {
        let line = "─".repeat(usize::from(inner.width)).fg(t.border_faint);
        frame.render_widget(Paragraph::new(line), row_at(station_end + gaps / 2));
    }

    // The equalizer, across the whole width.
    let Some(eq_first) = rows.iter().position(|part| *part == Part::Eq) else { return };
    let eq_rows = rows.iter().filter(|part| **part == Part::Eq).count() as u16;
    let eq_area = Rect { y: inner.y + eq_first as u16, height: eq_rows, ..inner }.intersection(inner);
    state.hits.equalizer = match state.eq_style {
        equalizer::Style::Bar => draw_bars(frame, eq_area, state, t, false),
        equalizer::Style::Led => draw_bars(frame, eq_area, state, t, true),
        equalizer::Style::Off => {
            let note = Line::from(vec!["equalizer off · ".fg(t.dim), "e".fg(t.accent), " or click to show".fg(t.dim)]);
            let middle = Rect { y: eq_area.y + eq_rows.saturating_sub(1) / 2, height: 1, ..eq_area };
            frame.render_widget(Paragraph::new(note), middle.intersection(eq_area));
            eq_area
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
    if let Some(place) = with_place.then(|| place_line(state, t, room, Caption::All)).flatten() {
        let width = place.width() as u16;
        frame.render_widget(Paragraph::new(place), Rect { x: row.right() - width, width, ..row });
    }
    let width = row.width.min(left.width() as u16);
    frame.render_widget(Paragraph::new(truncate(left, usize::from(row.width))), Rect { width, ..row });
}
