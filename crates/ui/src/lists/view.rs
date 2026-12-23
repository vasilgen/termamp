//! The search line, the Finder columns and the boxes under them: rows of stations,
//! menus and songs, with the letters that match the search lit up.

use std::ops::RangeInclusive;

use ratatui::Frame;
use ratatui::crossterm::event::KeyCode;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Style, Stylize};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Padding, Paragraph, Row, Table, TableState, Wrap};
use termamp_app::config::Clock;
use termamp_app::files::Song;
use termamp_app::library::Library;
use termamp_core::index::{StationRef, Streams, match_positions};
use termamp_core::station::Station;
use termamp_core::weather::clock;
use unicode_width::UnicodeWidthStr;

use crate::effects::slide_columns;
use crate::lists::browse::{Entries, MenuItem, Section, Sort, Source};
use crate::player::state::Ffmpeg;
use crate::shared::{LEFT_TITLED, LIST_PADDING, Ui, clickable, draw_scroll_thumb, framed, sides, truncate, window};
use crate::state::{PLAYED, Pane, RECENT, SIMILAR, State, thousands};
use crate::theme::Theme;
use crate::view::GRID;

/// The fewest columns each list gets, whatever its share.
const LIBRARY_MIN: u16 = 22;
const MENU_MIN: u16 = 24;
const STATIONS_MIN: u16 = 40;
/// Below this list width, station rows leave out the format.
const FORMAT_FROM: u16 = 44;
/// From this many rows the window is roomy: a blank row at the top of each list.
const ROOMY_FROM: u16 = 32;

/// How wide each of the lists is in `width` columns, and which of them show.
pub(crate) fn columns_shown(state: &State, width: u16) -> (Vec<u16>, RangeInclusive<usize>) {
    // On the six-column grid: the Library two, a list of genres or countries two, a
    // list of stations three. The last one shown takes what's left.
    let share = |columns: u16, least: u16| ((width * columns + GRID / 2) / GRID).max(least);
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
    let fits = |range: RangeInclusive<usize>| widths[range].iter().sum::<u16>() <= width;
    let opens = focus + 1 < count && widths[focus] + MENU_MIN <= width;
    let mut last = if opens { focus + 1 } else { focus };
    let mut first = focus;
    while first > 0 && fits(first - 1..=last) {
        first -= 1;
    }
    while last + 1 < count && fits(first..=last + 1) {
        last += 1;
    }
    (widths, first..=last)
}

pub(crate) fn draw_lists(ui: &mut Ui, lists: Rect, state: &State) {
    let (widths, shown) = columns_shown(state, lists.width);
    let (first, last) = shown.into_inner();
    let constraints =
        (first..=last).map(|i| if i == last { Constraint::Fill(1) } else { Constraint::Length(widths[i]) });
    let areas = Layout::horizontal(constraints).split(lists);
    // The columns scrolled out of view show as a path in the first one's title.
    let path = (first > 0).then(|| path_to(state, first));
    for (col, &column_area) in (first..=last).zip(areas.iter()) {
        draw_column(ui, column_area, state, Pane::List(col), if col == first { path.clone() } else { None });
    }
    ui.hits.lists = lists;
    slide_columns(ui.frame.buffer_mut(), lists, &state.effects, ui.t);
}

/// The middle row, under the main one and over the lists: the stations played lately,
/// the songs played, and stations like the one playing, a third of the width each. They
/// work like the lists: Tab goes there. None in a narrow or short window.
pub(crate) fn draw_middle(ui: &mut Ui, area: Rect, state: &State) {
    if area.height == 0 {
        return;
    }
    let [recent, played, similar] = Layout::horizontal([Constraint::Fill(1); 3]).areas(area);
    draw_column(ui, recent, state, Pane::Box(RECENT), None);
    draw_column(ui, played, state, Pane::Box(PLAYED), None);
    draw_column(ui, similar, state, Pane::Box(SIMILAR), None);
}

