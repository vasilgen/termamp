//! Drawing. Reads [`State`]; the only things it writes are scroll positions, the
//! equalizer's bar count, and [`State::hits`], the clickable areas, which it records
//! as it draws them.
//!
//! ```text
//!  ◉ 12:08                                           termamp                                              14:32
//! ╭───────────────────────────────────────────────────────────────────────╮╭───────────────────────────────────╮
//! │                                                                       ││                                   │
//! │   ★ Onda Libera FM    italiana · pop · dance · hits                   ││            ⣀⣠⢤⣴⡶⣤⣤⢤⣀⡀             │
//! │                                                                       ││          ⣠⠞⡡⣴⣿⣿⣄⢀⢽⣇⠈⠉⠳⣄           │
//! │                                                                       ││         ⣠⣀⣤⣠⢠⠄⣀⠋⣫⣼⠟⠂⠓⠠⠈⢧          │
//! │                                                                       ││        ⢸⡟⠁⠙⠁⡐⠉⣹⣼⣿⡆⠉⢀⡀ ⢈⢨⡇         │
//! │   ▁▂▄▅▅▆▆▅▅▄▃▂▁       ▁▁▁▁▁           ▁▂▃▅▆▆▆▆▆▅▃▂▁          ▁▁▁▁     ││        ⠸⡇⠑⢄⠠⠂⢀⢼●•⣤⣾⡞⢟⢀⣤⣼⠃         │
//! │   ██████████████▇▇▇▇█████████▇▆▅▅▅▅▆▆▇██████████████▇▆▆▆▆▆▇████████   ││        ⢸⢣ ⢀⠃⢠⠼⠉⠉⠻⠟⠛⣧⡘⣻⠁⠉⡇         │
//! │                                                                       ││         ⠈⢣⡀ ⢿⡀⢘   ⢰⠈⢛⠏⣕⡟          │
//! │   ♪ Artist – Song Title  ♡                           MP3 · 128 kbps   ││          ⠘⠃⡁⠑⠉⠉⠹⣆⠂⢲⢀⣯⠆⠋           │
//! │                                                                       ││            ⠉⠓⠦⠾⠤⠻⠤⠖⠃⠉             │
//! │   ▐ ❚❚ Pause ▌  ‹‹  ››                vol ━━━━━━━━━━━━━━──────  70%   ││                                   │
//! │                                                                       ││    Milan, IT · 13:32 · 9° rain    │
//! │                                                                       ││                                   │
//! ╰───────────────────────────────────────────────────────────────────────╯╰───────────────────────────────────╯
//! ╭──────────────────────────────────────────────────────────────────────────────────────────────────────────╮
//! │  / search stations   #tag for tags                                                                       │
//! ╰──────────────────────────────────────────────────────────────────────────────────────────────────────────╯
//! ╭ Library ───────────╮╭ Playlist · 3 ────────────────────────────────────────────────────────────────────────╮
//! │                    ││                                                                                      │
//! │  ★ Playlist     3  ││▌ ★ 1 ▶ Onda Libera FM                                                   IT MP3 128   │
//! │  ◷ Recent      12  ││  ★ 2 Radio Paradise Main Mix                                            US AAC 320   │
//! ╰────────────────────╯╰──────────────────────────────────────────────────────────────────────────────────────╯
//!    ⏎ play   ←→ station   f remove   c share   …                                                   ♥ Liked “Song Title”…
//! ```
//!
//! A six-column grid: the top two fifths of the window, the lists three. At the top
//! (see [`Top`]) the player takes four columns and the map two; a narrow or short window
//! has no map. Below, the Library takes two columns and the lists four.
//!
//! The boxes are a darker colour than the page, in faint frames; the box you're in has
//! one in the focus colour (see [`framed`]). The whole app has a frame too, with the
//! header and the hints on its top and bottom edges.

use std::f32::consts::TAU;
use std::ops::Range;
use std::time::{Duration, Instant};

use ratatui::Frame;
use ratatui::crossterm::event::KeyCode;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Style, Stylize};
use ratatui::symbols::Marker;
use ratatui::text::{Line, Span};
use ratatui::widgets::canvas::{Canvas, Circle, Line as CanvasLine, Points};
use ratatui::widgets::{Block, BorderType, Clear, Padding, Paragraph, Row, Table, TableState, Wrap};
use termamp_app::config::Clock;
use termamp_app::files::Song;
use termamp_app::jobs::Service;
use termamp_core::index::{StationRef, Streams, match_positions};
use termamp_core::station::{LOSSLESS, Station};
use termamp_core::weather::clock;
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

use crate::action::Action;
use crate::bigtext;
use crate::browse::{Column, Entries, MenuItem, Section, Sort, Source};
use crate::equalizer;
use crate::globe::{self, MapStyle, Turn, View};
use crate::state::{
    Ffmpeg, IndexStatus, MINE, NowPlaying, PLAYED, Pane, Playback, Popup, RECENT, SHARE_MOST, SIMILAR, State, thousands,
};
use crate::theme::Theme;
use crate::weather::Showing;

