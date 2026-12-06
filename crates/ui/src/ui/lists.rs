//! The search line, the Finder columns and the boxes under them: rows of stations,
//! menus and songs, with the letters that match the search lit up.

use super::*;

pub(super) fn draw_search(frame: &mut Frame, area: Rect, state: &mut State, t: &Theme) {
    state.hits.search = area;
    let left = if state.search_active {
        Line::from(vec![INDENT.into(), "/ ".fg(t.accent).bold(), state.search_text.clone().into(), "▏".fg(t.accent)])
    } else if state.search_text.is_empty() {
        Line::from(vec![
            INDENT.into(),
            "/".fg(t.accent),
            " search stations   ".fg(t.dim),
            "#tag".fg(t.accent),
            " for tags".fg(t.dim),
        ])
    } else {
        let x = area.x + (INDENT.len() + 2 + state.search_text.width() + 3) as u16;
        clickable(&mut state.hits.keys, area, vec![(x - area.x, 10, KeyCode::Esc)]);
        Line::from(vec![INDENT.into(), "/ ".fg(t.dim), state.search_text.clone().into(), "   esc clears".fg(t.dim)])
    };
    let right = if state.loading && state.results.is_some() {
        Line::from(vec![spinner(state).fg(t.accent), " searching".fg(t.dim)])
    } else if let Some(results) = &state.results {
        Line::from(format!("{} found", thousands(results.len())).fg(t.dim))
    } else {
        Line::default()
    };
    split_row(frame, area, left, right);
}

pub(super) fn draw_lists(frame: &mut Frame, lists: Rect, state: &mut State, t: &Theme) {
    // On the six-column grid: the Library two, a list of genres or countries two, a
    // list of stations three. The last one shown takes what's left.
    let share = |columns: u16, least: u16| ((lists.width * columns + GRID / 2) / GRID).max(least);
    let widths: Vec<u16> = state
        .view()
        .iter()
        .map(|column| match column.source {
            Source::Library => share(2, LIBRARY_MIN),
            _ if column.lists_stations() => share(3, STATIONS_MIN),
            _ => share(2, MENU_MIN),
        })
        .collect();
    // Like Finder, when the columns don't all fit: the column you're in always shows,
    // and the one it opens beside it (squeezed a little if need be: it shows what's
    // selected); then as many before them as fit (the others scroll out of view on the
    // left), and after them. Other columns that don't fit are left out, not squeezed;
    // the last one shown takes what's left.
    let count = widths.len();
    let focus = state.focus().min(count - 1);
    let fits = |range: std::ops::RangeInclusive<usize>| widths[range].iter().sum::<u16>() <= lists.width;
    let opens = focus + 1 < count && widths[focus] + MENU_MIN <= lists.width;
    let mut last = if opens { focus + 1 } else { focus };
    let mut first = focus;
    while first > 0 && fits(first - 1..=last) {
        first -= 1;
    }
    while last + 1 < count && fits(first..=last + 1) {
        last += 1;
    }
    let constraints =
        (first..=last).map(|i| if i == last { Constraint::Fill(1) } else { Constraint::Length(widths[i]) });
    let areas = Layout::horizontal(constraints).split(lists);
    // The columns scrolled out of view show as a path in the first one's title.
    let path = (first > 0).then(|| path_to(state, first));
    for (col, &column_area) in (first..=last).zip(areas.iter()) {
        draw_column(frame, column_area, state, t, Pane::List(col), if col == first { path.clone() } else { None });
    }
}

/// The boxes under the lists that are `shown`: the songs played on the left, and
/// stations like the one playing on the right, half the width each. They work like
/// the lists: Tab goes there.
pub(super) fn draw_under(frame: &mut Frame, area: Rect, state: &mut State, t: &Theme, shown: &[usize]) {
    if shown.is_empty() {
        return;
    }
    let areas = Layout::horizontal(vec![Constraint::Fill(1); shown.len()]).split(area);
    for (&i, &box_area) in shown.iter().zip(areas.iter()) {
        draw_column(frame, box_area, state, t, Pane::Box(i), None);
    }
}