/// `"Genres › Jazz › "`: the titles of the columns scrolled out of view on the left,
/// the last two at most (the Library is always there, so it's left out), each with the
/// column a click on it goes back to.
pub(crate) fn path_to(state: &State, first: usize) -> Vec<(String, usize)> {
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
pub(crate) fn draw_column(ui: &mut Ui, area: Rect, state: &State, pane: Pane, path: Option<Vec<(String, usize)>>) {
    let t = ui.t;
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
    // The letter that gives this box the keys, underlined.
    let style = Style::new().fg(if focused { t.accent } else { t.dim }).bold();
    let name = column.title.clone();
    match column.source.key().and_then(|key| name.find(key).map(|at| (at, key.len_utf8()))) {
        Some((at, len)) => title.extend([
            Span::styled(name[..at].to_string(), style),
            Span::styled(name[at..at + len].to_string(), style.underlined()),
            Span::styled(name[at + len..].to_string(), style),
        ]),
        None => title.push(Span::styled(name, style)),
    }
    if column.source != Source::Library && !column.is_empty() {
        title.push(format!(" · {}", thousands(column.len())).fg(t.dim));
    }
    // The sort and "best streams" only when they fit: a title mustn't run into the corner.
    let mut notes = Vec::new();
    if column.lists_stations() && state.lists.sort != Sort::Natural {
        notes.push(format!(" · {}", state.lists.sort.label(&column.source)).fg(t.dim));
    }
    let own_list = matches!(column.source, Source::Section(Section::Favorites | Section::Recent));
    if column.lists_stations() && state.streams() != Streams::All && !own_list {
        notes.push(" · best streams".fg(t.dim));
    }
    let room = usize::from(area.width).saturating_sub(4);
    let tick_width = if pane == Pane::Box(PLAYED) { 1 + "[ ] liked only".len() } else { 0 };
    for note in notes {
        if Line::from(title.clone()).width() + note.width() + tick_width <= room {
            title.push(note);
        }
    }
    // The Played box's tick, a button (v): only the songs you liked.
    let mut tick = None;
    if pane == Pane::Box(PLAYED) {
        let on = column.source.is_liked();
        tick = Some((Line::from(title.clone()).width() as u16 + 1, "[ ] liked only".len() as u16));
        title.push(" ".into());
        title.push(if on { "[x]".fg(t.accent) } else { "[ ]".fg(t.dim) });
        title.push(" liked only".fg(if on { t.accent } else { t.dim }));
    }
    title.push(" ".into());
    // The same in every box: a blank row under the title in a roomy window.
    let top = u16::from(ui.frame.area().height >= ROOMY_FROM);
    // While you type a search, its box is the one you're in.
    let block = framed(focused && !state.search.active, t)
        .padding(Padding { top, ..sides(LIST_PADDING) })
        .border_set(LEFT_TITLED)
        .title(Line::from(title));
    let inner = block.inner(area);
    ui.frame.render_widget(block, area);
    let title_row = Rect { x: area.x + 1, width: area.width.saturating_sub(2), height: 1, ..area };
    let mut x = title_row.x;
    for (width, target) in targets {
        let part = Rect { x, width: width as u16, ..title_row }.intersection(title_row);
        if !part.is_empty() {
            ui.hits.titles.push((part, target));
        }
        x += width as u16;
    }
    if let Some((x, width)) = tick {
        clickable(&mut ui.hits.keys, title_row, vec![(x, width, KeyCode::Char('v'))]);
    }
    let Some(column) = state.column(pane) else { return };

    if column.is_empty() {
        let lines = Paragraph::new(column.empty.clone().fg(t.dim)).wrap(Wrap { trim: true }).centered();
        // Roughly how many lines the text wraps to (word wrapping can add one).
        let width = usize::from(inner.width.max(1));
        let height = (Line::from(column.empty.as_str()).width().div_ceil(width) as u16 + 1).min(inner.height);
        let [_, middle, _] =
            Layout::vertical([Constraint::Fill(1), Constraint::Length(height), Constraint::Fill(1)]).areas(inner);
        ui.frame.render_widget(lines, middle);
        ui.hits.columns.push((inner, pane));
        return;
    }

    let mut table_state = column.table;
    let range = window(&mut table_state, column.len(), usize::from(inner.height));
    let selected = table_state.selected().filter(|row| range.contains(row));
    let highlight = selected.filter(|_| focused);
    let marks = Marks {
        library: &state.library,
        playing: state
            .player
            .now
            .as_ref()
            .filter(|now| now.playback.is_active())
            .map(|now| now.station.stationuuid.as_str()),
        sort: state.lists.sort,
        ffmpeg: state.player.ffmpeg == Ffmpeg::Ready,
        twelve_hour: state.config.clock == Clock::H12,
        local_offset: state.local_offset,
    };
    let (cells, widths) = match &column.entries {
        Entries::Menu(items) => menu_rows(&items[range.clone()], range.start, highlight, t, inner.width),
        Entries::Stations(stations) => {
            station_rows(&marks, t, &column.source, &stations[range.clone()], range.start, highlight, inner.width)
        }
        Entries::Songs(songs) => {
            song_rows(&marks, &column.source, &songs[range.clone()], range.start, highlight, t, inner.width)
        }
    };
    // Each cell cut to its column, ending in "…": a table would cut it without a sign.
    let columns = Layout::horizontal(widths.clone()).spacing(1).split(Rect { width: inner.width, ..Rect::default() });
    let rows = cells.into_iter().map(|row| {
        Row::new(row.into_iter().zip(columns.iter()).map(|(line, cell)| truncate(line, usize::from(cell.width))))
    });
    let selection = if focused { t.selection } else { t.selection_dim };
    let table = Table::new(rows, widths).column_spacing(1).row_highlight_style(Style::new().bg(selection));
    let mut window_state = TableState::default().with_selected(selected.map(|row| row - range.start));
    // A row's colour runs from edge to edge of the box.
    let row_y = |row: usize| inner.y + (row - range.start) as u16;
    let paint = |frame: &mut Frame, y: u16, color: Color| {
        for x in area.x + 1..area.right().saturating_sub(1) {
            if let Some(cell) = frame.buffer_mut().cell_mut((x, y)) {
                cell.set_bg(color);
            }
        }
    };
    // Every other row a shade off the box, counted from the top of the list, so the
    // stripes stay put as it scrolls.
    if let Some(stripe) = t.stripe {
        for row in range.clone().filter(|row| row % 2 == 1) {
            paint(ui.frame, row_y(row), stripe);
        }
    }
    ui.frame.render_stateful_widget(table, inner, &mut window_state);
    if let Some(row) = selected {
        // The highlight, with a bar on its left: in the accent colour in the column
        // you're in, dim in the others, so you see where you came from (their faint
        // highlight alone barely shows).
        let y = row_y(row);
        paint(ui.frame, y, selection);
        if let Some(cell) = ui.frame.buffer_mut().cell_mut((area.x + 1, y)) {
            cell.set_symbol("▌").set_fg(if focused { t.accent } else { t.dim });
        }
    }
    // In the Library, a line between what you browse and your own (Recent, when there's
    // no middle row for it).
    if let Entries::Menu(items) = &column.entries {
        let own = items.iter().position(|item| item.opens == Source::Section(Section::Recent));
        if let Some(last) = own.and_then(|own| own.checked_sub(1)).filter(|last| range.contains(last)) {
            underline(
                ui.frame,
                Rect { x: area.x + 1, y: row_y(last), width: area.width.saturating_sub(2), height: 1 },
                t,
            );
        }
    }
    draw_scroll_thumb(
        ui.frame,
        Rect { y: inner.y, height: inner.height, ..area },
        range.start,
        column.len(),
        focused,
        t,
    );

    ui.hits.scrolled.push((pane, table_state.offset()));
    ui.hits.columns.push((inner, pane));
}

/// A line across `row`: its underline, faint like the boxes' frames. A terminal that
/// can't colour an underline draws it in each letter's colour.
fn underline(frame: &mut Frame, row: Rect, t: &Theme) {
    let row = row.intersection(frame.area());
    frame.buffer_mut().set_style(row, Style::new().underlined().underline_color(t.border_faint));
}

/// A menu's rows: the icon and the label, and the count on the right. A label without
/// a count may use the whole width.
pub(crate) fn menu_rows(
    items: &[MenuItem],
    first: usize,
    highlight: Option<usize>,
    t: &Theme,
    width: u16,
) -> (Vec<Vec<Line<'static>>>, Vec<Constraint>) {
    let width = usize::from(width);
    let rows = items
        .iter()
        .enumerate()
        .map(|(i, item)| {
            let current = highlight == Some(first + i);
            let mut label = Vec::new();
            if !item.icon.is_empty() {
                label.push(item.icon.fg(t.dim));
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
            vec![line]
        })
        .collect();
    (rows, vec![Constraint::Fill(1)])
}

/// The format column's width: `AAC+ 128` fits.
const FORMAT_WIDTH: usize = 8;

/// A station's format in its column: the codec on the left, the bitrate on the right, so
/// the numbers line up down the list (`MP3   64`, `MP3  128`).
pub(crate) fn format_cell(station: &Station) -> String {
    let label = station.format_label();
    match label.rsplit_once(' ').filter(|_| station.bitrate > 0) {
        Some((codec, rate)) => {
            let room = FORMAT_WIDTH.saturating_sub(codec.width()).max(rate.len() + 1);
            format!("{codec}{rate:>room$}")
        }
        None => label,
    }
}

/// What a list's rows show of the rest of the app.
pub(crate) struct Marks<'a> {
    /// The playlist (★) and the liked songs (♥).
    library: &'a Library,
    /// The station playing (▶).
    playing: Option<&'a str>,
    /// The playlist is numbered while it's in its own order.
    sort: Sort,
    /// Without it, `ff` marks the stations that need it.
    ffmpeg: bool,
    /// The songs' times, as your clock shows them.
    twelve_hour: bool,
    local_offset: i32,
}

/// A list's stations: ★ if it's yours, its number in the playlist, ▶ on the one playing,
/// the name with the letters that match the search lit up, the country, the format, and
/// `ff` without ffmpeg.
pub(crate) fn station_rows(
    marks: &Marks,
    t: &Theme,
    source: &Source,
    stations: &[StationRef],
    first: usize,
    highlight: Option<usize>,
    width: u16,
) -> (Vec<Vec<Line<'static>>>, Vec<Constraint>) {
    let numbered = source.is_favorites() && marks.sort == Sort::Natural;
    let with_format = width >= FORMAT_FROM;
    let with_ffmpeg = !marks.ffmpeg;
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
            let playing = marks.playing == Some(station.stationuuid.as_str());
            let star =
                if marks.library.is_favorite(&station.stationuuid) { "★".fg(t.star) } else { "☆".fg(t.border) };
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
            let mut cells = vec![Line::from(star), Line::from(name), Line::from(station.countrycode.clone().fg(t.dim))];
            if with_format {
                cells.push(Line::from(format_cell(station).fg(t.dim)));
            }
            if with_ffmpeg {
                cells.push(Line::from(if station.likely_needs_ffmpeg() { "ff".fg(t.warn) } else { "".into() }));
            }
            cells
        })
        .collect();
    let mut widths = vec![Constraint::Length(1), Constraint::Fill(1), Constraint::Length(2)];
    if with_format {
        widths.push(Constraint::Length(FORMAT_WIDTH as u16));
    }
    if with_ffmpeg {
        widths.push(Constraint::Length(2));
    }
    (rows, widths)
}

