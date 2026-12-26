//! The screen: the layout (which box goes where), the header, the hints, and the light
//! under the mouse pointer. Drawing only reads [`State`]: it returns what it noted
//! ([`Hits`]: where things are to click, how far the lists scrolled, how many equalizer
//! bars fit), and [`State::on_drawn`] keeps it.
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
//! A six-column grid. At the top (see [`Top`]) the player takes three columns, the playlist
//! two and the globe one; under them Recent, Played and More like this take two each; and
//! the Library takes two, the lists beside it four. The rows of boxes take two fifths of
//! the height, two and one. A narrow or short window has fewer boxes.
//!
//! The boxes are a darker colour than the page, in faint frames; the box you're in has
//! one in the focus colour (see [`framed`]). The whole app has a frame too, with the
//! header and the hints on its top and bottom edges.

use std::f32::consts::TAU;
use std::time::{Duration, Instant};

use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Style, Stylize};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Paragraph};
use termamp_app::config::Clock;
use termamp_core::weather::clock;
use unicode_width::UnicodeWidthStr;

use crate::effects::whole_screen;
use crate::globe::MapStyle;
use crate::lists::browse::{Column, Source};
use crate::lists::view::{draw_lists, draw_middle};
use crate::player::state::{Ffmpeg, Playback};
use crate::popups::popup;
use crate::shared::{Ui, clickable, framed, key_hints, panel_padding, sides, spinner, truncate};
use crate::state::{Hits, IndexStatus, MINE, PLAYED, Pane, RECENT, SIMILAR, State, thousands};
use crate::theme::Theme;

mod top;

use top::*;

/// The screen is six columns wide. In the lists the Library takes two and the rest four (a
/// list of genres or countries two, its stations the rest).
pub(crate) const GRID: u16 = 6;
/// The header and the hints start this far in, and end this far from the right: the app
/// frame's corner and a stroke of its line.
const EDGE: u16 = 2;
/// From this many rows the search is a box like the lists (its borders and a line);
/// in a shorter window, a line, to leave the player room for its buttons.
const SEARCH_BOX_FROM: u16 = 20;
/// From this many rows the lists show; a shorter window has only the player and the
/// playlist, side by side or one over the other.
const LISTS_FROM: u16 = 30;
/// From this many columns the top is one row of boxes: the player, the playlist and the
/// globe. In a narrower window they stack (see [`Top`]).
const TOP_ROW_FROM: u16 = 120;
/// A player narrower than this puts the volume on a row of its own, under the buttons.
const PLAYER_NARROW: u16 = 52;
/// The lists keep at least this many rows (borders included).
const LISTS_KEEP: u16 = 8;
/// From this many rows a wide window has a middle row (Recent, Played, More like this),
/// as tall as the main row. In a shorter window it's left out, and the main row and the
/// lists share the window evenly.
const MIDDLE_FROM: u16 = 36;
/// The dot in the header pulses while the radio plays: a breath this many seconds long,
/// fading this far towards the page.
const PULSE: f32 = 2.0;
const PULSE_DEPTH: f32 = 0.7;

/// Draws the screen. First the state fits itself to the window (the keys stay off boxes
/// that don't show in it); then drawing reads it, and notes where things are; the state
/// keeps that; what's under the mouse pointer lights up; and last, the whole screen
/// opens or collapses, when the app does. If the pictures now have another size, they're
/// painted in it at once and the screen is drawn again, so they don't show as letters and
/// dots until the next tick.
pub fn draw(frame: &mut Frame, state: &mut State) {
    state.fit(frame.area());
    let hits = screen(frame, state);
    state.on_drawn(hits);
    if state.resize_pictures(Instant::now()) {
        frame.buffer_mut().reset();
        let hits = screen(frame, state);
        state.on_drawn(hits);
    }
    draw_hover(frame, state, &state.look.theme);
    whole_screen(frame.buffer_mut(), state);
}

impl State {
    /// Fits the state to a window of `area`: see [`State::keep_focus_on_screen`].
    pub fn fit(&mut self, area: Rect) {
        let top = Top::plan(self, inner(area, &self.look.theme));
        let shown: &[usize] = if top.middle > 0 { &[MINE, RECENT, PLAYED, SIMILAR] } else { &[MINE] };
        self.keep_focus_on_screen(shown, top.lists);
    }
}

/// Boxes without frames of their own: the whole app gets one, with the header and the
/// hints on its top and bottom edges.
fn cased(t: &Theme) -> bool {
    t.panel != t.background
}

