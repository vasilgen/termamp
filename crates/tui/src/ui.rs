//! Drawing. Reads [`State`]; the only things it writes are scroll positions, the
//! equalizer's bar count, and [`State::hits`], the clickable areas, which it records
//! as it draws them.
//!
//! ```text
//!  ◉ term.fm                                                                                              14:32
//! ╭───────────────────────────────────────────────────────────────────────╮╭───────────────────────────────────╮
//! │                                                                       ││                                   │
//! │   ★ Onda Libera FM    italiana · pop · dance · hits                   ││            ⣀⣠⢤⣴⡶⣤⣤⢤⣀⡀             │
//! │                                                                       ││          ⣠⠞⡡⣴⣿⣿⣄⢀⢽⣇⠈⠉⠳⣄           │
//! │   ▶ LIVE  12:08                                                       ││         ⣠⣀⣤⣠⢠⠄⣀⠋⣫⣼⠟⠂⠓⠠⠈⢧          │
//! │                                                                       ││        ⢸⡟⠁⠙⠁⡐⠉⣹⣼⣿⡆⠉⢀⡀ ⢈⢨⡇         │
//! │   ▁▂▄▅▅▆▆▅▅▄▃▂▁       ▁▁▁▁▁           ▁▂▃▅▆▆▆▆▆▅▃▂▁          ▁▁▁▁     ││        ⠸⡇⠑⢄⠠⠂⢀⢼●•⣤⣾⡞⢟⢀⣤⣼⠃         │
//! │   ██████████████▇▇▇▇█████████▇▆▅▅▅▅▆▆▇██████████████▇▆▆▆▆▆▇████████   ││        ⢸⢣ ⢀⠃⢠⠼⠉⠉⠻⠟⠛⣧⡘⣻⠁⠉⡇         │
//! │                                                                       ││         ⠈⢣⡀ ⢿⡀⢘   ⢰⠈⢛⠏⣕⡟          │
//! │   ♪ Artist – Song Title  ♡                           MP3 · 128 kbps   ││          ⠘⠃⡁⠑⠉⠉⠹⣆⠂⢲⢀⣯⠆⠋           │
//! │                                                                       ││            ⠉⠓⠦⠾⠤⠻⠤⠖⠃⠉             │
//! │    |◀   ❚❚ Pause   ▶|                 vol ━━━━━━━━━━━━━━──────  70%   ││                                   │
//! │                                                                       ││    Milan, IT · 13:32 · 9° rain    │
//! │                                                                       ││                                   │
//! ╰───────────────────────────────────────────────────────────────────────╯╰───────────────────────────────────╯
//!
//!    / search 66,956 stations   #tag for tags
//! ╭ Library ───────────╮╭ Favorites · 3 ───────────────────────────────────────────────────────────────────────╮
//! │                    ││                                                                                      │
//! │  ★ Favorites    3  ││▌ ★ 1 ▶ Onda Libera FM                                                   IT MP3 128   │
//! │  ◷ Recent      12  ││  ★ 2 Radio Paradise Main Mix                                            US AAC 320   │
//! ╰────────────────────╯╰──────────────────────────────────────────────────────────────────────────────────────╯
//!    ⏎ play   f remove   J/K reorder   …                                                ♥ Liked “Song Title”…
//! ```
//!
//! A six-column grid: the top two fifths of the window, the lists three. At the top
//! (see [`Top`]) the player takes four columns and the map two; in a narrow window the
//! map goes under the player, folded into one line until you open it. Below, the
//! Library takes two columns and the lists four.

use std::ops::Range;
use std::time::{Duration, Instant};

use radio_core::index::{StationRef, Streams, match_positions};
use radio_core::station::LOSSLESS;
use radio_core::weather::clock;
use ratatui::Frame;
use ratatui::crossterm::event::KeyCode;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Style, Stylize};
use ratatui::symbols::Marker;
use ratatui::text::{Line, Span};
use ratatui::widgets::canvas::{Canvas, Circle, Line as CanvasLine, Points};
use ratatui::widgets::{Block, BorderType, Cell, Clear, Padding, Paragraph, Row, Table, TableState, Wrap};
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

use crate::bigtext;
use crate::browse::{Column, Entries, MenuItem, Section, Sort, Source};
use crate::coastline::COASTLINE;
use crate::config::Clock;
use crate::equalizer;
use crate::globe::{self, MapStyle, Turn, View};
use crate::state::{
    Button, Ffmpeg, IndexStatus, NowPlaying, PLAYED, Pane, Playback, SIMILAR, Service, State, thousands,
};
use crate::store;
use crate::theme::Theme;

const SPINNER: [&str; 10] = ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"];
/// Eighths of a cell, empty to full: bars and the volume wedge.
const BLOCKS: [&str; 9] = [" ", "▁", "▂", "▃", "▄", "▅", "▆", "▇", "█"];
/// The screen is six columns wide: at the top the player takes four and the map two;
/// in the lists the Library takes two and the rest four (a list of genres or countries
/// two, its stations the rest).
const GRID: u16 = 6;
/// The fewest columns each list gets, whatever its share.
const LIBRARY_MIN: u16 = 22;
const MENU_MIN: u16 = 24;
const STATIONS_MIN: u16 = 40;
/// Below this list width, station rows leave out the format.
const FORMAT_FROM: u16 = 44;
/// Room inside the lists' borders on each side (the selection's accent bar takes the
/// first column of it).
const LIST_PADDING: u16 = 2;
/// The search line and the key hints start where the lists' text does.
const INDENT: &str = "   ";
/// From this many rows the window is roomy: a blank row between the top and the
/// search line, and one at the top of each list.
const ROOMY_FROM: u16 = 32;
/// Narrower than this, the map goes under the player instead of beside it.
const SIDE_BY_SIDE_FROM: u16 = 80;
/// The least map worth drawing, in rows; and the most a map under the player asks for,
/// when it makes the top taller.
const MAP_ROWS_MIN: u16 = 5;
const MAP_ROWS_BELOW: u16 = 10;
/// The globe folded into a bar under the player: three rows and their borders.
const FOLDED_HEIGHT: u16 = 5;
/// The same in a short window: one row and its borders.
const FOLDED_LEAST: u16 = 3;
/// The fewest rows inside the player's border worth giving it: one for each part.
const PLAYER_LEAST: u16 = 5;
/// Favorites on the welcome screen show this much of their names.
const CHIP_NAME: usize = 20;
/// The volume bar's cells (each 5%), and the fewest it's drawn with.
const VOLUME_BAR: u16 = 20;
const VOLUME_MIN: u16 = 8;
/// ` |◀ ` ` ❚❚ Pause ` ` ▶| `, a column apart.
const BUTTONS_WIDTH: u16 = 4 + 1 + 10 + 1 + 4;
/// The lists keep at least this many rows (borders included).
const LISTS_KEEP: u16 = 8;
/// From this many rows the boxes under the lists show (the songs played, and stations
/// like the one playing), in a fifth of the window. In a shorter window they're left
/// out, and the top and the lists share the window evenly.
const UNDER_FROM: u16 = 36;
/// From this many columns both boxes show, side by side; in a narrower window only the
/// songs played.
const UNDER_BOTH_FROM: u16 = 72;
/// The equalizer, across the player's width. Small: bars a column wide side by side,
/// two rows tall. Big: bars two columns wide, a column apart, four rows tall.
const EQ_SMALL_ROWS: u16 = 2;
const EQ_BIG_ROWS: u16 = 4;
const EQ_MAX_BARS: usize = 128;
/// Song titles too long for the panel scroll by, after a pause.
const MARQUEE_SPEED: f64 = 5.0;
const MARQUEE_PAUSE: Duration = Duration::from_millis(1500);
const MARQUEE_GAP: &str = "     ";

pub fn draw(frame: &mut Frame, state: &mut State) {
    state.hits = Default::default();
    let t = state.theme.clone();
    let area = frame.area();
    if t.background.is_some() || t.text != Color::Reset {
        let mut style = Style::new().fg(t.text);
        if let Some(background) = t.background {
            style = style.bg(background);
        }
        frame.render_widget(Block::new().style(style), area);
    }
    let under = if area.height >= UNDER_FROM { (area.height + 2) / 5 } else { 0 };
    let top = Top::plan(state, area, under);
    let [header, boxes, _, search, body, under_area, hints] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Length(top.height),
        Constraint::Length(u16::from(area.height >= ROOMY_FROM)),
        Constraint::Length(1),
        Constraint::Fill(1),
        Constraint::Length(under),
        Constraint::Length(1),
    ])
    .areas(area);
    let shown: &[usize] = match (under > 0, area.width >= UNDER_BOTH_FROM) {
        (false, _) => &[],
        (true, false) => &[PLAYED],
        (true, true) => &[PLAYED, SIMILAR],
    };
    state.keep_focus_on_screen(shown);

    draw_header(frame, header, state, &t);
    draw_top(frame, boxes, state, &t, &top);
    draw_search(frame, search, state, &t);
    draw_lists(frame, body, state, &t);
    draw_under(frame, under_area, state, &t, shown);
    draw_hints(frame, hints, state, &t);
    if state.popup.is_some() {
        draw_ffmpeg_popup(frame, state, &t);
    } else if state.song_menu.is_some() {
        draw_song_menu(frame, state, &t);
    } else if state.help {
        draw_help(frame, state, &t);
    }
    draw_hover(frame, state, &t);
}

/// Lights up what's under the mouse pointer, so it's plain what can be clicked: a key,
/// button or back arrow turns the accent colour (one that's that colour already gets
/// underlined), the globe's box gets an accent border, a list row or the volume a faint
/// bar. Drawn last, over everything else, with
/// where things are on this screen.
fn draw_hover(frame: &mut Frame, state: &State, t: &Theme) {
    use crate::state::Hover;
    let buffer = frame.buffer_mut();
    match state.hover() {
        Some(Hover::Button(area)) => {
            let area = area.intersection(buffer.area);
            if area.is_empty() {
                return;
            }
            let style = if buffer[(area.x, area.y)].bg == t.accent {
                Style::new().add_modifier(ratatui::style::Modifier::UNDERLINED)
            } else {
                Style::new().fg(t.on_accent).bg(t.accent)
            };
            buffer.set_style(area, style);
        }
        Some(Hover::Panel(area)) => {
            let area = area.intersection(buffer.area);
            if area.is_empty() {
                return;
            }
            let border = Style::new().fg(t.accent);
            for x in area.left()..area.right() {
                buffer[(x, area.top())].set_style(border);
                buffer[(x, area.bottom() - 1)].set_style(border);
            }
            for y in area.top()..area.bottom() {
                buffer[(area.left(), y)].set_style(border);
                buffer[(area.right() - 1, y)].set_style(border);
            }
        }
        Some(Hover::Faint(area)) => buffer.set_style(area.intersection(buffer.area), Style::new().bg(t.selection_dim)),
        None => {}
    }
}

/// A row of the player.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Part {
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

/// Where the map goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MapBox {
    None,
    /// Beside the player, on the right: this many columns wide.
    Beside(u16),
    /// Under the player: this many rows tall.
    Below(u16),
    /// Under the player, folded into a bar this many rows tall: in a narrow window until
    /// you open it, in a wide one when you fold it.
    Folded(u16),
}

/// The top of the screen, under the header, planned from the window's size: the
/// player's box, and the map's box beside it or (in a narrow window) under it.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Top {
    /// The rows the boxes take.
    height: u16,
    /// The player's rows, inside its border.
    rows: Vec<Part>,
    map: MapBox,
}

impl Top {
    /// `under`: the rows the boxes under the lists take (none in a short window).
    fn plan(state: &State, area: Rect, under: u16) -> Top {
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
        if state.map_style != MapStyle::Off {
            // The map's box at its smallest: its borders, the map and the caption.
            let map_least = 2 + MAP_ROWS_MIN + 1;
            if area.width >= SIDE_BY_SIDE_FROM {
                if state.map_folded {
                    // Folded into a bar under the player, which takes the whole width.
                    for bar in [FOLDED_HEIGHT, FOLDED_LEAST] {
                        let player = height.saturating_sub(2 + bar);
                        if player >= PLAYER_LEAST {
                            return Top {
                                height,
                                rows: player_rows(state, area.width, false, player),
                                map: MapBox::Folded(bar),
                            };
                        }
                    }
                } else if height >= map_least {
                    let player = (area.width * 4 + GRID / 2) / GRID;
                    return Top {
                        height,
                        rows: player_rows(state, player, false, inner),
                        map: MapBox::Beside(area.width - player),
                    };
                }
            } else if !state.map_open {
                // Under the player, folded into one line until you open it. The top may
                // take up to half the window, as below.
                let natural = player_parts(state, area.width, true).len() as u16;
                let limit = (area.height / 2).min(most).saturating_sub(1);
                let boxes = height.max((natural + 2 + FOLDED_HEIGHT).min(limit));
                for bar in [FOLDED_HEIGHT, FOLDED_LEAST] {
                    let player = boxes.saturating_sub(2 + bar);
                    if player >= PLAYER_LEAST {
                        return Top {
                            height: boxes,
                            rows: player_rows(state, area.width, true, player),
                            map: MapBox::Folded(bar),
                        };
                    }
                }
            } else {
                // Under the player. A narrow window is usually a tall one, so the top may
                // take up to half of it for a map worth seeing; and the player gives up
                // its padding, the space between its groups, then the big letters of
                // the name, before the map goes.
                let natural = player_parts(state, area.width, true).len() as u16;
                let limit = (area.height / 2).min(most).saturating_sub(1);
                let wanted = natural + 2 + 2 + 2 + MAP_ROWS_BELOW + 2;
                let boxes = height.max(wanted.min(limit));
                for player in (natural.saturating_sub(9).max(PLAYER_LEAST)..=natural).rev() {
                    if boxes >= player + 2 + map_least {
                        let rows = player_rows(state, area.width, true, player);
                        return Top { height: boxes, rows, map: MapBox::Below(boxes - player - 2) };
                    }
                }
            }
        }
        Top { height, rows: player_rows(state, area.width, area.width < SIDE_BY_SIDE_FROM, inner), map: MapBox::None }
    }
}