mod hints;
mod lists;
mod map;
mod player;
mod playing;
mod popups;

use hints::*;
use lists::*;
use map::*;
use player::*;
use playing::*;
use popups::*;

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
const LIST_PADDING: u16 = 3;
/// The key hints start where the lists' text does.
const INDENT: &str = "   ";
/// The header and the hints start this far in, and end this far from the right: the app
/// frame's corner and a stroke of its line.
const EDGE: u16 = 2;
/// From this many rows the search is a box like the lists (its borders and a line);
/// in a shorter window, a line, to leave the player room for its buttons.
const SEARCH_BOX_FROM: u16 = 20;
/// From this many rows the lists show; a shorter window has only the player and My
/// stations, side by side or one over the other.
const LISTS_FROM: u16 = 30;
/// From this many rows the window is roomy: a blank row at the top of each list.
const ROOMY_FROM: u16 = 32;
/// From this many columns the top is one row of boxes: the player, the playlist and the
/// globe. In a narrower window they stack (see [`Top`]).
const TOP_ROW_FROM: u16 = 120;
/// A player narrower than this puts the volume on a row of its own, under the buttons.
const PLAYER_NARROW: u16 = 52;
/// The globe's rows at the least: the blank row at the bottom of its box makes way first.
const MAP_ROWS_MIN: u16 = 6;
/// The volume bar's cells (each 5%), and the fewest it's drawn with.
const VOLUME_BAR: u16 = 20;
const VOLUME_MIN: u16 = 8;
/// `▐ ❚❚ Pause ▌`, a column, ` ‹‹ ` and ` ›› `.
const BUTTONS_WIDTH: u16 = 12 + 1 + 4 + 4;
/// The lists keep at least this many rows (borders included).
const LISTS_KEEP: u16 = 8;
/// From this many rows a wide window has a middle row (Recent, Played, More like this),
/// as tall as the main row. In a shorter window it's left out, and the main row and the
/// lists share the window evenly.
const MIDDLE_FROM: u16 = 36;
/// The equalizer, across the player's width, this tall in every style.
const EQ_ROWS: u16 = 4;
const EQ_MAX_BARS: usize = 128;
/// Song titles too long for the panel scroll by, after a pause.
const MARQUEE_SPEED: f64 = 5.0;
const MARQUEE_PAUSE: Duration = Duration::from_millis(1500);
const MARQUEE_GAP: &str = "     ";
/// The dot in the header pulses while the radio plays: a breath this many seconds long,
/// fading this far towards the page.
const PULSE: f32 = 2.0;
const PULSE_DEPTH: f32 = 0.7;

pub fn draw(frame: &mut Frame, state: &mut State) {
    state.hits = Default::default();
    // Under a popup, the rest is faded.
    let t = state.theme.clone();
    let under = if state.modal() { t.faded() } else { t.clone() };
    let area = frame.area();
    if under.background.is_some() || under.text != Color::Reset {
        let mut style = Style::new().fg(under.text);
        if let Some(background) = under.background {
            style = style.bg(background);
        }
        frame.render_widget(Block::new().style(style), area);
    }
    // Boxes without frames of their own: the whole app gets one, with the header and the
    // hints on its top and bottom edges.
    let cased = under.panel != under.background;
    if cased {
        let edge = Style::new().fg(under.border);
        frame.render_widget(Block::bordered().border_type(BorderType::Rounded).border_style(edge), area);
    }
    // Inside the app's frame, a column of the page each side of the boxes.
    let inner =
        if cased { Rect { x: area.x + EDGE, width: area.width.saturating_sub(2 * EDGE), ..area } } else { area };
    let inside = |rect: Rect| Rect { x: inner.x, width: inner.width, ..rect };
    let top = Top::plan(state, inner);
    let [header, boxes, mine, middle, body, hints] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Length(top.height),
        Constraint::Length(top.mine),
        Constraint::Length(top.middle),
        Constraint::Fill(1),
        Constraint::Length(1),
    ])
    .areas(area);
    let shown: &[usize] = if top.middle > 0 { &[MINE, RECENT, PLAYED, SIMILAR] } else { &[MINE] };
    state.keep_focus_on_screen(shown, top.lists);

    draw_header(frame, header, state, &under);
    draw_top(frame, inside(boxes), inside(mine), state, &under, &top);
    draw_middle(frame, inside(middle), state, &under);
    if top.lists {
        draw_lists(frame, inside(body), state, &under);
    }
    draw_hints(frame, hints, state, &under);
    match &state.popup {
        Some(Popup::Ffmpeg(_)) => draw_ffmpeg_popup(frame, state, &t),
        Some(Popup::Intro) => draw_intro(frame, state, &t),
        Some(Popup::SongMenu(_)) => draw_song_menu(frame, state, &t),
        Some(Popup::Qr(_)) => draw_qr(frame, state, &t),
        Some(Popup::Help) => draw_help(frame, state, &t),
        None => {}
    }
    draw_hover(frame, state, &t);
}