/// `"Genres › Jazz › "`: the titles of the columns scrolled out of view on the left,
/// the last two at most (the Library is always there, so it's left out), each with the
/// column a click on it goes back to.
pub(super) fn path_to(state: &State, first: usize) -> Vec<(String, usize)> {
    let hidden = 1..first;
    let shown = hidden.end.saturating_sub(2).max(hidden.start)..hidden.end;
    let mut path = Vec::new();
    if shown.start > hidden.start {
        path.push(("… › ".to_string(), shown.start - 1));
    }
    for col in shown {
        path.push((format!("{} › ", state.view()[col].title), col));
    }
    path
}

/// A list column, or a box under the lists. `path`: columns before this one are
/// scrolled out of view (← brings them back); their titles, to show before this one's.
/// `‹` and each title are back buttons: a click goes to that column.
pub(super) fn draw_column(
    frame: &mut Frame,
    area: Rect,
    state: &mut State,
    t: &Theme,
    pane: Pane,
    path: Option<Vec<(String, usize)>>,
) {
    let focused = pane == state.pane();
    let Some(column) = state.column(pane) else { return };
    // The title's parts, and the column a click on each goes to.
    let mut targets: Vec<(usize, Pane)> = Vec::new();
    let mut title = Vec::new();
    match (path, pane) {
        (Some(path), Pane::List(col)) => {
            title.push("‹ ".fg(t.accent));
            targets.push((2, Pane::List(col.saturating_sub(1))));
            for (text, target) in path {
                targets.push((text.width(), Pane::List(target)));
                title.push(text.fg(t.dim));
            }
        }
        _ => {
            title.push(" ".into());
            targets.push((1, pane));
        }
    }
    targets.push((column.title.width(), pane));
    title.push(column.title.clone().fg(if focused { t.accent } else { t.dim }).bold());
    if column.source != Source::Library && !column.is_empty() {
        title.push(format!(" · {}", thousands(column.len())).fg(t.dim));
    }
    if column.lists_stations() && state.sort != Sort::Natural {
        title.push(format!(" · {}", state.sort.label(&column.source)).fg(t.dim));
    }
    let own_list = matches!(column.source, Source::Section(Section::Favorites | Section::Recent));
    if column.lists_stations() && state.streams() != Streams::All && !own_list {
        title.push(" · best streams".fg(t.dim));
    }
    title.push(" ".into());
    let top = u16::from(area.height >= ROOMY_FROM / 2);
    let block = Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(Style::new().fg(if focused { t.border_focus } else { t.border }))
        .padding(Padding::new(LIST_PADDING, LIST_PADDING, top, 0))
        .title(Line::from(title));
    let inner = block.inner(area);
    frame.render_widget(block, area);
    let title_row = Rect { x: area.x + 1, width: area.width.saturating_sub(2), height: 1, ..area };
    let mut x = title_row.x;
    for (width, target) in targets {
        let part = Rect { x, width: width as u16, ..title_row }.intersection(title_row);
        if !part.is_empty() {
            state.hits.titles.push((part, target));
        }
        x += width as u16;
    }
    let Some(column) = state.column(pane) else { return };

    if column.is_empty() {
        let lines = Paragraph::new(column.empty.clone().fg(t.dim)).wrap(Wrap { trim: true }).centered();
        // Roughly how many lines the text wraps to (word wrapping can add one).
        let width = usize::from(inner.width.max(1));
        let height = (Line::from(column.empty.as_str()).width().div_ceil(width) as u16 + 1).min(inner.height);
        let [_, middle, _] =
            Layout::vertical([Constraint::Fill(1), Constraint::Length(height), Constraint::Fill(1)]).areas(inner);
        frame.render_widget(lines, middle);
        state.hits.columns.push((inner, pane));
        return;
    }

    let mut table_state = column.table;
    let range = window(&mut table_state, column.len(), usize::from(inner.height));
    let selected = table_state.selected().filter(|row| range.contains(row));
    let highlight = selected.filter(|_| focused);
    let (rows, widths) = match &column.entries {
        Entries::Menu(items) => menu_rows(&items[range.clone()], range.start, highlight, t, inner.width),
        Entries::Stations(stations) => {
            station_rows(state, t, &column.source, &stations[range.clone()], range.start, highlight, inner.width)
        }
        Entries::Songs(songs) => {
            song_rows(state, &column.source, &songs[range.clone()], range.start, highlight, t, inner.width)
        }
    };
    let selection = if focused { t.selection } else { t.selection_dim };
    let table = Table::new(rows, widths).column_spacing(1).row_highlight_style(Style::new().bg(selection));
    let mut window_state = TableState::default().with_selected(selected.map(|row| row - range.start));
    frame.render_stateful_widget(table, inner, &mut window_state);
    if let Some(row) = selected {
        // The highlight runs from border to border, with an accent bar in the column
        // you're in.
        let y = inner.y + (row - range.start) as u16;
        let buffer = frame.buffer_mut();
        for x in area.x + 1..area.right().saturating_sub(1) {
            if let Some(cell) = buffer.cell_mut((x, y)) {
                cell.set_bg(selection);
            }
        }
        if focused && let Some(cell) = buffer.cell_mut((area.x + 1, y)) {
            cell.set_symbol("▌").set_fg(t.accent);
        }
    }
    draw_scroll_thumb(frame, Rect { y: inner.y, height: inner.height, ..area }, range.start, column.len(), focused, t);

    if let Some(column) = state.column_mut(pane) {
        column.table = table_state; // keep the scroll position
    }
    state.hits.columns.push((inner, pane));
}