/// The player's rows in a box `width` columns wide, each with how much it matters: in a
/// short window the least important make way, the padding first, then the space between
/// groups, the big equalizer's lower rows, then the big letters of the name. In a
/// `narrow` window the volume has a row of its own, under the buttons.
fn player_parts(state: &State, width: u16, narrow: bool) -> Vec<(Part, u8)> {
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
fn player_rows(state: &State, width: u16, narrow: bool, budget: u16) -> Vec<Part> {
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

/// How many columns the globe takes per row: a cell is about twice as tall as it's
/// wide, so at 2 it's round.
const GLOBE_ASPECT: u16 = 2;

/// Room inside the player's border on each side: more in a wider box.
fn panel_padding(width: u16) -> u16 {
    match width {
        100.. => 4,
        70.. => 3,
        _ => 2,
    }
}

fn spinner(state: &State) -> &'static str {
    SPINNER[(state.clock.elapsed().as_millis() / 80) as usize % SPINNER.len()]
}

/// One row with text on the left and on the right. The left side gives way (it's cut
/// short with "…") so the right side always shows in full.
fn split_row(frame: &mut Frame, area: Rect, left: Line<'static>, right: Line<'static>) {
    let right_width = right.width() as u16 + 1;
    let [left_area, right_area] =
        Layout::horizontal([Constraint::Fill(1), Constraint::Length(right_width)]).areas(area);
    let room = usize::from(left_area.width).saturating_sub(2);
    frame.render_widget(Paragraph::new(truncate(left, room)), left_area);
    frame.render_widget(Paragraph::new(right), right_area);
}

/// Cuts a line to `width` columns, ending in "…" if anything was cut.
fn truncate(line: Line<'static>, width: usize) -> Line<'static> {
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
fn marquee(text: &str, width: usize, elapsed: Duration) -> String {
    if text.width() <= width {
        return text.to_string();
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
    out
}

/// The app's name on the left; your clock on the right.
fn draw_header(frame: &mut Frame, area: Rect, state: &State, t: &Theme) {
    let name = Line::from(vec![" ◉ ".fg(t.accent), "term".fg(t.accent).bold(), ".fm".fg(t.text).bold()]);
    let room = usize::from(area.width).saturating_sub(name.width() + 4);
    split_row(frame, area, name, status_line(state, t, room));
}

/// `66,964 stations · ffmpeg ✓ · 09:45`: the station count (or the list loading, or
/// failing), ffmpeg, your clock. The weather is under the globe. In at most `room`
/// columns: the least important parts make way first, and the clock always stays.
fn status_line(state: &State, t: &Theme, room: usize) -> Line<'static> {
    // Each part with how much it matters.
    let mut parts: Vec<(u8, Vec<Span<'static>>)> = Vec::new();
    match &state.index_status {
        IndexStatus::Loading => parts.push((3, vec![spinner(state).fg(t.accent), " loading stations".fg(t.dim)])),
        IndexStatus::Downloading(n) => parts
            .push((3, vec![spinner(state).fg(t.accent), format!(" downloading stations {}", thousands(*n)).fg(t.dim)])),
        IndexStatus::Refreshing(_) => {
            parts.push((1, vec![spinner(state).fg(t.accent), " updating stations".fg(t.dim)]))
        }
        IndexStatus::Ready => {
            if let Some(index) = &state.index {
                parts.push((1, vec![format!("{} stations", thousands(index.count(state.streams()))).fg(t.dim)]));
            }
        }
        IndexStatus::Failed(_) => parts.push((3, vec!["station list unavailable".fg(t.warn)])),
    }
    parts.push(match &state.ffmpeg {
        Ffmpeg::Ready => (1, vec!["ffmpeg ✓".fg(t.dim)]),
        Ffmpeg::Downloading(percent) => (1, vec![format!("ffmpeg ↓ {percent}%").fg(t.dim)]),
        Ffmpeg::Missing(_) => (2, vec!["ffmpeg ✗".fg(t.warn)]),
    });
    let time = clock(state.now_unix, state.local_offset, state.config.clock == Clock::H12);
    parts.push((4, vec![time.fg(t.text).bold()]));

    let width = |parts: &[(u8, Vec<Span>)]| {
        parts.iter().map(|(_, spans)| spans.iter().map(Span::width).sum::<usize>() + 3).sum::<usize>() - 3
    };
    while parts.len() > 1 && width(&parts) > room {
        let least = parts.iter().enumerate().min_by_key(|(_, (matters, _))| *matters).map_or(0, |(i, _)| i);
        parts.remove(least);
    }
    let mut line = Vec::new();
    for (i, (_, spans)) in parts.into_iter().enumerate() {
        if i > 0 {
            line.push(" · ".fg(t.dim));
        }
        line.extend(spans);
    }
    Line::from(line)
}

fn draw_search(frame: &mut Frame, area: Rect, state: &mut State, t: &Theme) {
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

fn draw_lists(frame: &mut Frame, lists: Rect, state: &mut State, t: &Theme) {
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
fn draw_under(frame: &mut Frame, area: Rect, state: &mut State, t: &Theme, shown: &[usize]) {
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
fn path_to(state: &State, first: usize) -> Vec<(String, usize)> {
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
fn draw_column(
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
fn window(table: &mut TableState, len: usize, height: usize) -> Range<usize> {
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
fn draw_scroll_thumb(frame: &mut Frame, area: Rect, offset: usize, len: usize, focused: bool, t: &Theme) {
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
fn menu_rows(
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

fn station_rows(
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
fn song_rows(
    state: &State,
    source: &Source,
    songs: &[store::Song],
    first: usize,
    highlight: Option<usize>,
    t: &Theme,
    width: u16,
) -> (Vec<Row<'static>>, Vec<Constraint>) {
    let played = *source == Source::Played;
    let with_station = width >= FORMAT_FROM;
    let twelve_hour = state.config.clock == Clock::H12;
    let time = |song: &store::Song| clock(song.at, state.local_offset, twelve_hour);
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
fn highlighted(text: &str, style: Style, matched: &[usize], t: &Theme) -> Vec<Span<'static>> {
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

/// `Munich, DE · 12:01 · 1° cloudy`: where the station playing is (its town, or its
/// region, and its country's code), the time there and the weather; before anything
/// plays, your city. In at most `room` columns: the weather's words go first, then the
/// weather, the time and the town. `…` while the weather is on its way.
fn place_line(state: &State, t: &Theme, room: usize) -> Option<Line<'static>> {
    let (name, code, location) = match &state.now {
        Some(now) => (
            state.playing_place_name(),
            now.station.countrycode.trim().to_uppercase(),
            state.playing_location().map(|place| (place.latitude, place.longitude, place.exact)),
        ),
        None => {
            let home = state.home.as_ref()?;
            (
                Some(home.name.clone()),
                home.country_code.trim().to_uppercase(),
                Some((home.latitude, home.longitude, true)),
            )
        }
    };
    let place = |with_name: bool| {
        let text = match (name.as_deref().filter(|_| with_name), code.is_empty()) {
            (Some(name), false) => format!("{name}, {code}"),
            (Some(name), true) => name.to_string(),
            (None, _) => code.clone(),
        };
        (!text.is_empty()).then(|| text.fg(t.text))
    };
    let (mut time, mut weather, mut degrees) = (None, None, None);
    if state.config.weather
        && let Some((latitude, longitude, _)) = location
    {
        match state.weather_at(latitude, longitude) {
            Some(found) => {
                time = Some(clock(state.now_unix, found.utc_offset, state.config.clock == Clock::H12).fg(t.text));
                let short = found.short();
                degrees = short.split(' ').next().map(|text| text.to_string().fg(t.text));
                weather = Some(short.fg(t.text));
            }
            None if !state.weather_failed(latitude, longitude) => time = Some("…".fg(t.dim)),
            None => {}
        }
    }
    let variants = [
        [place(true), time.clone(), weather],
        [place(true), time.clone(), degrees],
        [place(true), time.clone(), None],
        [place(false), time, None],
        [place(true), None, None],
        [place(false), None, None],
    ];
    variants
        .into_iter()
        .map(|parts| {
            let mut spans = Vec::new();
            for part in parts.into_iter().flatten() {
                if !spans.is_empty() {
                    spans.push(" · ".fg(t.dim));
                }
                spans.push(part);
            }
            Line::from(spans)
        })
        .find(|line| line.width() > 0 && line.width() <= room)
}

/// The top of the screen: the player, and the map beside it or under it.
fn draw_top(frame: &mut Frame, area: Rect, state: &mut State, t: &Theme, top: &Top) {
    state.hits.player = area;
    state.hits.map_folds = area.width < SIDE_BY_SIDE_FROM;
    let (player, map) = match top.map {
        MapBox::None => (area, None),
        MapBox::Folded(height) => {
            let [player, bar] = Layout::vertical([Constraint::Fill(1), Constraint::Length(height)]).areas(area);
            draw_player(frame, player, state, t, &top.rows, false);
            draw_map_bar(frame, bar, state, t);
            return;
        }
        MapBox::Beside(width) => {
            let [player, map] = Layout::horizontal([Constraint::Fill(1), Constraint::Length(width)]).areas(area);
            (player, Some(map))
        }
        MapBox::Below(height) => {
            let [player, map] = Layout::vertical([Constraint::Fill(1), Constraint::Length(height)]).areas(area);
            (player, Some(map))
        }
    };
    draw_player(frame, player, state, t, &top.rows, map.is_none());
    if let Some(map) = map {
        draw_map_box(frame, map, state, t);
    }
}

/// The globe folded into a bar under the player: where the station is, the time there
/// and the weather, and a small globe on the right. The whole bar is a button that
/// opens it (so is m).
fn draw_map_bar(frame: &mut Frame, area: Rect, state: &mut State, t: &Theme) {
    let block = Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(Style::new().fg(t.border))
        .padding(Padding::horizontal(panel_padding(area.width)));
    let inner = block.inner(area);
    frame.render_widget(block, area);
    state.hits.panels.push((area, Button::FoldMap));
    if inner.height == 0 || inner.width == 0 {
        return;
    }
    // As tall as the bar, and round.
    let rows = inner.height.min(3);
    let width = (rows * GLOBE_ASPECT).min(inner.width);
    let globe = Rect { x: inner.right() - width, y: inner.y + (inner.height - rows) / 2, width, height: rows };
    draw_globe(frame, globe, state, t, true);
    let row = Rect { y: inner.y + inner.height / 2, height: 1, width: inner.width.saturating_sub(width + 3), ..inner };
    let place = place_line(state, t, usize::from(row.width)).unwrap_or_else(|| Line::from("globe".fg(t.dim)));
    frame.render_widget(Paragraph::new(place), row);
}

/// The player: the station, how long it has played, the equalizer, the song and the
/// controls, one under the other. `with_place`: there's no map, so where the station
/// is goes on the right of the second row.
fn draw_player(frame: &mut Frame, area: Rect, state: &mut State, t: &Theme, rows: &[Part], with_place: bool) {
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

/// The globe's box: the globe in the middle, and under it where the station is, the time
/// there and the weather. The whole box is a button that folds it into a bar (so is m).
fn draw_map_box(frame: &mut Frame, area: Rect, state: &mut State, t: &Theme) {
    let block = Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(Style::new().fg(t.border))
        .padding(Padding::horizontal(1));
    let inner = block.inner(area);
    frame.render_widget(block, area);
    state.hits.panels.push((area, Button::FoldMap));
    let aspect = GLOBE_ASPECT;
    if state.map_style == MapStyle::Off || inner.height < 2 {
        return;
    }
    // The caption's row, a blank row above it, and a row above and below everything,
    // as room allows.
    let room = inner.height - 1;
    let gap = u16::from(room > MAP_ROWS_MIN);
    let pads = if room >= MAP_ROWS_MIN + gap + 2 { 2 } else { 0 };
    let rows = (room - gap).saturating_sub(pads).min(inner.width / aspect);
    if rows == 0 {
        return;
    }
    let width = rows * aspect;
    let y = inner.y + (inner.height - (rows + gap + 1)) / 2;
    let map = Rect { x: inner.x + (inner.width - width) / 2, y, width, height: rows };
    draw_map(frame, map, state, t);
    let Some(caption) = place_line(state, t, usize::from(inner.width)) else { return };
    let width = caption.width() as u16;
    let at =
        Rect { x: inner.x + (inner.width - width) / 2, y: map.bottom() + gap, width, height: 1 }.intersection(inner);
    frame.render_widget(Paragraph::new(caption), at);
}

/// The globe in its box.
fn draw_map(frame: &mut Frame, area: Rect, state: &mut State, t: &Theme) {
    state.hits.map = area;
    draw_globe(frame, area, state, t, false);
}

/// The globe, turning to face the station playing (or your city): coastlines, bright
/// where it's day and dim where it's night, over a faint grid every 30°. The station is
/// an amber dot, your city a small white one. `small`: the folded bar's, a few
/// characters across, without the grid or your city.
fn draw_globe(frame: &mut Frame, area: Rect, state: &mut State, t: &Theme, small: bool) {
    let now = Instant::now();
    let station = state.playing_location().map(|place| (place.longitude, place.latitude));
    let home = state.home.as_ref().map(|home| (home.longitude, home.latitude));
    // Face the station, or you; not straight down at a pole.
    let (longitude, latitude) = station.or(home).unwrap_or((15.0, 30.0));
    let target = View { longitude, latitude: latitude.clamp(-55.0, 55.0) };
    let turn = state.globe.get_or_insert_with(|| Turn::facing(target, now));
    if turn.target() != target {
        turn.turn_to(target, now);
    }
    let view = turn.at(now);
    let place = |lon: f64, lat: f64| globe::project(view, lon, lat);

    // The grid, dotted: a point every 6° along the parallels and meridians.
    let mut grid = Vec::new();
    for i in (0..60).filter(|_| !small) {
        let along = -180.0 + 6.0 * f64::from(i);
        for parallel in [-60.0, -30.0, 0.0, 30.0, 60.0] {
            grid.extend(place(along, parallel));
        }
        if along.abs() < 90.0 {
            for meridian in (0..12).map(|m| -180.0 + 30.0 * f64::from(m)) {
                grid.extend(place(meridian, along));
            }
        }
    }
    // The coasts: every point, and a line to the next one when it's near (the data
    // runs on from one coast to the next).
    let sun = globe::subsolar(state.now_unix);
    let (mut day, mut night) = ((Vec::new(), Vec::new()), (Vec::new(), Vec::new()));
    for pair in COASTLINE.windows(2) {
        let ((lon, lat), (next_lon, next_lat)) = (pair[0], pair[1]);
        let Some(here) = place(lon, lat) else { continue };
        let (points, lines) = if globe::is_day(sun, lon, lat) { &mut day } else { &mut night };
        points.push(here);
        if (lon - next_lon).abs() < 5.0
            && (lat - next_lat).abs() < 5.0
            && let Some(next) = place(next_lon, next_lat)
        {
            lines.push((here, next));
        }
    }

    let canvas = Canvas::default()
        .x_bounds([-1.04, 1.04])
        .y_bounds([-1.04, 1.04])
        .marker(Marker::Braille)
        .background_color(t.background.unwrap_or(Color::Reset))
        .paint(|ctx| {
            ctx.draw(&Points { coords: &grid, color: t.selection });
            ctx.draw(&Circle { x: 0.0, y: 0.0, radius: 1.0, color: t.border });
            // Each layer covers the one before where they meet: day over night over the grid.
            for ((points, lines), color) in [(&night, t.border), (&day, t.equalizer(0.6))] {
                ctx.layer();
                ctx.draw(&Points { coords: points, color });
                for &((x1, y1), (x2, y2)) in lines {
                    ctx.draw(&CanvasLine { x1, y1, x2, y2, color });
                }
            }
            if let Some((x, y)) = home.filter(|_| !small).and_then(|(lon, lat)| place(lon, lat)) {
                ctx.print(x, y, "•".fg(t.text).bold());
            }
            if let Some((x, y)) = station.and_then(|(lon, lat)| place(lon, lat)) {
                ctx.print(x, y, "●".fg(t.matched).bold());
            }
        });
    frame.render_widget(canvas, area);
}

/// `Good evening   pick a station to start`. With `with_place` (there's no map), your
/// city, its time and weather on the right.
fn draw_greeting(frame: &mut Frame, row: Rect, state: &State, t: &Theme, with_place: bool) {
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
fn draw_favorite_chips(frame: &mut Frame, row: Rect, state: &mut State, t: &Theme) {
    if state.favorites.is_empty() {
        let line =
            Line::from(vec!["★ ".fg(t.star), "Your favorites show here: select a station and press f.".fg(t.dim)]);
        frame.render_widget(Paragraph::new(truncate(line, usize::from(row.width))), row);
        return;
    }
    frame.render_widget(Paragraph::new("★".fg(t.star)), row);
    let chip = Style::new().bg(t.selection);
    let shown = state.favorites.len().min(9);
    let mut x = row.x + 2;
    for (i, station) in state.favorites.iter().take(shown).enumerate() {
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

/// The station's name in big letters, in the style chosen (`T`), in a box `width`
/// columns wide: its rows, cut short with "…" when it's long. None in the plain style,
/// or if the font hasn't its letters.
fn big_name(state: &State, width: u16) -> Option<Vec<String>> {
    let name = state.now.as_ref()?.station.display_name();
    let inner = width.saturating_sub(2 + 2 * panel_padding(width));
    bigtext::render(name, inner.saturating_sub(BIG_STAR_GAP + 1), state.title_style)
}

/// The columns between big letters and the ☆ after them.
const BIG_STAR_GAP: u16 = 2;

/// The station's name in plain letters, and the ☆ after it.
fn draw_name(frame: &mut Frame, row: Rect, state: &mut State, t: &Theme) {
    let Some(now) = &state.now else { return };
    let name = now.station.display_name().to_string();
    let name = if now.playback == Playback::Stopped { name.fg(t.dim) } else { name.fg(t.text).bold() };
    let name = truncate(Line::from(name), usize::from(row.width.saturating_sub(2)));
    let width = name.width() as u16;
    frame.render_widget(Paragraph::new(name), Rect { width, ..row });
    state.hits.name = Rect { width, ..row };
    draw_star(frame, Rect { x: row.x + width + 1, width: 1, ..row }.intersection(row), state, t);
}

/// The station's name in big letters (from [`big_name`]), and a small ☆ after them, at
/// the top. A click on the letters changes their style.
fn draw_big_name(frame: &mut Frame, area: Rect, state: &mut State, t: &Theme, letters: Vec<String>) {
    let Some(now) = &state.now else { return };
    let color = if now.playback == Playback::Stopped { t.dim } else { t.text };
    let width = letters.first().map_or(0, |row| row.width() as u16).min(area.width);
    let lines: Vec<Line> = letters.into_iter().map(|row| Line::from(row.fg(color))).collect();
    frame.render_widget(Paragraph::new(lines), area);
    state.hits.name = Rect { width, ..area };
    draw_star(
        frame,
        Rect { x: area.x + width + BIG_STAR_GAP, width: 1, height: 1, ..area }.intersection(area),
        state,
        t,
    );
}

/// `its · tags` under the name, as many as fit. A click on a tag lists the stations
/// with it.
fn draw_tags(frame: &mut Frame, row: Rect, state: &mut State, t: &Theme) {
    let Some(now) = &state.now else { return };
    let mut spans = Vec::new();
    let mut tags = Vec::new();
    let mut x = 0;
    for (i, tag) in now.station.tag_list().enumerate() {
        let gap = if i == 0 { 0 } else { 3 }; // " · "
        let width = tag.width() as u16;
        if x + gap + width > row.width {
            break;
        }
        if gap > 0 {
            spans.push(" · ".fg(t.dim));
        }
        tags.push((Rect { x: row.x + x + gap, width, ..row }, Button::Tag(i)));
        spans.push(tag.fg(t.dim));
        x += gap + width;
    }
    frame.render_widget(Paragraph::new(Line::from(spans)), row);
    state.hits.buttons.extend(tags);
}

/// The ☆ after the station's name, ★ once it's a favorite: a button that adds it to
/// favorites or takes it out.
fn draw_star(frame: &mut Frame, at: Rect, state: &mut State, t: &Theme) {
    let Some(now) = &state.now else { return };
    if at.is_empty() {
        return;
    }
    let star = if state.is_favorite(&now.station.stationuuid) { "★".fg(t.star) } else { "☆".fg(t.dim) };
    frame.render_widget(Paragraph::new(star), at);
    state.hits.buttons.push((at, Button::Favorite));
}

/// `▶ LIVE  01:51`: what's happening and how long it has played, like a classic
/// player's display. With `with_place` (there's no map), where the station is, the time
/// there and the weather on the right.
fn draw_live(frame: &mut Frame, row: Rect, state: &State, t: &Theme, with_place: bool) {
    let Some(now) = &state.now else { return };
    let mut spans: Vec<Span<'static>> = match &now.playback {
        Playback::Playing => vec!["▶ ".fg(t.accent), "LIVE".fg(t.accent).bold()],
        Playback::Connecting => vec![spinner(state).fg(t.accent), " Connecting".fg(t.dim)],
        Playback::Buffering => vec![spinner(state).fg(t.accent), " Buffering".fg(t.dim)],
        Playback::Reconnecting { attempt, of } => {
            vec![spinner(state).fg(t.accent), format!(" Reconnecting ({attempt}/{of})").fg(t.dim)]
        }
        Playback::Stopped => vec!["❚❚ Paused".fg(t.dim)],
        Playback::Failed(error) => vec!["✗ ".fg(t.error), error.clone().fg(t.error)],
    };
    let shows_time = !matches!(now.playback, Playback::Connecting | Playback::Failed(_));
    if shows_time && let Some(elapsed) = now.elapsed(Instant::now()) {
        let time = elapsed_label(elapsed);
        spans.push("  ".into());
        spans.push(if now.playback == Playback::Playing { time.fg(t.text).bold() } else { time.fg(t.dim) });
    }
    let left = Line::from(spans);
    let room = usize::from(row.width).saturating_sub(left.width() + 4);
    if let Some(place) = with_place.then(|| place_line(state, t, room)).flatten() {
        let width = place.width() as u16;
        frame.render_widget(Paragraph::new(place), Rect { x: row.right() - width, width, ..row });
    }
    let width = row.width.min(left.width() as u16);
    frame.render_widget(Paragraph::new(truncate(left, usize::from(row.width))), Rect { width, ..row });
}

/// `01:51`, or `1:02:33` after an hour.
fn elapsed_label(elapsed: Duration) -> String {
    let seconds = elapsed.as_secs();
    let (hours, minutes, seconds) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    if hours > 0 { format!("{hours}:{minutes:02}:{seconds:02}") } else { format!("{minutes:02}:{seconds:02}") }
}

/// `♪ Song title  ♡` on the left, scrolling when it's too long: click the heart (or
/// press L) to like the song. The format on the right.
fn draw_song(frame: &mut Frame, row: Rect, state: &mut State, t: &Theme) {
    let Some(now) = &state.now else { return };
    let format = format_line(now, &state.ffmpeg, t);
    let beside = usize::from(row.width).saturating_sub(format.width() + 4);
    let (room, with_format) =
        if format.width() > 0 && beside >= 16 { (beside, true) } else { (usize::from(row.width), false) };
    let mut heart = None;
    if let Some(title) = now.title.as_ref().filter(|_| now.playback == Playback::Playing) {
        // "♪ " before the title, "  ♡" after it.
        let song = marquee(title, room.saturating_sub(5), now.title_since.elapsed());
        let mark = if state.is_liked(title) { "♥".fg(t.star) } else { "♡".fg(t.dim) };
        let heart_x = row.x + 2 + song.width() as u16 + 2;
        let line = Line::from(vec!["♪ ".fg(t.accent), song.fg(t.text), "  ".into(), mark]);
        frame.render_widget(Paragraph::new(line), Rect { width: room as u16, ..row });
        if heart_x < row.x + room as u16 {
            heart = Some(Rect { x: heart_x, width: 1, ..row });
        }
    }
    if with_format {
        let width = format.width() as u16;
        frame.render_widget(Paragraph::new(format), Rect { x: row.right() - width, width, ..row });
    }
    if let Some(heart) = heart {
        state.hits.buttons.push((heart, Button::Like));
    }
}

/// Previous, Pause (or Play) and Next, the main one in the middle; the volume, a line
/// that fills up, on the right. Before anything plays: Play, for the station you played
/// last.
fn draw_controls(frame: &mut Frame, row: Rect, state: &mut State, t: &Theme, with_volume: bool) {
    let bar = row.right().saturating_sub(row.x + BUTTONS_WIDTH + 4 + VOLUME_LABEL).min(VOLUME_BAR);
    let mut left_end = row.right();
    if with_volume && bar >= VOLUME_MIN {
        let start = row.right() - (VOLUME_LABEL + bar);
        draw_volume_bar(frame, Rect { x: start, width: VOLUME_LABEL + bar, ..row }, state, t);
        left_end = start.saturating_sub(4);
    }

    let secondary = Style::new().fg(t.text).bg(t.selection);
    let primary = Style::new().fg(t.on_accent).bg(t.accent).bold();
    let buttons: Vec<(&str, Style, Button)> = match &state.now {
        Some(now) => {
            let play = if now.playback.is_active() { " ❚❚ Pause " } else { "  ▶ Play  " };
            vec![
                (" |◀ ", secondary, Button::Previous),
                (play, primary, Button::Play),
                (" ▶| ", secondary, Button::Next),
            ]
        }
        None if !state.recent.is_empty() => vec![("  ▶ Play  ", primary, Button::Play)],
        None => Vec::new(),
    };
    let mut x = row.x;
    for (label, style, button) in buttons {
        let width = label.width() as u16;
        if x + width > row.right() {
            break;
        }
        let area = Rect { x, width, ..row };
        frame.render_widget(Paragraph::new(Span::styled(label, style)), area);
        state.hits.buttons.push((area, button));
        x += width + 1;
    }
    // Which station Play plays, before anything has.
    if state.now.is_none()
        && let Some(last) = state.recent.first()
    {
        let x = x + 1;
        let room = usize::from(left_end.saturating_sub(x));
        let name = truncate(Line::from(last.display_name().to_string().fg(t.dim)), room);
        let width = name.width() as u16;
        frame.render_widget(Paragraph::new(name), Rect { x, width, ..row });
    }
}

/// The columns `vol ` and ` 100%` take around the volume's line.
const VOLUME_LABEL: u16 = 4 + 5;

/// The volume on a row of its own, across the player: a narrow window's.
fn draw_volume(frame: &mut Frame, row: Rect, state: &mut State, t: &Theme) {
    if row.width >= VOLUME_LABEL + VOLUME_MIN {
        draw_volume_bar(frame, row, state, t);
    }
}

/// `vol ━━━━━━━━━━━━──────── 60%` across `area`: a line that fills up. A click on the
/// line sets it.
fn draw_volume_bar(frame: &mut Frame, area: Rect, state: &mut State, t: &Theme) {
    let bar = area.width.saturating_sub(VOLUME_LABEL);
    let filled = (state.volume * f32::from(bar)).round() as u16;
    let volume = Line::from(vec![
        "vol ".fg(t.dim),
        "━".repeat(usize::from(filled)).fg(t.accent),
        "─".repeat(usize::from(bar - filled)).fg(t.border),
        format!(" {:>3}%", (state.volume * 100.0).round() as u32).fg(t.dim),
    ]);
    frame.render_widget(Paragraph::new(volume), area);
    state.hits.volume = Rect { x: area.x + 4, width: bar, ..area };
}

/// `MP3 · 320 kbps`: the codec and the bitrate, and a nudge when it needs ffmpeg.
fn format_line(now: &NowPlaying, ffmpeg: &Ffmpeg, t: &Theme) -> Line<'static> {
    let station = &now.station;
    let codec = Some(station.codec.trim())
        .filter(|codec| !codec.is_empty() && *codec != "UNKNOWN")
        .or_else(|| now.format.as_deref().and_then(|format| format.split(" · ").next()))
        .map(str::to_string);
    let rate = if station.quality() == LOSSLESS {
        Some("lossless".to_string())
    } else {
        (station.bitrate > 0).then(|| format!("{} kbps", station.kbps()))
    };
    let mut spans = vec![[codec, rate].into_iter().flatten().collect::<Vec<_>>().join(" · ").fg(t.dim)];
    if now.muffled {
        let why = if matches!(ffmpeg, Ffmpeg::Downloading(_)) { "until ffmpeg is ready" } else { "without ffmpeg" };
        spans.push(format!("  muffled {why}").fg(t.warn));
    }
    Line::from(spans)
}

/// Equalizer bars in `area`, from its left edge: `bar` columns wide, `gap` apart and
/// at most `most` of them, graded in the theme's colours, with marks that hold recent
/// peaks. Returns where they are.
fn draw_bars(frame: &mut Frame, area: Rect, state: &mut State, t: &Theme, bar: u16, gap: u16, most: usize) -> Rect {
    let rows = usize::from(area.height);
    let count = usize::from((area.width + gap) / (bar + gap)).min(most);
    if rows == 0 || count < 4 {
        return Rect::default();
    }
    state.eq_bars = count;
    let step = usize::from(bar + gap);
    let used = (count * step) as u16 - gap;
    let left = area.x;
    let bottom = area.bottom() - 1;
    let buffer = frame.buffer_mut();
    for (i, (level, peak)) in state.meter.bars(count).into_iter().enumerate() {
        let x = left + (i * step) as u16;
        let top = (level * (rows * 8) as f32).round() as usize;
        let peak = (peak * (rows * 8) as f32).round() as usize;
        for row in 0..rows {
            let fill = top.saturating_sub(row * 8).min(8);
            let peak_here = peak > top + 2 && peak > row * 8 && peak <= (row + 1) * 8;
            let (symbol, color) = if fill > 0 {
                (BLOCKS[fill], t.equalizer((row as f32 + 0.5) / rows as f32))
            } else if peak_here {
                (if peak - row * 8 >= 5 { "▔" } else { "▁" }, t.peak)
            } else if row == 0 {
                ("▁", t.border)
            } else {
                continue;
            };
            for dx in 0..bar {
                if let Some(cell) = buffer.cell_mut((x + dx, bottom - row as u16)) {
                    cell.set_symbol(symbol).set_fg(color);
                }
            }
        }
    }
    Rect { width: used, ..area }
}

fn draw_hints(frame: &mut Frame, area: Rect, state: &mut State, t: &Theme) {
    let width = usize::from(area.width);
    // Messages sit on the right, so the hints stay where they are.
    let message = state
        .message
        .as_ref()
        .map(|(message, _)| truncate(Line::from(message.clone().fg(t.accent)), width.saturating_sub(2)));
    let message_width = message.as_ref().map_or(0, |message| message.width() + 1);

    let focused = state.focused();
    let keys: &[(&str, &str)] = if state.search_active {
        &[("type", "search"), ("#tag", "tags"), ("⏎", "done"), ("esc", "close"), ("↑↓", "move")]
    } else if focused.is_some_and(|column| column.source.is_favorites()) {
        &[
            ("⏎", "play"),
            ("f", "remove"),
            ("J/K", "reorder"),
            ("u", "undo"),
            ("space", "pause"),
            ("n/p", "next"),
            ("/", "search"),
            ("?", "help"),
            ("q", "quit"),
        ]
    } else if focused.is_some_and(|column| column.source == Source::Played) {
        &[
            ("⏎", "open the song"),
            ("L", "like"),
            ("tab", "next"),
            ("esc", "back"),
            ("space", "pause"),
            ("?", "help"),
            ("q", "quit"),
        ]
    } else if focused.is_some_and(|column| column.source == Source::Similar) {
        &[
            ("⏎", "play"),
            ("f", "favorite"),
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
            ("u", "undo"),
            ("space", "pause"),
            ("/", "search"),
            ("?", "help"),
            ("q", "quit"),
        ]
    } else if focused.is_some_and(Column::lists_stations) {
        &[
            ("⏎", "play"),
            ("f", "favorite"),
            ("←→", "columns"),
            ("s", "sort"),
            ("space", "pause"),
            ("n/p", "next"),
            ("/", "search"),
            ("?", "help"),
            ("q", "quit"),
        ]
    } else {
        &[("↑↓", "move"), ("→", "open"), ("1-9", "favorites"), ("/", "search"), ("?", "help"), ("q", "quit")]
    };
    let room = width.saturating_sub(message_width + 2);
    let (line, spots) = key_hints(keys, room, INDENT, t);
    frame.render_widget(Paragraph::new(line), area);
    clickable(&mut state.hits.keys, area, spots);
    if let Some(message) = message {
        let message_area =
            Rect { x: area.right().saturating_sub(message_width as u16), width: message_width as u16, ..area };
        frame.render_widget(Paragraph::new(message), message_area.intersection(area));
    }
}

/// `↑↓ move   ⏎ play   …` after `indent`, leaving out whole hints that don't fit in
/// `width`; and where their keys are, from the line's start, so they can be clicked:
/// each key in a hint (`J` and `K` in `J/K reorder`), then the whole hint, for its first.
fn key_hints(
    keys: &[(&str, &str)],
    width: usize,
    indent: &'static str,
    t: &Theme,
) -> (Line<'static>, Vec<(u16, u16, KeyCode)>) {
    let mut spans = vec![Span::raw(indent)];
    let mut used = indent.width();
    let mut spots = Vec::new();
    for (key, label) in keys {
        let hint_width = key.width() + label.width() + 4;
        if used + hint_width > width.saturating_add(3) {
            break; // the trailing gap may hang off the edge
        }
        let keys_here = label_keys(key);
        spots.extend(keys_here.iter().map(|&(x, width, code)| (used as u16 + x, width, code)));
        if let Some(&(_, _, code)) = keys_here.first() {
            spots.push((used as u16, (key.width() + 1 + label.width()) as u16, code));
        }
        used += hint_width;
        spans.push(key.to_string().fg(t.accent));
        spans.push(format!(" {label}   ").fg(t.dim));
    }
    (Line::from(spans), spots)
}

/// The keys a key's label stands for, and where each is in it, in columns: `"J/K"` is J
/// at 0 and K at 2, `"⏎"` Enter, `"space"` the space bar. Labels that aren't keys
/// (`1–9`, `#tag`, `type`) give none.
fn label_keys(label: &str) -> Vec<(u16, u16, KeyCode)> {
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
fn clickable(keys: &mut Vec<(Rect, KeyCode)>, row: Rect, spots: Vec<(u16, u16, KeyCode)>) {
    for (x, width, code) in spots {
        let area = Rect { x: row.x.saturating_add(x), width, height: 1, ..row }.intersection(row);
        if !area.is_empty() {
            keys.push((area, code));
        }
    }
}

fn popup_block(title: &str, t: &Theme) -> Block<'static> {
    let mut block = Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(Style::new().fg(t.accent))
        .padding(Padding::horizontal(1))
        .title(Line::from(format!(" {title} ").fg(t.accent).bold()));
    if let Some(background) = t.background {
        block = block.style(Style::new().bg(background).fg(t.text));
    }
    block
}

fn draw_ffmpeg_popup(frame: &mut Frame, state: &mut State, t: &Theme) {
    let Some(popup) = &state.popup else { return };
    let mut lines = vec![
        Line::from(vec![
            popup.station.display_name().to_string().bold(),
            format!(" streams {}, which needs ffmpeg.", popup.format).into(),
        ]),
        Line::from("ffmpeg is a free audio tool. With it, every station plays.".fg(t.dim)),
        Line::default(),
    ];
    let mut keys = Vec::new();
    match &state.ffmpeg {
        Ffmpeg::Downloading(percent) => {
            lines.push(Line::from(format!("Downloading it: {percent}%. The station plays as soon as it's ready.")));
        }
        Ffmpeg::Missing(why) if radio_audio::download::available() => {
            lines.push(Line::from(format!("Couldn't download it: {why}").fg(t.warn)));
            keys.push(("r", "try again"));
        }
        Ffmpeg::Missing(_) => {
            lines.push(Line::from("Install it from".fg(t.dim)));
            lines.push(Line::from(vec!["   ".into(), radio_audio::ffmpeg::DOWNLOAD_PAGE.fg(t.accent)]));
        }
        Ffmpeg::Ready => lines.push(Line::from("It's ready.")),
    }
    lines.push(Line::default());
    keys.push(("esc", "close"));
    // The keys on the last row, where they can be clicked.
    let (hints, spots) = key_hints(&keys, usize::MAX, "", t);
    // As wide as the longest line, if the screen is; long lines wrap on narrow screens.
    let longest = lines.iter().chain([&hints]).map(Line::width).max().unwrap_or(0) as u16;
    let width = (longest + 4).max(40).min(frame.area().width.saturating_sub(2)); // borders + padding
    let inner_width = usize::from(width.saturating_sub(4)).max(1);
    let text_height = lines.iter().map(|line| line.width().max(1).div_ceil(inner_width)).sum::<usize>() as u16;
    let area = centered(frame.area(), width, text_height + 1 + 2);
    frame.render_widget(Clear, area);
    let block = popup_block("ffmpeg needed", t);
    let inner = block.inner(area);
    frame.render_widget(block, area);
    let [text, keys_row] = Layout::vertical([Constraint::Fill(1), Constraint::Length(1)]).areas(inner);
    frame.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), text);
    frame.render_widget(Paragraph::new(hints), keys_row);
    clickable(&mut state.hits.overlay_keys, keys_row, spots);
}

/// Every key in the help can be clicked, as if pressed (see [`State::on_mouse`]).
/// The menu `o` opens: the song, and where to look it up. Each service can be clicked.
fn draw_song_menu(frame: &mut Frame, state: &mut State, t: &Theme) {
    let Some(title) = state.song_menu.clone() else { return };
    let keys: Vec<(String, &str)> = Service::ALL
        .iter()
        .map(|service| (service.key().to_string(), service.name()))
        .chain([("esc".to_string(), "close")])
        .collect();
    let keys: Vec<(&str, &str)> = keys.iter().map(|(key, what)| (key.as_str(), *what)).collect();
    let (hints, spots) = key_hints(&keys, usize::MAX, "", t);
    let width = (title.width().max(hints.width()) as u16 + 4).max(40).min(frame.area().width.saturating_sub(2));
    let area = centered(frame.area(), width, 5);
    frame.render_widget(Clear, area);
    let block = popup_block("Look the song up on", t);
    let inner = block.inner(area);
    frame.render_widget(block, area);
    let [name, _, keys_row] = Layout::vertical([Constraint::Length(1); 3]).areas(inner);
    frame.render_widget(Paragraph::new(truncate(Line::from(title.fg(t.text).bold()), usize::from(name.width))), name);
    frame.render_widget(Paragraph::new(hints), keys_row);
    clickable(&mut state.hits.overlay_keys, keys_row, spots);
}

fn draw_help(frame: &mut Frame, state: &mut State, t: &Theme) {
    type HelpLine = (Line<'static>, &'static str);
    let heading = |text: &str| -> HelpLine { (Line::from(text.to_string().fg(t.accent).bold()), "") };
    let key = |key: &'static str, what: String| -> HelpLine {
        (Line::from(vec![format!("{key:<10}").fg(t.accent), what.into()]), key)
    };
    let note = |text: &str| -> HelpLine { (Line::from(text.to_string().fg(t.dim)), "") };
    let blank = || -> HelpLine { (Line::default(), "") };
    let left = vec![
        heading("Play"),
        key("⏎", "play the station".into()),
        key("space", "pause / play".into()),
        key("n  p", "next, previous".into()),
        key("+ −", "volume".into()),
        key("1 – 9", "play favorite 1–9".into()),
        blank(),
        heading("Favorites and songs"),
        key("f", "add / remove".into()),
        key("J K", "move down / up".into()),
        key("L", "like the song / unlike".into()),
        key("o", "open in Spotify, YouTube…".into()),
        key("u", "undo a removal".into()),
    ];
    let mouse = vec![
        blank(),
        heading("Mouse"),
        note("click to select, again to play"),
        note("☆ to favorite, ♡ to like the song"),
        note("‹ in a list's title to go back"),
        note("the globe, to fold or open it"),
        note("a tag under the name: its stations"),
        note("click any key, here or at the bottom"),
        note("wheel: scroll; on the player, volume"),
    ];
    let right = vec![
        heading("Browse"),
        key("↑↓  j k", "move".into()),
        key("←→  h l", "columns".into()),
        key("PgUp PgDn", "a page".into()),
        key("g  G", "top, bottom".into()),
        key("s", format!("sort: {}", state.sort.label(&Source::Library))),
        key("b", format!("best stream only: {}", if state.best_streams { "on" } else { "off" })),
        key("/", "search, #tag by tag".into()),
        key("tab", "the boxes under the lists".into()),
        key("esc", "clear the search".into()),
        blank(),
        heading("Look"),
        key("e", format!("equalizer: {}", state.eq_style.label())),
        key("T", format!("title: {}", state.title_style.label())),
        key("m", "fold / open the globe".into()),
        key("M", format!("globe: {}", state.map_style.label())),
        key("t", format!("theme: {}", t.name)),
        key("?", "this help".into()),
        key("q", "quit".into()),
    ];
    let count = state
        .index
        .as_ref()
        .map_or_else(|| "Stations".to_string(), |index| format!("{} stations", thousands(index.len())));
    let ffmpeg = match &state.ffmpeg {
        Ffmpeg::Ready => "ffmpeg ✓".fg(t.dim),
        Ffmpeg::Downloading(percent) => format!("ffmpeg ↓ {percent}% (downloading)").fg(t.dim),
        Ffmpeg::Missing(_) => "ffmpeg ✗ (some stations won't play)".fg(t.warn),
    };
    let source = format!("{count} from radio-browser.info");
    let narrow = frame.area().width < 36 * 2 + 6;
    // One line in two columns; in one, two lines, so it isn't cut off.
    let mut footer = if narrow {
        vec![Line::from(ffmpeg), Line::from(format!("{count}: radio-browser.info").fg(t.dim))]
    } else {
        vec![Line::from(vec![ffmpeg, format!(" · {source}").fg(t.dim)])]
    };
    if state.config.weather {
        footer.push(Line::from("Weather: open-meteo.com (CC BY 4.0)".fg(t.dim)));
        footer.push(Line::from("Towns: © OpenStreetMap contributors".fg(t.dim)));
    }
    footer.push(Line::from(vec!["esc".fg(t.accent), " close".fg(t.dim)]));
    let keys = &mut state.hits.overlay_keys;
    let column_width = 36;
    let screen = frame.area();
    // Too narrow for two columns: one. When it's too short as well, the mouse notes
    // make way, then the credits.
    if narrow {
        let room = usize::from(screen.height.saturating_sub(2));
        let keys_only = left.len() + 1 + right.len() + 1;
        let mut lines = left;
        if keys_only + mouse.len() + footer.len() <= room {
            lines.extend(mouse);
        }
        if lines.len() + 1 + right.len() + 1 + footer.len() > room {
            footer.drain(..footer.len() - 1); // "esc close" stays
        }
        lines.push(blank());
        lines.extend(right);
        lines.push(blank());
        lines.extend(footer.into_iter().map(|line| (line, "")));
        let area = centered(screen, column_width + 4, lines.len() as u16 + 2);
        frame.render_widget(Clear, area);
        let block = popup_block("term.fm · keys", t);
        let inner = block.inner(area);
        frame.render_widget(block, area);
        help_column(frame, inner, lines, keys);
        return;
    }
    let left: Vec<HelpLine> = left.into_iter().chain(mouse).collect();
    let height = left.len().max(right.len()) as u16 + 1 + footer.len() as u16 + 2;
    let area = centered(frame.area(), column_width * 2 + 4, height);
    frame.render_widget(Clear, area);
    let block = popup_block("term.fm · keys", t);
    let inner = block.inner(area);
    frame.render_widget(block, area);
    let [columns, _, footer_area] =
        Layout::vertical([Constraint::Fill(1), Constraint::Length(1), Constraint::Length(footer.len() as u16)])
            .areas(inner);
    let [left_area, right_area] = Layout::horizontal([Constraint::Fill(1), Constraint::Fill(1)]).areas(columns);
    help_column(frame, left_area, left, keys);
    help_column(frame, right_area, right, keys);
    frame.render_widget(Paragraph::new(footer), footer_area);
}

/// A column of the help, its keys clickable: each key, and the whole line for the first.
fn help_column(
    frame: &mut Frame,
    area: Rect,
    lines: Vec<(Line<'static>, &'static str)>,
    keys: &mut Vec<(Rect, KeyCode)>,
) {
    for (i, (_, label)) in lines.iter().enumerate() {
        let row = Rect { y: area.y + i as u16, height: 1, ..area }.intersection(area);
        let spots = label_keys(label);
        if row.is_empty() || spots.is_empty() {
            continue;
        }
        let first = spots[0].2;
        clickable(keys, row, spots);
        clickable(keys, row, vec![(0, row.width, first)]);
    }
    frame.render_widget(Paragraph::new(lines.into_iter().map(|(line, _)| line).collect::<Vec<_>>()), area);
}

fn centered(area: Rect, width: u16, height: u16) -> Rect {
    let width = width.min(area.width.saturating_sub(2));
    let height = height.min(area.height);
    Rect { x: area.x + (area.width - width) / 2, y: area.y + (area.height - height) / 2, width, height }
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use radio_audio::Event;
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;
    use ratatui::buffer::Buffer;
    use ratatui::crossterm::event::{KeyCode, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};

    use super::*;
    use crate::state::Command;

    /// Longer than a double-click.
    const DOUBLE_CLICK_GAP: Duration = Duration::from_secs(1);
    use crate::state::tests::{key, loaded, names, play_command, sample_index, station};
    use crate::store::Settings;
    use crate::theme::{Depth, Palette};

    fn render(state: &mut State, width: u16, height: u16) -> Buffer {
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        terminal.draw(|frame| draw(frame, state)).unwrap();
        terminal.backend().buffer().clone()
    }

    fn text_of(buffer: &Buffer) -> String {
        let area = buffer.area;
        (0..area.height)
            .map(|y| (0..area.width).map(|x| buffer[(x, y)].symbol()).collect::<String>().trim_end().to_string())
            .collect::<Vec<_>>()
            .join("\n")
    }

    fn screen(state: &mut State, width: u16, height: u16) -> String {
        text_of(&render(state, width, height))
    }

    /// Where `text` is on screen (column, row).
    fn find(text: &str, needle: &str) -> (u16, u16) {
        for (y, line) in text.lines().enumerate() {
            if let Some(byte) = line.find(needle) {
                return (line[..byte].chars().count() as u16, y as u16);
            }
        }
        panic!("{needle:?} not on screen:\n{text}");
    }

    fn click(state: &mut State, (x, y): (u16, u16), now: Instant) -> Vec<Command> {
        let event = MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column: x,
            row: y,
            modifiers: KeyModifiers::NONE,
        };
        state.on_mouse(event, now)
    }

    fn browsing() -> State {
        let mut state = loaded();
        state.ffmpeg = Ffmpeg::Missing("not installed".into());
        state.on_index(sample_index());
        state
    }

    fn playing(state: &mut State) {
        let now = Instant::now();
        state.on_key(key(KeyCode::Enter), now);
        state.on_engine(Event::Playing {
            decoder: radio_audio::engine::DecoderKind::Native,
            format: "MP3 · 44.1 kHz · stereo".into(),
        });
        state.on_engine(Event::Title("Clinic - Energies".into()));
    }

    #[test]
    fn draws_the_main_screen() {
        let mut state = browsing();
        let now = Instant::now();
        state.on_key(key(KeyCode::Char('f')), now);
        state.on_key(key(KeyCode::Down), now);
        playing(&mut state);
        render(&mut state, 130, 40); // learns how many bars fit
        let bars = state.eq_bars;
        state.on_spectrum(Some(&vec![0.2; bars]), 0.03);
        state.now.as_mut().unwrap().started = Instant::now().checked_sub(Duration::from_secs(111));
        state.message = None;
        let text = screen(&mut state, 130, 40);
        println!("{text}");
        let header = text.lines().next().unwrap();
        assert!(
            header.starts_with(" ◉ term.fm") && header.ends_with(" ffmpeg ✗ · 00:00"),
            "the clock, and a warning: {header}"
        );
        let letters = bigtext::render("Kamakura Wave", 200, bigtext::Style::Pixel).unwrap();
        let (x, y) = find(&text, letters[1].trim_end());
        let before: String = text.lines().nth(usize::from(y)).unwrap().chars().take(usize::from(x)).collect();
        assert_eq!(before.trim_matches(['│', ' ']), "", "nothing before the big letters: {before}");
        let tags = text.lines().nth(usize::from(y) + 2).unwrap().split("││").next().unwrap().trim_matches(['│', ' ']);
        assert!(text.contains(&format!("{}  ☆", letters[0])), "a small star after the name, at the top: {text}");
        assert!(
            tags.starts_with("ambient") && !tags.contains('☆'),
            "the name in big letters, its tags under it: {tags}"
        );
        assert!(text.contains("▶ LIVE  01:51"), "live, and how long it has played");
        assert!(
            text.contains("♪ Clinic - Energies  ♡") && text.contains("MP3 · 70 kbps   │"),
            "the song, ♡ to like it; the format on the right"
        );
        let controls = text.lines().find(|line| line.contains("|◀")).unwrap();
        assert!(controls.contains("│    |◀   ❚❚ Pause   ▶|   "), "the buttons on the left: {controls}");
        assert!(
            controls.contains("vol ━━━━━━━━━━━━────────  60%   ││"),
            "the volume on the right, a line that fills up"
        );
        assert!(bars > 60 && text.contains(&"▃".repeat(bars)), "the small equalizer, across the player");
        assert!(text.contains("★ Berlin Jazz"), "favorites are starred");
        assert!(text.contains("│▌ ☆ ▶ Kamakura"), "the selection bar, then some room");
        let header = text.lines().next().unwrap();
        assert!(header.contains("4 stations · ffmpeg"), "the station count and ffmpeg in the header: {header}");
        assert!(text.contains("   / search stations   #tag for tags"));

        let narrow = screen(&mut state, 60, 24);
        println!("{narrow}");
        assert!(narrow.contains("vol ━━━━━━━━━━━") && narrow.contains("♪ Clinic - Energies"));
    }

    #[test]
    fn shows_how_long_it_has_played() {
        assert_eq!(elapsed_label(Duration::from_secs(111)), "01:51");
        assert_eq!(elapsed_label(Duration::from_secs(3753)), "1:02:33");
        let mut state = browsing();
        playing(&mut state);
        state.now.as_mut().unwrap().started = Instant::now().checked_sub(Duration::from_secs(111));
        state.on_key(key(KeyCode::Char(' ')), Instant::now()); // pause
        let later = Instant::now() + Duration::from_secs(60);
        assert_eq!(state.now.as_ref().unwrap().elapsed(later).map(|time| time.as_secs()), Some(111), "the clock stops");
        let text = screen(&mut state, 130, 30);
        assert!(text.contains("❚❚ Paused  01:51") && text.contains("▶ Play"), "{text}");
        state.on_key(key(KeyCode::Char(' ')), Instant::now()); // play: live again, from now
        assert_eq!(state.now.as_ref().unwrap().elapsed(later), None, "starts again with the sound");
    }

    #[test]
    fn scrolls_long_titles() {
        let title = "Artist – A very long song title";
        assert_eq!(marquee(title, 40, Duration::ZERO), title, "fits: stays put");
        assert_eq!(marquee(title, 10, Duration::ZERO), "Artist – A", "starts at the start");
        assert_eq!(marquee(title, 10, MARQUEE_PAUSE + Duration::from_millis(1400)), "– A very l", "moved 7 along");
        let round = Duration::from_secs_f64((title.chars().count() + MARQUEE_GAP.len()) as f64 / MARQUEE_SPEED);
        assert_eq!(marquee(title, 10, MARQUEE_PAUSE + round), "Artist – A", "and round again");
    }

    #[test]
    fn highlights_search_matches() {
        let mut state = browsing();
        let now = Instant::now();
        state.on_key(key(KeyCode::Char('/')), now);
        "tkjz".chars().for_each(|c| _ = state.on_key(key(KeyCode::Char(c)), now));
        state.on_tick(now + crate::state::LOCAL_SEARCH_DELAY);
        let buffer = render(&mut state, 130, 16);
        let (x, y) = find(&text_of(&buffer), "Tokyo Jazz");
        let matched = state.theme.matched;
        assert_eq!(buffer[(x, y)].fg, matched, "T matches");
        assert_ne!(buffer[(x + 1, y)].fg, matched, "o doesn't");
        assert_eq!(buffer[(x + 2, y)].fg, matched, "k matches");
    }

    #[test]
    fn big_equalizer_help_and_themes() {
        let mut state = browsing();
        playing(&mut state);
        let settings =
            Settings { theme: Some("classic".into()), equalizer: equalizer::Style::Big, ..Settings::default() };
        state.apply_settings(&settings, Palette::builtin(), Depth::TrueColor);
        render(&mut state, 130, 40); // learns how many bars fit
        let bars = state.eq_bars;
        assert!(bars >= 12 && state.hits.equalizer.height == EQ_BIG_ROWS, "{:?}", state.hits.equalizer);
        let levels: Vec<f32> = (0..bars).map(|i| i as f32 / bars as f32).collect();
        state.on_spectrum(Some(&levels), 0.03);
        let buffer = render(&mut state, 130, 40);
        let text = text_of(&buffer);
        println!("{text}");
        assert!(text.contains("██ ██"), "tall bars");
        assert_eq!(buffer[(0, 0)].bg, Color::Rgb(14, 14, 22), "the classic theme paints its background");

        state.on_key(key(KeyCode::Char('?')), Instant::now());
        let text = screen(&mut state, 130, 24);
        println!("{text}");
        assert!(text.contains("term.fm · keys"));
        assert!(text.contains("theme: Classic") && text.contains("equalizer: big"));

        // 256-colour terminals get only indexed colours.
        state.apply_settings(&Settings::default(), Palette::builtin(), Depth::Ansi256);
        let buffer = render(&mut state, 130, 24);
        assert!(
            buffer
                .content()
                .iter()
                .all(|cell| !matches!(cell.fg, Color::Rgb(..)) && !matches!(cell.bg, Color::Rgb(..)))
        );
    }

    #[test]
    fn clicks_select_play_and_star() {
        let mut state = browsing();
        let now = Instant::now();
        let text = screen(&mut state, 130, 16);

        let tokyo = find(&text, "Tokyo Jazz");
        assert!(play_command(&click(&mut state, tokyo, now)).is_none(), "first click selects");
        assert_eq!(state.selected_station().unwrap().name, "Tokyo Jazz");
        let later = now + std::time::Duration::from_secs(2);
        assert_eq!(play_command(&click(&mut state, tokyo, later)), Some("Tokyo Jazz"), "clicking it again plays");

        let star = (tokyo.0 - 2, tokyo.1);
        let text = screen(&mut state, 130, 16);
        assert_eq!(click(&mut state, star, later), vec![Command::SaveFavorites]);
        assert!(state.is_favorite("Tokyo Jazz"));
        assert!(screen(&mut state, 130, 16).contains("★ ▶ Tokyo Jazz") || text.contains("Tokyo"));

        // Clicking Countries in the Library opens it in the next column.
        let countries = find(&screen(&mut state, 130, 16), "Countries");
        click(&mut state, countries, later);
        assert_eq!(names(&state.columns[1]), ["France", "Germany", "Japan"]);

        // The scroll wheel moves through the column under the pointer.
        let scroll = MouseEvent {
            kind: MouseEventKind::ScrollUp,
            column: countries.0,
            row: countries.1,
            modifiers: KeyModifiers::NONE,
        };
        state.on_mouse(scroll, later);
        assert_eq!(state.columns[0].selected(), Some(3), "Genres, above Countries");
    }

    #[test]
    fn the_player_bar_sets_the_volume() {
        let mut state = browsing();
        let now = Instant::now();
        let text = screen(&mut state, 130, 16);
        let (x, y) = find(&text, "vol ");
        let commands = click(&mut state, (x + 4 + 1, y), now); // the second step of twenty
        assert_eq!(commands, vec![Command::SetVolume(0.1), Command::SaveSettings]);
        let wheel = MouseEvent { kind: MouseEventKind::ScrollUp, column: x, row: y, modifiers: KeyModifiers::NONE };
        state.on_mouse(wheel, now);
        assert!((state.volume - 0.15).abs() < 1e-6, "the wheel on the player bar is volume");
    }

    #[test]
    fn the_panel_buttons_act_on_the_station_playing() {
        let mut state = browsing();
        let now = Instant::now();
        assert!(!screen(&mut state, 130, 20).contains("Pause"), "nothing playing: no buttons");
        state.on_key(key(KeyCode::Enter), now); // Berlin Jazz
        state.on_key(key(KeyCode::Down), now); // the cursor moves on: the buttons don't follow it
        let text = screen(&mut state, 130, 20);
        let star = |state: &State| {
            state.hits.buttons.iter().find(|(_, button)| *button == Button::Favorite).map(|&(area, _)| area).unwrap()
        };
        let _ = text;
        let at = star(&state);
        click(&mut state, (at.x, at.y), now); // the star after the name
        assert!(state.is_favorite("Berlin Jazz") && !state.is_favorite("Kamakura Wave"));
        let buffer = render(&mut state, 130, 20);
        let at = star(&state);
        assert_eq!(buffer[(at.x, at.y)].symbol(), "★");
        assert_eq!(click(&mut state, find(&text, "❚❚ Pause"), now), vec![Command::Stop]);
        let text = screen(&mut state, 130, 20);
        assert!(text.contains("❚❚ Paused"));
        assert_eq!(play_command(&click(&mut state, find(&text, "▶ Play"), now)), Some("Berlin Jazz"));

        // Next and previous: through the list it was played from.
        let text = screen(&mut state, 130, 20);
        assert_eq!(play_command(&click(&mut state, find(&text, "▶|"), now)), Some("Kamakura Wave"));
        let text = screen(&mut state, 130, 20);
        assert_eq!(play_command(&click(&mut state, find(&text, "|◀"), now)), Some("Berlin Jazz"));
    }

    #[test]
    fn clicking_the_equalizer_never_hides_it() {
        let mut state = browsing();
        playing(&mut state);
        let start = Instant::now();
        let eq = |state: &mut State| {
            render(state, 130, 24);
            let area = state.hits.equalizer;
            assert!(area.width > 0, "on screen: {:?}", state.eq_style);
            (area.x, area.y)
        };
        let at = eq(&mut state);
        click(&mut state, at, start);
        assert_eq!(state.eq_style, equalizer::Style::Big);
        let at = eq(&mut state);
        click(&mut state, at, start + Duration::from_millis(100));
        assert_eq!(state.eq_style, equalizer::Style::Big, "the second click of a double-click counts once");
        let later = start + Duration::from_secs(1);
        click(&mut state, at, later);
        assert_eq!(state.eq_style, equalizer::Style::Bar, "a click goes back to small, never off");
        eq(&mut state);

        // Big in a short window: fewer rows, still there.
        state.eq_style = equalizer::Style::Big;
        for (width, height) in [(130, 20), (60, 20), (50, 60)] {
            render(&mut state, width, height);
            assert!(state.hits.equalizer.width > 0 && state.hits.equalizer.height > 0, "{width}×{height}");
        }
    }

    #[test]
    fn the_top_fits_wide_narrow_and_short_windows() {
        let mut state = browsing();
        playing(&mut state);
        state.message = None;
        state.map_style = MapStyle::Off; // the map has a test of its own
        let row = |text: &str, y: usize| text.lines().nth(y).unwrap_or_default().to_string();
        let blank = |text: &str, y: usize| row(text, y).trim_matches(['│', ' ']).is_empty();

        // Wide and tall: the header, then the player, the two making half the window.
        // Its groups a row apart: the station's name in big letters and its tags; live,
        // how long, and (no map) where it is; the equalizer; the song and its format;
        // the controls.
        let wide = screen(&mut state, 132, 40);
        println!("{wide}");
        assert!(row(&wide, 0).starts_with(" ◉ term.fm"));
        assert!(row(&wide, 1).starts_with("╭─") && row(&wide, 15).starts_with("╰─"), "16 rows of 40");
        let letters = bigtext::render("Berlin Jazz", 200, bigtext::Style::Pixel).unwrap();
        for (i, letters) in letters.iter().enumerate() {
            assert!(row(&wide, 2 + i).starts_with(&format!("│    {}", letters.trim_end())), "{wide}");
        }
        assert!(row(&wide, 2).starts_with(&format!("│    {}  ☆", letters[0])), "the star after the name, at the top");
        assert!(row(&wide, 5).starts_with("│    jazz  "), "the tags under the name");
        assert!(blank(&wide, 6), "space between groups");
        assert!(
            row(&wide, 7).starts_with("│    ▶ LIVE  00:00") && row(&wide, 7).ends_with("DE    │"),
            "{}",
            row(&wide, 7)
        );
        assert!(row(&wide, 10).starts_with("│    ▁▁▁▁▁▁▁▁▁▁"), "the equalizer");
        assert!(
            row(&wide, 12).starts_with("│    ♪ Clinic - Energies") && row(&wide, 12).ends_with("MP3 · 90 kbps    │")
        );
        assert!(
            row(&wide, 14).starts_with("│     |◀   ❚❚ Pause   ▶|")
                && row(&wide, 14).ends_with("vol ━━━━━━━━━━━━────────  60%    │")
        );
        assert!(blank(&wide, 16) && row(&wide, 17).contains("/ search ") && row(&wide, 18).contains("Library"));

        // Big: four rows across the player, which stays the same height.
        state.eq_style = equalizer::Style::Big;
        let big = screen(&mut state, 132, 40);
        println!("{big}");
        assert_eq!(state.hits.equalizer.height, EQ_BIG_ROWS);
        assert!(state.hits.equalizer.width > 110 && row(&big, 17).contains("/ search"));

        // Off: a note where it was, which turns it back on.
        state.eq_style = equalizer::Style::Off;
        let off = screen(&mut state, 132, 40);
        assert!(off.contains("equalizer off · e or click to show"));
        let note = (state.hits.equalizer.x, state.hits.equalizer.y);
        click(&mut state, note, Instant::now());
        assert_eq!(state.eq_style, equalizer::Style::Bar);

        // Tall and narrow: the same rows in the middle of the player, a little apart.
        let narrow = screen(&mut state, 50, 60);
        println!("{narrow}");
        assert!(
            blank(&narrow, 2) && row(&narrow, 25).contains("/ search"),
            "two fifths: 24 rows of 60, then a blank one"
        );
        for needle in ["☆ ", "▶ LIVE  00:00", "DE", "♪ Clinic - Energies", "MP3 · 90 kbps", "❚❚ Pause", "vol ━"]
        {
            assert!(narrow.contains(needle), "{needle}");
        }

        // Short: no padding or space between groups, the equalizer going first; the
        // lists keep their rows.
        let short = screen(&mut state, 60, 18);
        println!("{short}");
        assert!((2..=5).all(|y| !blank(&short, y)), "no padding, no space between groups");
        assert!(short.contains("♪ Clinic") && short.contains("❚❚ Pause"));
        assert!(find(&short, "Top stations · 4").1 + LISTS_KEEP < 18, "the lists keep their rows");

        // Short and wide: no boxes under the lists, and the top and the lists share
        // the window evenly.
        let low = screen(&mut state, 132, 24);
        assert_eq!(find(&low, "/ search").1, 12, "{low}");
        assert!(!low.contains("Played"), "{low}");
    }

    #[test]
    fn the_lists_follow_the_six_column_grid() {
        let mut state = browsing();
        let now = Instant::now();
        let corners = |text: &str| -> Vec<usize> {
            let border = text.lines().find(|line| line.contains("╭ Library")).unwrap_or_default();
            border.chars().enumerate().filter(|(_, ch)| *ch == '╮').map(|(x, _)| x).collect()
        };
        // The Library two sixths (and never too narrow for its labels), the rest four.
        assert_eq!(corners(&screen(&mut state, 132, 40)), [43, 131]);
        let narrow_library = screen(&mut state, 100, 40);
        assert_eq!(corners(&narrow_library)[0], 32, "two sixths of 100");
        assert!(narrow_library.contains("▲ Top stations") && narrow_library.contains("⚑ Countries"));
        // Genres, then a genre: two sixths each, and the rest.
        for code in [KeyCode::Left, KeyCode::Up, KeyCode::Up, KeyCode::Right, KeyCode::Down] {
            state.on_key(key(code), now);
        }
        assert_eq!(corners(&screen(&mut state, 132, 40)), [43, 87, 131]);
    }

    #[test]
    fn shows_a_path_to_columns_out_of_view() {
        let mut state = browsing();
        let now = Instant::now();
        for code in
            [KeyCode::Left, KeyCode::Up, KeyCode::Up, KeyCode::Right, KeyCode::Down, KeyCode::Right, KeyCode::Right]
        {
            state.on_key(key(code), now); // Library › Genres › Jazz › all its stations
        }
        let text = screen(&mut state, 80, 24);
        println!("{text}");
        assert!(text.contains("‹ Genres › Jazz by"), "Library and Genres are out of view");
    }

    #[test]
    fn the_globe_turns_to_the_station() {
        let mut state = loaded();
        use radio_core::weather::{Place, Weather};

        use crate::state::weather_key;
        let at = |name: &str, lat: f64, lon: f64, code: &str, country: &str| radio_core::Station {
            stationuuid: name.into(),
            name: name.into(),
            countrycode: code.into(),
            country: country.into(),
            geo_lat: Some(lat),
            geo_long: Some(lon),
            ..Default::default()
        };
        state.on_index(radio_core::index::Index::build(
            vec![at("Tokyo FM", 35.68, 139.76, "JP", "Japan"), at("Lima Radio", -12.05, -77.04, "PE", "Peru")],
            radio_core::genres::Genres::builtin(),
            0,
        ));
        state.now_unix = 1_764_849_600; // 12:00 UTC
        state.local_offset = 3600;
        let now = Instant::now();
        state.on_key(key(KeyCode::Enter), now); // play the first, as the index sorts them

        // Wide: a globe in a box of its own on the right, the station a dot.
        let text = screen(&mut state, 132, 44);
        println!("{text}");
        let map = state.hits.map;
        assert_eq!((map.width, map.height), (22, 11), "square, in braille cells, as tall as its box allows");
        let player = (132 * 4 + 3) / 6;
        assert_eq!(map.x + map.width / 2, player + (132 - player) / 2, "in the middle of the right two sixths");
        let cut = |text: &str, y: u16, x: u16, width: u16| -> String {
            text.lines()
                .nth(usize::from(y))
                .unwrap_or_default()
                .chars()
                .skip(usize::from(x))
                .take(usize::from(width))
                .collect()
        };
        let corner: String = (map.y..map.bottom()).map(|y| cut(&text, y, map.x, map.width)).collect();
        assert!(corner.contains('●') && corner.chars().any(|ch| ('⠁'..='⣿').contains(&ch)), "{corner}");

        // Under it, on one line: the town and the country's code, the time there and
        // the weather. The town is looked up from the station's coordinates, once.
        let caption =
            |text: &str| cut(text, map.bottom() + 1, player, 132 - player).trim_matches(['│', ' ']).to_string();
        assert_eq!(caption(&text), "JP · …", "while they're fetched");
        let tokyo = crate::state::town_key(35.68, 139.76);
        let asked = |commands: Vec<Command>| commands.iter().any(|command| matches!(command, Command::FindTown { .. }));
        assert!(asked(state.on_tick(now)), "looks the town up");
        assert!(!asked(state.on_tick(now + Duration::from_secs(5))), "once");
        assert!(state.on_town(tokyo, Ok(Some("Tokyo".into())), now), "worth keeping");
        let clear = Weather { temperature: 11.0, code: 0, is_day: false, utc_offset: 9 * 3600 };
        state.on_weather(weather_key(35.68, 139.76), Ok(clear), now);
        let text = screen(&mut state, 132, 44);
        assert_eq!(caption(&text), "Tokyo, JP · 21:00 · 11° clear");

        // A station where you are shows where it is too.
        state.home = Some(Place {
            name: "Tokyo".into(),
            country: "Japan".into(),
            country_code: "JP".into(),
            latitude: 35.7,
            longitude: 139.7,
        });
        state.local_offset = 9 * 3600;
        assert_eq!(caption(&screen(&mut state, 132, 44)), "Tokyo, JP · 21:00 · 11° clear");
        state.home = None;
        let first = state.globe.unwrap().target();

        // Another station: it turns, and the screen keeps redrawing until it's there.
        state.on_key(key(KeyCode::Down), now);
        state.on_key(key(KeyCode::Enter), now);
        render(&mut state, 132, 44);
        let turn = state.globe.unwrap();
        assert_ne!(turn.target(), first);
        assert!(turn.is_turning(Instant::now()) && state.is_animating());

        // A click on it folds it into a bar under the player, across the window, and a
        // click on the bar opens it again; m does the same, M turns it off. It's as big
        // as its box allows.
        assert_eq!(click(&mut state, (map.x + 2, map.y + 2), now), vec![Command::SaveSettings]);
        assert!(state.map_folded && state.settings().map_folded, "remembered");
        let text = screen(&mut state, 132, 44);
        println!("{text}");
        assert_eq!(state.hits.map, Rect::default(), "folded");
        let bar = state.hits.panels[0].0;
        assert!(bar.width == 132 && bar.height == FOLDED_HEIGHT && bar.y > find(&text, "vol ━").1, "{bar:?}");
        assert!(
            text.lines().nth(usize::from(bar.y + 2)).unwrap().contains(" · "),
            "where the station is, and the time: {text}"
        );
        click(&mut state, (bar.x + 1, bar.y + 1), now);
        assert!(!state.map_folded);
        render(&mut state, 110, 44);
        let globe = state.hits.map;
        assert!(
            globe.width == 2 * globe.height && globe.height >= MAP_ROWS_MIN,
            "round, as big as its box allows: {globe:?}"
        );
        render(&mut state, 132, 24);
        assert!(state.hits.map.height >= MAP_ROWS_MIN, "a short window gives up the padding for it");
        state.on_key(key(KeyCode::Char('m')), now);
        assert!(state.map_folded, "m folds it");
        state.on_key(key(KeyCode::Char('m')), now);
        assert!(!state.map_folded, "and opens it");
        state.on_key(key(KeyCode::Char('M')), now);
        render(&mut state, 132, 44);
        assert_eq!((state.map_style, state.hits.map), (MapStyle::Off, Rect::default()));
        assert!(state.hits.panels.is_empty(), "no bar either");
        assert_eq!(state.settings().map, MapStyle::Off, "remembered");

        // A narrow window: under the player, folded into a bar until you open it.
        state.map_style = MapStyle::Globe;
        let text = screen(&mut state, 60, 40);
        println!("{text}");
        assert_eq!(state.hits.map, Rect::default(), "folded");
        let bar = state.hits.panels[0].0;
        assert!(bar.y > find(&text, "vol ━").1 && bar.height == FOLDED_HEIGHT, "{text}");
        click(&mut state, (bar.x + 2, bar.y + 1), now);
        let text = screen(&mut state, 60, 40);
        println!("{text}");
        assert!(
            state.hits.map.height >= MAP_ROWS_MIN && state.hits.map.y > find(&text, "vol ━").1,
            "{:?}",
            state.hits.map
        );
        let globe = state.hits.map;
        click(&mut state, (globe.x + 1, globe.y + 1), now);
        assert!(!state.map_open, "a click on the globe folds it again");
        state.on_key(key(KeyCode::Char('m')), now);
        assert!(state.map_open, "and m, in a narrow window");
        render(&mut state, 60, 24);
        assert_eq!(state.hits.map, Rect::default(), "too short to open it");
        state.map_open = false;
        render(&mut state, 60, 24);
        assert!(!state.hits.panels.is_empty(), "but there's room folded");
    }

    #[test]
    fn shows_the_time_and_weather_here_and_there() {
        use radio_core::weather::{Place, Weather};

        use crate::state::weather_key;
        let mut state = loaded();
        state.map_style = MapStyle::Off; // where the station is goes on the right of the live row
        let at = |name: &str, state_name: &str, coordinates: Option<(f64, f64)>, clicks| radio_core::Station {
            stationuuid: name.into(),
            name: name.into(),
            countrycode: "JP".into(),
            country: "Japan".into(),
            state: state_name.into(),
            geo_lat: coordinates.map(|c| c.0),
            geo_long: coordinates.map(|c| c.1),
            clickcount: clicks,
            ..Default::default()
        };
        state.on_index(radio_core::index::Index::build(
            vec![at("Tokyo FM", "Tokyo", Some((35.68, 139.76)), 2), at("Osaka Radio", "Osaka", None, 1)],
            radio_core::genres::Genres::builtin(),
            0,
        ));
        state.now_unix = 1_764_849_600; // 12:00 UTC
        state.local_offset = 7200; // Sofia in summer… or Helsinki in winter
        let now = Instant::now();
        state.on_key(key(KeyCode::Enter), now); // play Tokyo FM

        let text = screen(&mut state, 132, 30);
        assert!(text.contains("Tokyo, JP · …"), "the region, until the town is found; while it's fetched");

        let clear = Weather { temperature: 11.0, code: 0, is_day: false, utc_offset: 9 * 3600 };
        state.on_weather(weather_key(35.68, 139.76), Ok(clear), now);
        let text = screen(&mut state, 132, 30);
        println!("{text}");
        assert!(text.contains("Tokyo, JP · 21:00 · 11° clear"), "the station's time and weather");
        let narrow = screen(&mut state, 48, 30);
        println!("{narrow}");
        assert!(
            narrow.contains("Tokyo, JP · 21:00 · 11°") && !narrow.contains("clear"),
            "short of room: the weather's words go first"
        );
        state.on_key(key(KeyCode::Down), now);
        state.on_key(key(KeyCode::Enter), now); // play Osaka Radio
        assert!(
            screen(&mut state, 132, 30).contains("Osaka, JP · 21:00 · 11° clear"),
            "a guess from the stations around it"
        );

        // The header: the station count, ffmpeg and your clock. The weather is under
        // the globe, not here.
        state.home = Some(Place {
            name: "Sofia".into(),
            country: "Bulgaria".into(),
            country_code: "BG".into(),
            latitude: 42.7,
            longitude: 23.3,
        });
        let cloudy = Weather { temperature: 6.4, code: 3, is_day: true, utc_offset: 7200 };
        state.on_weather(weather_key(42.7, 23.3), Ok(cloudy), now);
        let text = screen(&mut state, 132, 30);
        let header = text.lines().next().unwrap().trim_end();
        assert!(header.ends_with("2 stations · ffmpeg ✓ · 14:00") && !header.contains("cloudy"), "{header}");
        state.ffmpeg = Ffmpeg::Downloading(40);
        let header = screen(&mut state, 132, 30).lines().next().unwrap().trim_end().to_string();
        assert!(header.ends_with("ffmpeg ↓ 40% · 14:00"), "{header}");
        state.ffmpeg = Ffmpeg::Missing("not installed".into());
        let header = screen(&mut state, 132, 30).lines().next().unwrap().trim_end().to_string();
        assert!(header.ends_with("ffmpeg ✗ · 14:00"), "{header}");
        let header = screen(&mut state, 24, 30).lines().next().unwrap().trim_end().to_string();
        assert!(header.ends_with(" 14:00") && !header.contains("ffmpeg"), "the clock stays: {header}");
    }

    #[test]
    fn welcomes_you_before_anything_plays() {
        let favorites = vec![station("Onda Libera FM"), station("Radio Paradise")];
        let mut state = State::new(0.6, true, favorites, vec![station("Radio Paradise")]);
        state.start();
        state.on_index(sample_index());
        state.now_unix = 1_764_849_600; // 12:00 UTC
        state.local_offset = 7 * 3600;
        state.message = None;
        let now = Instant::now();
        let text = screen(&mut state, 122, 40);
        println!("{text}");
        assert!(text.contains("Good evening   pick a station to start"), "a greeting for the time of day");
        assert!(text.contains("★  1 Onda Libera FM    2 Radio Paradise "), "your favorites, to click");
        assert!(text.contains("↑↓ ←→ browse   ⏎ play"), "the keys");
        let controls = text.lines().find(|line| line.contains("▶ Play")).unwrap();
        assert!(
            controls.contains("▶ Play    Radio Paradise") && controls.contains("vol ━"),
            "Play, for the last station: {controls}"
        );

        assert_eq!(play_command(&click(&mut state, find(&text, "1 Onda"), now)), Some("Onda Libera FM"));
        state.now = None;
        let text = screen(&mut state, 122, 40);
        assert!(text.contains("▶ Play    Onda Libera FM"), "now the one played last");
        assert_eq!(play_command(&click(&mut state, find(&text, "▶ Play"), now)), Some("Onda Libera FM"));

        // Without favorites: how to get some. Too many to fit: how many more.
        state.now = None;
        state.favorites.clear();
        assert!(screen(&mut state, 122, 40).contains("★ Your favorites show here: select a station and press f."));
        state.favorites = (1..=6).map(|n| std::sync::Arc::new(station(&format!("A Long Station Name {n}")))).collect();
        let narrow = screen(&mut state, 60, 40);
        println!("{narrow}");
        assert!(narrow.contains(" 1 A Long Station Name… ") && narrow.contains("+5 more"), "{narrow}");
    }

    #[test]
    fn likes_songs_with_a_click() {
        let mut state = browsing();
        playing(&mut state);
        state.message = None;
        let now = Instant::now();
        let text = screen(&mut state, 130, 40);
        assert_eq!(click(&mut state, find(&text, "♡"), now), vec![Command::SaveLiked]);
        let text = screen(&mut state, 130, 40);
        let liked = text.lines().find(|line| line.contains("♥ Liked songs")).unwrap();
        assert!(
            text.contains("♪ Clinic - Energies  ♥")
                && liked.split("♥ Liked songs").nth(1).unwrap().trim_start().starts_with("1 "),
            "{text}"
        );
        let top = text.lines().find(|line| line.contains("▲ Top stations")).unwrap();
        let shown = state.index.as_ref().unwrap().count(state.streams());
        assert!(
            top.split("▲ Top stations").nth(1).unwrap().trim_start().starts_with(&format!("{shown} ")),
            "a count, like the others: {top}"
        );

        // Liked songs: the heart, the song and where you heard it.
        click(&mut state, find(&text, "Liked songs"), now);
        let text = screen(&mut state, 130, 40);
        println!("{text}");
        let (x, y) = find(&text, "♥ Clinic - Energies");
        assert!(text.lines().nth(usize::from(y)).unwrap().contains("Berlin Jazz"), "the station");
        click(&mut state, (x + 4, y), now);
        click(&mut state, (x + 4, y), now);
        assert!(state.song_menu.is_some(), "a double-click asks where to look it up");
        let menu = screen(&mut state, 130, 40);
        println!("{menu}");
        assert!(menu.contains("Look the song up on") && menu.contains("Clinic - Energies"), "{menu}");
        let youtube = vec![Command::OpenSong { service: Service::YouTube, query: "Clinic Energies".into() }];
        assert_eq!(click(&mut state, find(&menu, "y YouTube"), now), youtube, "each service can be clicked");
        state.song_menu = Some("Clinic - Energies".into());
        render(&mut state, 130, 40);
        assert_eq!(click(&mut state, (0, 0), now), vec![], "a click anywhere else closes it");
        assert_eq!(state.song_menu, None);
        assert_eq!(click(&mut state, (x, y), now + DOUBLE_CLICK_GAP), vec![Command::SaveLiked], "the heart unlikes it");
        assert!(state.liked.is_empty());
    }

    #[test]
    fn the_mouse_does_everything_the_keys_do() {
        let mut state = browsing();
        let now = Instant::now();
        let later = now + DOUBLE_CLICK_GAP;
        // Into a genre and a country in a narrow window: the Library and Genres slide
        // out of view, and the first column's title is the way back.
        for code in [
            KeyCode::Left,
            KeyCode::Down,
            KeyCode::Down,
            KeyCode::Down,
            KeyCode::Down,
            KeyCode::Right,
            KeyCode::Right,
            KeyCode::Right,
        ] {
            state.on_key(key(code), now);
        }
        let text = screen(&mut state, 60, 30);
        println!("{text}");
        let deepest = state.focus();
        assert!(deepest >= 3 && !text.contains("Library"), "{text}");
        // A title in the path goes back to that column.
        let hidden = state.view()[1].title.clone();
        let (x, y) = find(&text, &format!("‹ {hidden} › "));
        click(&mut state, (x + 3, y), later);
        assert_eq!(state.focus(), 1, "back to {hidden}");
        // ‹ goes back a column at a time.
        for _ in 1..deepest {
            state.on_key(key(KeyCode::Right), now);
        }
        assert_eq!(state.focus(), deepest);
        let mut steps = 0;
        while state.focus() > 0 {
            let text = screen(&mut state, 60, 30);
            let focus = state.focus();
            click(&mut state, find(&text, "‹ "), later);
            assert!(state.focus() < focus, "{text}");
            steps += 1;
        }
        assert!(steps >= 1 && steps <= deepest);
        assert!(screen(&mut state, 60, 30).contains("Library"), "all the way back");

        // The hints at the bottom are buttons.
        let text = screen(&mut state, 132, 30);
        let hints = text.lines().last().unwrap().to_string();
        assert!(hints.contains("/ search"), "{hints}");
        click(&mut state, find(&text, "/ search"), later);
        assert!(state.search_active, "/ search");
        state.on_key(key(KeyCode::Char('j')), later);
        state.on_key(key(KeyCode::Char('a')), later);
        let text = screen(&mut state, 132, 30);
        click(&mut state, find(&text, "⏎ done"), later);
        assert!(!state.search_active, "⏎ done");
        let text = screen(&mut state, 132, 30);
        click(&mut state, find(&text, "esc clears"), later);
        assert!(state.search_text.is_empty() && state.results.is_none(), "esc clears");
        // → open, until a list of stations, which can be sorted.
        let mut text = screen(&mut state, 132, 30);
        for _ in 0..4 {
            if text.lines().last().unwrap().contains("s sort") {
                break;
            }
            let focus = state.focus();
            let (x, _) = find(text.lines().last().unwrap(), "→ open");
            click(&mut state, (x, 29), later);
            assert_eq!(state.focus(), focus + 1, "→ open");
            text = screen(&mut state, 132, 30);
        }
        let sort = state.sort;
        click(&mut state, find(&text, "s sort"), later);
        assert_ne!(state.sort, sort, "s sort");

        // In the help, every key is a button; the ones it shows the setting of keep it open.
        state.help = true;
        let text = screen(&mut state, 132, 40);
        let theme = state.theme.name.clone();
        let (x, y) = find(&text, "theme: ");
        click(&mut state, (x, y), later);
        assert!(state.help && state.theme.name != theme, "t theme, and the help stays");
        let text = screen(&mut state, 132, 40);
        let (x, y) = find(&text, "J K");
        click(&mut state, (x + 2, y), later);
        assert!(!state.help, "other keys close it");
        state.help = true;
        render(&mut state, 132, 40);
        click(&mut state, (0, 0), later);
        assert!(!state.help, "so does a click anywhere else");

        // The ffmpeg popup's keys too.
        state.on_key(key(KeyCode::Char('/')), later);
        for ch in "ber".chars() {
            state.on_key(key(KeyCode::Char(ch)), later);
        }
        state.on_key(key(KeyCode::Enter), later);
        state.on_key(key(KeyCode::Enter), later);
        state.on_engine(Event::NeedsFfmpeg { format: "HLS".into() });
        state.on_ffmpeg(Ffmpeg::Missing("offline".into()));
        let text = screen(&mut state, 90, 30);
        assert!(text.contains("ffmpeg needed"), "{text}");
        let again = click(&mut state, find(&text, "r try again"), later);
        assert_eq!(again, vec![Command::GetFfmpeg]);
        click(&mut state, find(&text, "esc close"), later);
        assert!(state.popup.is_none());
    }

    #[test]
    fn lights_up_what_the_pointer_is_over() {
        let mut state = browsing();
        let text = screen(&mut state, 132, 30);
        let accent = state.theme.accent;
        // A key hint at the bottom.
        let help = find(&text, "? help");
        assert!(state.on_pointer(ratatui::layout::Position::new(help.0 + 2, help.1)), "on a hint: draw again");
        let buffer = render(&mut state, 132, 30);
        assert!((help.0..help.0 + 6).all(|x| buffer[(x, help.1)].bg == accent), "the whole hint lights up");
        assert_ne!(buffer[(help.0 + 6, help.1)].bg, accent, "and nothing after it");
        assert!(!state.on_pointer(ratatui::layout::Position::new(help.0 + 3, help.1)), "still on it: nothing to draw");
        // A row of a list, not the selected one.
        let row = find(&text, "Kamakura");
        let (x, y) = (row.0, row.1 + 1);
        assert!(state.on_pointer(ratatui::layout::Position::new(x, y)));
        let buffer = render(&mut state, 132, 30);
        assert_eq!(buffer[(x, y)].bg, state.theme.selection_dim, "a faint bar on the row");
        // Nothing clickable: nothing lights up.
        assert!(state.on_pointer(ratatui::layout::Position::new(0, 0)));
        assert_eq!(state.hover(), None);
        // The volume: a faint bar under it. The globe's box: its border.
        playing(&mut state);
        render(&mut state, 132, 40);
        let volume = state.hits.volume;
        state.on_pointer(ratatui::layout::Position::new(volume.x + 1, volume.y));
        let buffer = render(&mut state, 132, 40);
        assert!(
            (volume.x..volume.right()).all(|x| buffer[(x, volume.y)].bg == state.theme.selection_dim),
            "a faint bar"
        );
        let globe = state.hits.map;
        state.on_pointer(ratatui::layout::Position::new(globe.x + 1, globe.y + 1));
        let buffer = render(&mut state, 132, 40);
        let panel = state.hits.panels[0].0;
        assert!(panel.contains(ratatui::layout::Position::new(globe.x, globe.y)));
        assert_eq!(
            (buffer[(panel.x, panel.y)].fg, buffer[(panel.right() - 1, panel.bottom() - 1)].fg),
            (accent, accent),
            "its border lights up"
        );
        assert_ne!(buffer[(panel.x - 1, panel.y)].fg, accent, "and only its");
        state.pointer = None;
        // In the help, its keys.
        state.help = true;
        let text = screen(&mut state, 132, 40);
        let theme = find(&text, "theme: ");
        state.on_pointer(ratatui::layout::Position::new(theme.0, theme.1));
        let buffer = render(&mut state, 132, 40);
        assert_eq!(buffer[(theme.0, theme.1)].bg, accent, "the whole line of a key in the help");
    }

    #[test]
    fn the_name_changes_style_on_a_click_or_t() {
        let mut state = browsing();
        let now = Instant::now();
        state.on_key(key(KeyCode::Enter), now); // Berlin Jazz
        let shows = |state: &mut State, style| {
            let text = screen(state, 130, 40);
            let letters = bigtext::render("Berlin Jazz", 200, style).unwrap();
            assert!(text.contains(letters[0].trim_end()), "{style:?}: {text}");
            assert_eq!(state.hits.name.height as usize, letters.len(), "{style:?}");
        };
        shows(&mut state, bigtext::Style::Pixel);
        assert_eq!(state.on_key(key(KeyCode::Char('T')), now), vec![Command::SaveSettings]);
        shows(&mut state, bigtext::Style::Large);
        // A click on it, like on the equalizer; a double-click counts once.
        let name = state.hits.name;
        click(&mut state, (name.x + 1, name.y), now);
        click(&mut state, (name.x + 1, name.y), now + Duration::from_millis(100));
        assert_eq!(state.title_style, bigtext::Style::Dots);
        shows(&mut state, bigtext::Style::Dots);
        let name = state.hits.name;
        click(&mut state, (name.x + 1, name.y), now + Duration::from_secs(1));
        render(&mut state, 130, 40);
        assert_eq!((state.title_style, state.hits.name.height), (bigtext::Style::Plain, 1), "plain: one row");
        assert_eq!(state.settings().title, bigtext::Style::Plain, "remembered");
        // Under the pointer: a faint bar, as on the equalizer and the volume.
        let name = state.hits.name;
        state.on_pointer(ratatui::layout::Position::new(name.x, name.y));
        let buffer = render(&mut state, 130, 40);
        assert_eq!(buffer[(name.x, name.y)].bg, state.theme.selection_dim);
        let eq = state.hits.equalizer;
        state.on_pointer(ratatui::layout::Position::new(eq.x, eq.y));
        assert_eq!(state.hover(), Some(crate::state::Hover::Faint(eq)));
        click(&mut state, (name.x, name.y), now + Duration::from_secs(2));
        assert_eq!(state.title_style, bigtext::Style::Pixel, "and round again");
    }

    #[test]
    fn keeps_the_songs_played_and_stations_like_the_one_playing() {
        let mut state = browsing();
        let now = Instant::now();
        // Each new title goes in the songs played, newest first: not the same one again,
        // or the station's own name.
        state.on_key(key(KeyCode::Enter), now); // Berlin Jazz
        assert_eq!(state.on_engine(Event::Title("Clinic - Energies".into())), vec![Command::SavePlayed]);
        assert_eq!(state.on_engine(Event::Title("Clinic - Energies".into())), vec![], "the same one again");
        assert_eq!(state.on_engine(Event::Title("Berlin Jazz".into())), vec![], "the station's name");
        state.on_engine(Event::Title("Air - Alpha Beta Gaga".into()));
        assert_eq!(names(&state.boxes[PLAYED]), ["Air - Alpha Beta Gaga", "Clinic - Energies"]);
        assert_eq!(names(&state.boxes[SIMILAR]), ["Tokyo Jazz"], "it shares a tag");

        // A tall, wide window: both boxes under the lists, a fifth of it, half each.
        let text = screen(&mut state, 132, 50);
        println!("{text}");
        let (played_x, played_y) = find(&text, "╭ Played · 2");
        let (similar_x, similar_y) = find(&text, "╭ More like Berlin Jazz · 1");
        assert_eq!((played_x, played_y, similar_x, similar_y), (0, 50 - 1 - 10, 66, 39), "{text}");
        assert!(
            text.lines().nth(usize::from(played_y) + 1).unwrap().contains("♡ 00:00 Air - Alpha Beta Gaga"),
            "the time it played"
        );

        // Tab: into the songs played, where L likes the one under the cursor, not the
        // one playing.
        state.on_key(key(KeyCode::Tab), now);
        assert_eq!(state.pane(), Pane::Box(PLAYED));
        state.on_key(key(KeyCode::Down), now);
        assert_eq!(state.on_key(key(KeyCode::Char('L')), now), vec![Command::SaveLiked]);
        assert!(state.is_liked("Clinic - Energies") && !state.is_liked("Air - Alpha Beta Gaga"));
        assert!(screen(&mut state, 132, 50).contains("♥ 00:00 Clinic - Energies"));
        // Tab again: the stations like the one playing. Enter plays one, and the box
        // goes by that one then.
        state.on_key(key(KeyCode::Tab), now);
        assert_eq!(state.pane(), Pane::Box(SIMILAR));
        assert_eq!(play_command(&state.on_key(key(KeyCode::Enter), now)), Some("Tokyo Jazz"));
        assert_eq!(
            (state.boxes[SIMILAR].title.as_str(), names(&state.boxes[SIMILAR])),
            ("More like Tokyo Jazz", vec!["Berlin Jazz".to_string()])
        );
        state.on_key(key(KeyCode::Esc), now);
        assert!(matches!(state.pane(), Pane::List(_)), "esc: back to the lists");

        // The mouse: the heart unlikes a song, a double-click opens the menu.
        render(&mut state, 132, 50);
        let area =
            state.hits.columns.iter().find(|(_, pane)| *pane == Pane::Box(PLAYED)).map(|&(area, _)| area).unwrap();
        assert_eq!(click(&mut state, (area.x, area.y + 1), now), vec![Command::SaveLiked]);
        assert!(!state.is_liked("Clinic - Energies") && state.pane() == Pane::Box(PLAYED));
        let later = now + Duration::from_secs(1);
        click(&mut state, (area.x + 10, area.y + 1), later);
        click(&mut state, (area.x + 10, area.y + 1), later);
        assert_eq!(state.song_menu.as_deref(), Some("Clinic - Energies"));
        state.song_menu = None;

        // Short: no boxes, and Tab stays in the lists.
        render(&mut state, 132, 30);
        assert!(matches!(state.pane(), Pane::List(_)), "the keys leave a box that's gone");
        state.on_key(key(KeyCode::Tab), now);
        assert!(matches!(state.pane(), Pane::List(_)));
        // Narrow: just the songs played, across the window.
        let narrow = screen(&mut state, 60, 50);
        println!("{narrow}");
        assert!(narrow.contains("╭ Played") && !narrow.contains("More like"), "{narrow}");
    }

    #[test]
    fn a_song_is_in_played_once() {
        let mut state = browsing();
        let now = Instant::now();
        state.on_key(key(KeyCode::Enter), now); // Berlin Jazz
        state.on_engine(Event::Title("Clinic - Energies".into()));
        state.on_key(key(KeyCode::Down), now);
        state.on_key(key(KeyCode::Enter), now); // Kamakura Wave
        state.on_engine(Event::Title("Air - Alpha Beta Gaga".into()));
        // Quickly back: the station still plays the same song.
        state.on_key(key(KeyCode::Up), now);
        state.on_key(key(KeyCode::Enter), now);
        assert_eq!(state.now.as_ref().unwrap().station.name, "Berlin Jazz");
        assert_eq!(state.on_engine(Event::Title("Clinic - Energies".into())), vec![Command::SavePlayed]);
        assert_eq!(
            names(&state.boxes[PLAYED]),
            ["Clinic - Energies", "Air - Alpha Beta Gaga"],
            "it moves up, not in twice"
        );
        // On top already: nothing changes, whatever the station or the case.
        assert_eq!(state.on_engine(Event::Title("CLINIC - ENERGIES".into())), vec![]);
        assert_eq!(state.played.len(), 2);
    }

    #[test]
    fn a_tag_under_the_name_lists_its_stations() {
        let mut state = browsing();
        let now = Instant::now();
        state.on_key(key(KeyCode::Enter), now); // Berlin Jazz, tagged jazz
        render(&mut state, 130, 40);
        let tag =
            state.hits.buttons.iter().find(|(_, button)| *button == Button::Tag(0)).map(|&(area, _)| area).unwrap();
        assert_eq!(tag.width, 4, "just the word");
        click(&mut state, (tag.x + 1, tag.y), now);
        let text = screen(&mut state, 130, 40);
        println!("{text}");
        assert_eq!(state.search_text, "#jazz", "as if you'd searched it");
        assert_eq!(names(&state.view()[0]), ["Berlin Jazz", "Tokyo Jazz"]);
        state.on_key(key(KeyCode::Esc), now);
        assert!(state.results.is_none() && state.search_text.is_empty(), "esc goes back");
    }

    #[test]
    fn a_narrow_window_gives_the_volume_a_row() {
        let mut state = browsing();
        state.on_key(key(KeyCode::Enter), Instant::now());
        let text = screen(&mut state, 60, 40);
        println!("{text}");
        let (_, buttons) = find(&text, "|◀");
        let (_, row) = find(&text, "vol ");
        assert!(
            row > buttons && !text.lines().nth(usize::from(buttons)).unwrap().contains("vol"),
            "under the buttons, not beside them"
        );
        let inner = 60 - 2 - 2 * panel_padding(60);
        assert_eq!(state.hits.volume.width + VOLUME_LABEL, inner, "the player's whole width");
        // Wide: beside the buttons.
        let text = screen(&mut state, 132, 40);
        assert!(text.lines().any(|line| line.contains("|◀") && line.contains("vol ")), "{text}");
    }

    #[test]
    fn help_fits_narrow_windows() {
        let mut state = browsing();
        state.on_key(key(KeyCode::Char('?')), Instant::now());
        let text = screen(&mut state, 60, 50);
        println!("{text}");
        assert!(find(&text, "Browse").1 > find(&text, "Mouse").1, "one column");
        assert!(text.contains("open-meteo.com"));
        // Short too: the mouse notes make way, then the credits; every key stays.
        let short = screen(&mut state, 60, 40);
        println!("{short}");
        assert!(!short.contains("Mouse") && short.contains("theme: ") && short.contains("q         quit"), "{short}");
        assert!(short.contains("esc close"));
    }

    #[test]
    fn draws_the_ffmpeg_popup() {
        let mut state = loaded();
        state.ffmpeg = Ffmpeg::Missing("not installed".into());
        state.on_key(key(KeyCode::Down), Instant::now());
        state.on_key(key(KeyCode::Enter), Instant::now());
        state.on_engine(Event::NeedsFfmpeg { format: "HLS".into() });
        state.on_ffmpeg(Ffmpeg::Downloading(40));
        let text = screen(&mut state, 90, 16);
        println!("{text}");
        assert!(text.contains("ffmpeg needed"));
        assert!(text.contains("b streams HLS"));
        assert!(text.contains("Downloading it: 40%"));
        assert!(!text.contains("try again"), "nothing to try yet");
    }
}