/// Where the boxes go: inside the app's frame, a column of the page each side of them.
fn inner(area: Rect, t: &Theme) -> Rect {
    if cased(t) { Rect { x: area.x + EDGE, width: area.width.saturating_sub(2 * EDGE), ..area } } else { area }
}

/// The screen, from the state: it only reads it. Returns what it noted.
fn screen(frame: &mut Frame, state: &State) -> Hits {
    let mut hits = Hits { moving: state.effects.is_running(), ..Hits::default() };
    // Under a popup, the rest is faded.
    let t = &state.look.theme;
    let under = t.behind(state.modal());
    let area = frame.area();
    if under.background.is_some() || under.text != Color::Reset {
        let mut style = Style::new().fg(under.text);
        if let Some(background) = under.background {
            style = style.bg(background);
        }
        frame.render_widget(Block::new().style(style), area);
    }
    if cased(&under) {
        let edge = Style::new().fg(under.border);
        frame.render_widget(Block::bordered().border_type(BorderType::Rounded).border_style(edge), area);
    }
    let inner = inner(area, &under);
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

    let ui = &mut Ui::new(frame, &mut hits, &under);
    draw_header(ui, header, state);
    draw_top(ui, inside(boxes), inside(mine), state, &top);
    draw_middle(ui, inside(middle), state);
    if top.lists {
        draw_lists(ui, inside(body), state);
    }
    let (keys, help) = (hint_keys(state), !state.search.active);
    let message = state.message.as_ref().map(|(text, _)| text.as_str());
    self::hints(ui, hints, keys, help, message);
    popup(&mut Ui::new(frame, &mut hits, t), state);
    hits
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

fn search_rows(height: u16) -> u16 {
    if height >= SEARCH_BOX_FROM { 3 } else { 1 }
}

/// termamp's name in the middle. On the left the dot, pulsing slowly while the radio
/// plays like a light on air, red when the station won't play, and how long the station has played or what's happening;
/// on the right the station count, ffmpeg and the clock.
fn draw_header(ui: &mut Ui, area: Rect, state: &State) {
    let (t, frame) = (ui.t, &mut *ui.frame);
    // Each part with a space either side, so the app's frame runs between them.
    let name = Line::from(vec![" ".into(), "term".fg(t.accent).bold(), "amp".fg(t.text).bold(), " ".into()]);
    let width = (name.width() as u16).min(area.width);
    let name_area = Rect { x: area.x + (area.width - width) / 2, width, ..area };
    frame.render_widget(Paragraph::new(name), name_area);

    let dot = match &state.player.now {
        Some(now) if now.playback == Playback::Playing && !state.look.still => {
            let seconds = now.started.map_or(0.0, |started| started.elapsed().as_secs_f32());
            t.accent_toward_page((1.0 - (seconds * TAU / PULSE).cos()) / 2.0 * PULSE_DEPTH)
        }
        Some(now) if matches!(now.playback, Playback::Failed(_)) => t.error,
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

/// In the header, after the dot: how long it has played (dim while paused: the
/// button says Play), or what's happening, like a classic player's display.
fn status(state: &State, t: &Theme) -> Line<'static> {
    let Some(now) = &state.player.now else { return Line::default() };
    let busy = |what: String| Line::from(vec![spinner(state.clock).fg(t.accent), format!(" {what}").fg(t.dim)]);
    match &now.playback {
        Playback::Connecting => busy("connecting".into()),
        Playback::Buffering => busy("buffering".into()),
        Playback::Reconnecting { attempt, of } => busy(format!("retry {attempt}/{of}")),
        Playback::Failed(error) => Line::from(vec!["✗ ".fg(t.error), error.clone().fg(t.error)]),
        Playback::Playing | Playback::Stopped => {
            let Some(elapsed) = now.elapsed(Instant::now()) else { return Line::default() };
            let time = elapsed_label(elapsed);
            Line::from(if now.playback == Playback::Playing { time.fg(t.text).bold() } else { time.fg(t.dim) })
        }
    }
}

/// `01:51`, or `1:02:33` after an hour.
fn elapsed_label(elapsed: Duration) -> String {
    let seconds = elapsed.as_secs();
    let (hours, minutes, seconds) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    if hours > 0 { format!("{hours}:{minutes:02}:{seconds:02}") } else { format!("{minutes:02}:{seconds:02}") }
}

/// `66,964 stations · ffmpeg ✓ · 09:45`: the station count (or the list loading, or
/// failing), ffmpeg, your clock. The weather is under the globe. In at most `room`
/// columns: the least important parts make way first, and the clock always stays.
fn status_line(state: &State, t: &Theme, room: usize) -> Line<'static> {
    // Each part with how much it matters.
    let mut parts: Vec<(u8, Vec<Span<'static>>)> = Vec::new();
    match &state.index_status {
        IndexStatus::Loading => parts.push((3, vec![spinner(state.clock).fg(t.accent), " loading stations".fg(t.dim)])),
        IndexStatus::Downloading(n) => parts.push((
            3,
            vec![spinner(state.clock).fg(t.accent), format!(" downloading stations {}", thousands(*n)).fg(t.dim)],
        )),
        IndexStatus::Refreshing(_) => {
            parts.push((1, vec![spinner(state.clock).fg(t.accent), " updating stations".fg(t.dim)]));
        }
        IndexStatus::Ready => {
            if let Some(index) = &state.index {
                parts.push((1, vec![format!("{} stations", thousands(index.count(state.streams()))).fg(t.dim)]));
            }
        }
        IndexStatus::Failed(_) => parts.push((3, vec!["station list unavailable".fg(t.warn)])),
    }
    parts.push(match &state.player.ffmpeg {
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

/// The keys that work in the box you're in, for the hint line. The keys that work
/// everywhere (space, /, q) aren't here: they're in the help, and space has its button.
fn hint_keys(state: &State) -> &'static [(&'static str, &'static str)] {
    let focused = state.focused();
    if state.search.active {
        &[("type", "search"), ("#tag", "tags"), ("⏎", "done"), ("esc", "close"), ("↑↓", "move")]
    } else if state.search.results.is_some() && state.pane() == Pane::Box(MINE) {
        &[("⏎", "play"), ("f", "add"), ("s", "sort"), ("esc", "clear")]
    } else if focused.is_some_and(|column| column.source.is_favorites()) {
        &[("⏎", "play"), ("←→", "station"), ("f", "remove"), ("c", "share"), ("J/K", "reorder"), ("u", "undo")]
    } else if focused.is_some_and(|column| column.source == Source::Played) {
        &[("⏎", "open the song"), ("L", "like"), ("v", "liked only"), ("tab", "next"), ("esc", "back")]
    } else if state.pane() == Pane::Box(RECENT) {
        &[("⏎", "play"), ("f", "add"), ("s", "sort"), ("tab", "next"), ("esc", "back")]
    } else if focused.is_some_and(|column| column.source == Source::Similar) {
        &[("⏎", "play"), ("f", "add"), ("r", "refresh"), ("tab", "next"), ("esc", "back")]
    } else if focused.is_some_and(|column| column.source.is_liked()) {
        &[("⏎", "open the song"), ("L", "unlike"), ("v", "all played"), ("u", "undo")]
    } else if focused.is_some_and(Column::lists_stations) {
        &[("⏎", "play"), ("f", "add"), ("←→", "columns"), ("s", "sort"), ("n/p", "station")]
    } else {
        &[("↑↓", "move"), ("→", "open"), ("n/p", "station")]
    }
}

/// The hint line, on the app frame's bottom edge: the box's `keys`, then `? help` (with
/// `help`), each one clickable; on the right what's been said (`message`), so the hints
/// stay where they are. The box's last keys make way for the help and the message.
fn hints(ui: &mut Ui, area: Rect, keys: &[(&str, &str)], help: bool, message: Option<&str>) {
    let t = ui.t;
    // Each part with a space either side.
    let area = Rect { x: area.x + EDGE, width: area.width.saturating_sub(2 * EDGE), ..area };
    let width = usize::from(area.width);
    let message = message.map(|message| {
        let mut line = truncate(Line::from(message.to_string().fg(t.accent)), width.saturating_sub(4));
        line.spans.insert(0, " ".into());
        line.push_span(" ");
        line
    });
    let message_width = message.as_ref().map_or(0, |message| message.width() + 1);
    let room = width.saturating_sub(message_width + 2);
    let mut keys = keys.to_vec();
    if help {
        keys.push(("?", "help"));
        let wide =
            |keys: &[(&str, &str)]| 1 + keys.iter().map(|(key, label)| key.width() + label.width() + 4).sum::<usize>();
        while keys.len() > 1 && wide(&keys) > room + 3 {
            keys.remove(keys.len() - 2);
        }
    }
    let (mut line, spots) = key_hints(&keys, room, " ", t);
    line.push_span(" "); // before the frame's line goes on
    ui.text(area, line);
    clickable(&mut ui.hits.keys, area, spots);
    if let Some(message) = message {
        let width = message.width() as u16;
        let message_area = Rect { x: area.right().saturating_sub(width), width, ..area };
        ui.text(message_area.intersection(area), message);
    }
}

#[cfg(test)]
pub(crate) mod tests;