/// Lights up what's under the mouse pointer, so it's plain what can be clicked: a key,
/// button or back arrow turns the accent colour (one that's that colour already gets
/// underlined), a list row or the volume a faint bar. Drawn last, over everything else, with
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
        Some(Hover::Faint(area)) => buffer.set_style(area.intersection(buffer.area), Style::new().bg(t.selection_dim)),
        None => {}
    }
}

/// A box: the panel colour inside, on the page, in a thin rounded frame: faint around
/// the boxes you're not in (see [`Palette::faded_border`]), in the focus colour around
/// the one you're in. The two differ by 3:1 or more, so focus shows by brightness, not
/// only by hue.
///
/// [`Palette::faded_border`]: crate::theme::Palette::faded_border
fn framed(focused: bool, t: &Theme) -> Block<'static> {
    let mut frame = Style::new().fg(if focused { t.border_focus } else { t.border_faint });
    frame.bg = t.background;
    let mut inside = Style::new();
    inside.bg = t.panel;
    Block::bordered().border_set(LEFT_ONLY).border_style(frame).style(inside)
}

/// A box's frame: only a line on its left, along what's in it; the rest left blank.
const LEFT_ONLY: ratatui::symbols::border::Set = ratatui::symbols::border::Set {
    top_left: " ",
    top_right: " ",
    bottom_left: " ",
    bottom_right: " ",
    vertical_left: "│",
    vertical_right: " ",
    horizontal_top: " ",
    horizontal_bottom: " ",
};

/// The same for a box with a title: its top corner curves into the title.
const LEFT_TITLED: ratatui::symbols::border::Set = ratatui::symbols::border::Set { top_left: "╭", ..LEFT_ONLY };

/// Room inside a box, left and right: `side` columns on the right, one less on the
/// left, after its line.
fn sides(side: u16) -> Padding {
    Padding::new(side - 1, side, 0, 0)
}

fn search_rows(height: u16) -> u16 {
    if height >= SEARCH_BOX_FROM { 3 } else { 1 }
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
fn marquee(text: &str, width: usize, elapsed: Duration) -> (String, usize) {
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

/// The app's name on the left; your clock on the right.
/// termamp's name in the middle. On the left the dot, pulsing slowly while the radio
/// plays like a light on air, and how long the station has played or what's happening;
/// on the right the station count, ffmpeg and the clock.
fn draw_header(frame: &mut Frame, area: Rect, state: &State, t: &Theme) {
    // Each part with a space either side, so the app's frame runs between them.
    let name = Line::from(vec![" ".into(), "term".fg(t.accent).bold(), "amp".fg(t.text).bold(), " ".into()]);
    let width = (name.width() as u16).min(area.width);
    let name_area = Rect { x: area.x + (area.width - width) / 2, width, ..area };
    frame.render_widget(Paragraph::new(name), name_area);

    let dot = match &state.now {
        Some(now) if now.playback == Playback::Playing => {
            let seconds = now.started.map_or(0.0, |started| started.elapsed().as_secs_f32());
            t.accent_toward_page((1.0 - (seconds * TAU / PULSE).cos()) / 2.0 * PULSE_DEPTH)
        }
        _ => t.accent,
    };
    // After the frame's corner and a stroke of it; two columns of it before the name. The
    // dot stays; what follows it is cut to fit.
    let room = name_area.x.saturating_sub(area.x + EDGE + 2);
    let mut left = Line::from(vec![" ".into(), "◉".fg(dot)]);
    let status = status(state, t);
    let rest = usize::from(room).saturating_sub(left.width() + 1);
    if status.width() > 0 && rest >= 2 {
        let mut after = vec![" ".into()];
        after.extend(status.spans);
        left.spans.extend(truncate(Line::from(after), rest).spans);
    }
    left.push_span(" ");
    frame.render_widget(Paragraph::new(left), Rect { x: area.x + EDGE, width: room, ..area }.intersection(area));
    // Between the name and the corner: the frame's line, two columns before the status
    // and one after, unless the clock needs them.
    let between = area.right().saturating_sub(name_area.right() + 1);
    let room = usize::from(between.saturating_sub(2));
    let mut right = truncate(status_line(state, t, room.saturating_sub(3)), room);
    right.spans.insert(0, " ".into());
    right.push_span(" ");
    let width = right.width() as u16;
    let after = u16::from(between >= width + 3);
    frame.render_widget(
        Paragraph::new(right),
        Rect { x: area.right().saturating_sub(1 + after + width), width, ..area },
    );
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

#[cfg(test)]
mod tests;