/// The rows that fit, scrolled so the selection is visible. Updates the offset.
pub(super) fn window(table: &mut TableState, len: usize, height: usize) -> Range<usize> {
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
/// longer than the column.
pub(super) fn draw_scroll_thumb(frame: &mut Frame, area: Rect, offset: usize, len: usize, focused: bool, t: &Theme) {
    let height = usize::from(area.height);
    if len <= height || height == 0 {
        return;
    }
    let thumb = (height * height / len).max(1);
    let start = offset * (height - thumb) / (len - height);
    let x = area.right() - 1;
    let color = if focused { t.border_focus } else { t.dim };
    for y in start..start + thumb {
        let position = (x, area.y + y as u16);
        if let Some(cell) = frame.buffer_mut().cell_mut(position) {
            cell.set_symbol("┃").set_fg(color);
        }
    }
}

/// A menu's rows: the icon and the label, and the count on the right. A label without
/// a count may use the whole width.
pub(super) fn menu_rows(
    items: &[MenuItem],
    first: usize,
    highlight: Option<usize>,
    t: &Theme,
    width: u16,
) -> (Vec<Row<'static>>, Vec<Constraint>) {
    let width = usize::from(width);
    let rows = items
        .iter()
        .enumerate()
        .map(|(i, item)| {
            let current = highlight == Some(first + i);
            let mut label = Vec::new();
            if !item.icon.is_empty() {
                let color = if item.icon == Section::Favorites.icon() { t.star } else { t.dim };
                label.push(item.icon.fg(color));
                label.push(" ".into());
            }
            label.push(if current { item.label.clone().fg(t.accent).bold() } else { item.label.clone().into() });
            let count = item.count.map(thousands).unwrap_or_default();
            let room = if count.is_empty() { width } else { width.saturating_sub(count.len() + 1) };
            let mut line = truncate(Line::from(label), room);
            if !count.is_empty() {
                line.push_span(" ".repeat(width.saturating_sub(line.width() + count.len())));
                line.push_span(count.fg(t.dim));
            }
            Row::new(vec![Cell::from(line)])
        })
        .collect();
    (rows, vec![Constraint::Fill(1)])
}

pub(super) fn station_rows(
    state: &State,
    t: &Theme,
    source: &Source,
    stations: &[StationRef],
    first: usize,
    highlight: Option<usize>,
    width: u16,
) -> (Vec<Row<'static>>, Vec<Constraint>) {
    let numbered = source.is_favorites() && state.sort == Sort::Natural;
    let with_format = width >= FORMAT_FROM;
    let with_ffmpeg = state.ffmpeg != Ffmpeg::Ready;
    let query = match source {
        Source::Search(query) => Some(query.as_str()),
        _ => None,
    };
    let rows = stations
        .iter()
        .enumerate()
        .map(|(i, station)| {
            let row = first + i;
            let current = highlight == Some(row);
            let playing = state.is_playing(&station.stationuuid);
            let star = if state.is_favorite(&station.stationuuid) { "★".fg(t.star) } else { "☆".fg(t.border) };
            let mut name = Vec::new();
            if numbered && row < 9 {
                name.push(format!("{} ", row + 1).fg(t.dim));
            }
            if playing {
                name.push("▶ ".fg(t.accent));
            }
            let style = match (current, playing) {
                (true, _) => Style::new().fg(t.accent).bold(),
                (false, true) => Style::new().fg(t.accent),
                (false, false) => Style::new(),
            };
            let text = station.display_name();
            let matched = query.map(|query| match_positions(query, text)).unwrap_or_default();
            name.extend(highlighted(text, style, &matched, t));
            let mut cells =
                vec![Cell::from(star), Cell::from(Line::from(name)), Cell::from(station.countrycode.clone().fg(t.dim))];
            if with_format {
                cells.push(Cell::from(station.format_label().fg(t.dim)));
            }
            if with_ffmpeg {
                cells.push(Cell::from(if station.likely_needs_ffmpeg() { "ff".fg(t.warn) } else { "".into() }));
            }
            Row::new(cells)
        })
        .collect();
    let mut widths = vec![Constraint::Length(1), Constraint::Fill(1), Constraint::Length(2)];
    if with_format {
        widths.push(Constraint::Length(8));
    }
    if with_ffmpeg {
        widths.push(Constraint::Length(2));
    }
    (rows, widths)
}

/// Liked songs: the heart (click it to unlike), the title, and the station you heard
/// it on when there's room.
/// Liked songs, or the songs played: a heart (♥ if you like it; click it to like or
/// unlike), the time it played (the songs played), the song, and the station.
pub(super) fn song_rows(
    state: &State,
    source: &Source,
    songs: &[Song],
    first: usize,
    highlight: Option<usize>,
    t: &Theme,
    width: u16,
) -> (Vec<Row<'static>>, Vec<Constraint>) {
    let played = *source == Source::Played;
    let with_station = width >= FORMAT_FROM;
    let twelve_hour = state.config.clock == Clock::H12;
    let time = |song: &Song| clock(song.at, state.local_offset, twelve_hour);
    let time_width = songs.iter().map(|song| time(song).width()).max().unwrap_or(0) as u16;
    let rows = songs
        .iter()
        .enumerate()
        .map(|(i, song)| {
            let heart = if !played || state.is_liked(&song.title) { "♥".fg(t.star) } else { "♡".fg(t.dim) };
            let title = song.title.clone();
            let title = if highlight == Some(first + i) { title.fg(t.accent).bold() } else { title.into() };
            let mut cells = vec![Cell::from(heart)];
            if played {
                cells.push(Cell::from(time(song).fg(t.dim)));
            }
            cells.push(Cell::from(title));
            if with_station {
                cells.push(Cell::from(song.station.clone().fg(t.dim)));
            }
            Row::new(cells)
        })
        .collect();
    let mut widths = vec![Constraint::Length(1)];
    if played {
        widths.push(Constraint::Length(time_width));
    }
    widths.push(if with_station { Constraint::Fill(3) } else { Constraint::Fill(1) });
    if with_station {
        widths.push(Constraint::Fill(2));
    }
    (rows, widths)
}

/// `text` with the letters at `matched` (character positions) picked out, as fzf does.
pub(super) fn highlighted(text: &str, style: Style, matched: &[usize], t: &Theme) -> Vec<Span<'static>> {
    let mut spans = Vec::new();
    let mut run = String::new();
    let mut run_matched = false;
    for (i, ch) in text.chars().enumerate() {
        let is_match = matched.binary_search(&i).is_ok();
        if is_match != run_matched && !run.is_empty() {
            let run_style = if run_matched { style.fg(t.matched).bold() } else { style };
            spans.push(Span::styled(std::mem::take(&mut run), run_style));
        }
        run_matched = is_match;
        run.push(ch);
    }
    if !run.is_empty() {
        spans.push(Span::styled(run, if run_matched { style.fg(t.matched).bold() } else { style }));
    }
    spans
}