/// Liked songs, or the songs played: a heart (♥ if you like it; click it to like or
/// unlike), the time it played (the songs played), the song, and the station.
pub(crate) fn song_rows(
    marks: &Marks,
    source: &Source,
    songs: &[Song],
    first: usize,
    highlight: Option<usize>,
    t: &Theme,
    width: u16,
) -> (Vec<Vec<Line<'static>>>, Vec<Constraint>) {
    let played = *source == Source::Played;
    let with_station = width >= FORMAT_FROM;
    let time = |song: &Song| clock(song.at, marks.local_offset, marks.twelve_hour);
    let time_width = songs.iter().map(|song| time(song).width()).max().unwrap_or(0) as u16;
    let rows = songs
        .iter()
        .enumerate()
        .map(|(i, song)| {
            let heart = if !played || marks.library.is_liked(&song.title) { "♥".fg(t.star) } else { "♡".fg(t.dim) };
            let title = song.title.clone();
            let title = if highlight == Some(first + i) { title.fg(t.accent).bold() } else { title.into() };
            let mut cells = vec![Line::from(heart)];
            if played {
                cells.push(Line::from(time(song).fg(t.dim)));
            }
            cells.push(Line::from(title));
            if with_station {
                cells.push(Line::from(song.station.clone().fg(t.dim)));
            }
            cells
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
pub(crate) fn highlighted(text: &str, style: Style, matched: &[usize], t: &Theme) -> Vec<Span<'static>> {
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
