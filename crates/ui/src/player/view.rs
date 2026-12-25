//! The player's components. Each draws one thing from only what it needs, and notes
//! what can be clicked. Which rows the player has is planned here too
//! ([`player_rows`]); `view::top` hands each component its part of the state.

use ratatui::layout::Rect;
use ratatui::style::{Style, Stylize};
use ratatui::text::{Line, Span};
use termamp_core::station::{LOSSLESS, Station};
use unicode_width::UnicodeWidthStr;

use super::bigtext;
use super::equalizer::{self, Meter};
use super::state::{Ffmpeg, NowPlaying, Playback, Player};
use crate::action::Action;
use crate::effects::static_on;
use crate::globe::state::Spot;
use crate::globe::view::{Caption, place_line};
use crate::shared::{MARQUEE_GAP, Ui, marquee, panel_padding, truncate};
use crate::theme::Theme;

/// The equalizer, across the player's width, this tall in every style.
pub const EQ_ROWS: u16 = 4;
const EQ_MAX_BARS: usize = 128;
/// Eighths of a cell, empty to full: the equalizer's bars.
const BLOCKS: [&str; 9] = [" ", "▁", "▂", "▃", "▄", "▅", "▆", "▇", "█"];
/// The columns between big letters and the star after them.
const BIG_STAR_GAP: u16 = 2;
/// The star after big letters, in their dots, so its top is theirs (a ★ sits lower in its
/// cell than the letters do): five dots wide and four tall, on two rows. (Three by
/// three read as an A.)
pub const BIG_STAR: [&str; 2] = ["▄▄█▄▄", " █▀█ "];
/// `▐ ❚❚ Pause ▌`, a column, ` ‹‹ ` and ` ›› `.
const BUTTONS_WIDTH: u16 = 12 + 1 + 4 + 4;
/// The columns kept after the buttons for the station Play plays.
const LAST_ROOM: u16 = 11;
/// The columns `vol ` and ` 100%` take around the volume's line.
pub const VOLUME_LABEL: u16 = 4 + 5;
/// The volume's line: its cells (each 5%), and the fewest it's drawn with.
const VOLUME_BAR: u16 = 20;
const VOLUME_MIN: u16 = 8;

/// A row of the player.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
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

/// The player's rows, each with how much it matters: in a short window the least
/// important make way, the padding first, then the song's second rows of room, the
/// equalizer's fourth row, the song's first rows of room, then the big letters of the
/// name. In a `narrow` window the volume has a row of its own, under the buttons. The
/// name in big letters and its tags always count, playing or not, in big letters or
/// not, so the rows under them stay where they are when a station starts.
pub fn player_parts(player: &Player, narrow: bool) -> Vec<(Part, u8)> {
    use Part::*;
    let mut rows = vec![(Pad, 2), (Name, 20)];
    rows.extend(std::iter::repeat_n((NameMore, 8), bigtext::LINE * bigtext::LINES - 1));
    rows.extend([(Tags, 9), (Gap, 5)]);
    // The equalizer keeps three rows before the song loses its room; its fourth goes
    // early. Off, it keeps its place, so nothing moves, but all rows but one go early.
    let off = player.eq_style == equalizer::Style::Off;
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
pub fn player_rows(player: &Player, narrow: bool, budget: u16) -> Vec<Part> {
    let budget = usize::from(budget);
    let mut rows = player_parts(player, narrow);
    while rows.len() > budget {
        // The last of the least important.
        let least = rows.iter().enumerate().rev().min_by_key(|(_, (_, matters))| *matters).map_or(0, |(i, _)| i);
        rows.remove(least);
    }
    let mut rows: Vec<Part> = rows.into_iter().map(|(part, _)| part).collect();
    // What isn't there leaves its rows spare: big letters need whole lines of rows, and
    // before anything plays there's no name, and no tags.
    let name = 1 + rows.iter().filter(|part| **part == Part::NameMore).count();
    let keep = if player.now.is_some() { (name / bigtext::LINE * bigtext::LINE).saturating_sub(1) } else { 0 };
    let mut more = 0;
    rows.retain(|part| {
        more += usize::from(*part == Part::NameMore);
        *part != Part::NameMore || more <= keep
    });
    if player.now.is_none() {
        rows.retain(|part| *part != Part::Tags);
    }
    // The name and its tags at the top, the buttons at the bottom; what's spare between.
    let spare = budget - rows.len();
    let top =
        rows.iter().rposition(|part| matches!(part, Part::Name | Part::NameMore | Part::Tags)).map_or(0, |i| i + 1);
    rows.splice(top..top, std::iter::repeat_n(Part::Gap, spare));
    rows
}

/// The station's name in big letters, for a player `width` columns wide with `rows`
/// rows for it: on one line or two, cut short with "…" when it's longer. None if
/// there's no room, or the font hasn't its letters.
pub fn big_letters(name: &str, width: u16, rows: usize) -> Option<Vec<String>> {
    let inner = width.saturating_sub(1 + 2 * panel_padding(width));
    bigtext::render(name, inner.saturating_sub(BIG_STAR_GAP + 5), rows / bigtext::LINE)
}

/// Before anything plays, on the name's row: `Good evening   pick a station to start`,
/// by the `hour` where you are. With a `spot` (there's no globe), your city, its time
/// and weather on the right.
pub fn greeting(ui: &mut Ui, row: Rect, hour: i64, spot: Option<&Spot>) {
    let t = ui.t;
    let greeting = match hour {
        5..=11 => "Good morning",
        12..=17 => "Good afternoon",
        18..=22 => "Good evening",
        _ => "Late-night radio",
    };
    let left = Line::from(vec![greeting.fg(t.text).bold(), "   pick a station to start".fg(t.dim)]);
    let room = usize::from(row.width).saturating_sub(left.width() + 4);
    if let Some(place) = spot.and_then(|spot| place_line(spot, t, room, Caption::All)) {
        let width = place.width() as u16;
        ui.text(Rect { x: row.right() - width, width, ..row }, place);
    }
    let width = row.width.min(left.width() as u16);
    ui.text(Rect { width, ..row }, truncate(left, usize::from(row.width)));
}

/// The station's name in plain letters, dim when it's stopped, and the ☆ after it. Another
/// station's comes in through static, `step` steps into clearing.
pub fn name(ui: &mut Ui, row: Rect, name: &str, stopped: bool, favorite: bool, step: Option<u8>) {
    let t = ui.t;
    let name = if stopped { name.to_string().fg(t.dim) } else { name.to_string().fg(t.text).bold() };
    let name = truncate(Line::from(name), usize::from(row.width.saturating_sub(2)));
    let width = name.width() as u16;
    ui.text(Rect { width, ..row }, name);
    if let Some(step) = step {
        static_on(ui.frame.buffer_mut(), Rect { width, ..row }, step, t);
    }
    star(ui, Rect { x: row.x + width + 1, width: 1, ..row }.intersection(row), favorite);
}

/// The station's name in big letters (from [`big_letters`]), and a small star after its
/// first line, at the top, in the letters' dots: in the star colour once the station is
/// in the playlist, dim before. A button that adds it or takes it out. The static as in
/// [`name`].
pub fn big_name(ui: &mut Ui, area: Rect, letters: Vec<String>, stopped: bool, favorite: bool, step: Option<u8>) {
    let t = ui.t;
    let color = if stopped { t.dim } else { t.text };
    let width = letters.first().map_or(0, |row| row.width() as u16).min(area.width);
    let lines: Vec<Line> = letters.into_iter().map(|row| Line::from(row.fg(color))).collect();
    ui.text(area, lines);
    if let Some(step) = step {
        static_on(ui.frame.buffer_mut(), area, step, t);
    }
    let at = Rect { x: area.x + width + BIG_STAR_GAP, width: 5, height: 2, ..area }.intersection(area);
    if at.is_empty() {
        return;
    }
    let star = if favorite { t.star } else { t.dim };
    ui.text(at, BIG_STAR.map(|row| Line::from(row.fg(star))).to_vec());
    ui.hits.buttons.push((at, Action::ToggleFavoritePlaying));
}

/// The ☆ after the station's name, ★ once it's in the playlist: a button that adds it to
/// the playlist or takes it out.
pub fn star(ui: &mut Ui, at: Rect, favorite: bool) {
    if at.is_empty() {
        return;
    }
    let star = if favorite { "★".fg(ui.t.star) } else { "☆".fg(ui.t.dim) };
    ui.text(at, star);
    ui.hits.buttons.push((at, Action::ToggleFavoritePlaying));
}

/// `its · tags` under the name, as many as fit, each a button that lists the stations
/// with it. With a `spot` (when there's no globe), where the station is, its time and
/// weather on the right: in what the first tag leaves, half the row at least.
pub fn tags(ui: &mut Ui, row: Rect, station: &Station, spot: Option<&Spot>) {
    let t = ui.t;
    let mut row = row;
    let first = station.tag_list().next().map(|tag| tag.width() as u16);
    let room = usize::from(first.map_or(row.width, |first| row.width.saturating_sub(first + 3).max(row.width / 2)));
    if let Some(place) = spot.and_then(|spot| place_line(spot, t, room, Caption::All)) {
        let width = place.width() as u16;
        ui.text(Rect { x: row.right() - width, width, ..row }, place);
        row.width = row.width.saturating_sub(width + 3);
    }
    let mut spans = Vec::new();
    let mut x = 0;
    for (i, tag) in station.tag_list().enumerate() {
        let gap = if i == 0 { 0 } else { 3 }; // " · "
        let width = tag.width() as u16;
        if x + gap + width > row.width {
            break;
        }
        if gap > 0 {
            spans.push(" · ".fg(t.dim));
        }
        ui.hits.buttons.push((Rect { x: row.x + x + gap, width, ..row }, Action::SearchTag(i)));
        spans.push(tag.fg(t.dim));
        x += gap + width;
    }
    ui.text(row, Line::from(spans));
}

/// `♪ Song title  ♡` on the left, scrolling when it's too long (cut with "…" instead
/// when `still`, motion off): click the song to look it up (as `o`), the heart to like
/// it (♥ once it's `liked`). A new song's title types itself in, up to the part `typed`.
/// The format on the right.
pub fn song(ui: &mut Ui, row: Rect, now: &NowPlaying, ffmpeg: &Ffmpeg, liked: bool, still: bool, typed: Option<f32>) {
    let t = ui.t;
    let format = format_line(now, ffmpeg, t);
    let beside = usize::from(row.width).saturating_sub(format.width() + 4);
    let (room, with_format) =
        if format.width() > 0 && beside >= 16 { (beside, true) } else { (usize::from(row.width), false) };
    if let Some(title) = now.title.as_ref().filter(|_| now.playback == Playback::Playing) {
        // "♪ " before the title, "  ♡" after it.
        let song = if still {
            truncate(Line::from(song_spans(title, title, 0, t)), room.saturating_sub(5))
        } else {
            let (song, start) = marquee(title, room.saturating_sub(5), now.title_since.elapsed());
            Line::from(song_spans(title, &song, start, t))
        };
        let width = song.width() as u16;
        let mark = if liked { "♥".fg(t.star) } else { "♡".fg(t.dim) };
        let heart_x = row.x + 2 + width + 2;
        let mut spans = vec!["♪ ".fg(t.accent)];
        spans.extend(song.spans);
        spans.extend(["  ".into(), mark]);
        let line = Line::from(spans);
        let shown = typed.map_or(room, |part| (line.width() as f32 * part) as usize).min(room) as u16;
        ui.text(Rect { width: shown, ..row }, line);
        if typed.is_some() {
            let cursor = Rect { x: row.x + shown, width: 1, ..row }.intersection(row);
            ui.text(cursor, "▌".fg(t.accent));
        }
        let song_at = Rect { width: (2 + width).min(room as u16), ..row };
        ui.hits.buttons.push((song_at, Action::OpenPlayingSong));
        if heart_x < row.x + room as u16 {
            ui.hits.buttons.push((Rect { x: heart_x, width: 1, ..row }, Action::LikePlaying));
        }
    }
    if with_format {
        let width = format.width() as u16;
        ui.text(Rect { x: row.right() - width, width, ..row }, format);
    }
}

/// The song in colour, bold: `Artist - Title`, the artist in the accent colour, the dash
/// dim, the title in the text colour; with no dash, all of it in the accent colour.
/// `shown` is the part that fits, from character `start` on (see `marquee`).
pub fn song_spans(title: &str, shown: &str, start: usize, t: &Theme) -> Vec<Span<'static>> {
    let length = title.chars().count();
    let dash =
        [" - ", " – ", " — "].iter().filter_map(|dash| title.find(dash)).min().map(|at| title[..at].chars().count());
    let artist = Style::new().fg(t.accent).bold();
    let style_at = |i: usize| match dash {
        _ if i >= length => Style::new(), // the gap before it comes round again
        Some(at) if i < at => artist,
        Some(at) if i < at + 3 => Style::new().fg(t.dim),
        Some(_) => Style::new().fg(t.text).bold(),
        None => artist,
    };
    let cycle = length + MARQUEE_GAP.chars().count();
    let mut spans = Vec::new();
    let mut run = String::new();
    let mut style = Style::new();
    for (j, ch) in shown.chars().enumerate() {
        let here = style_at((start + j) % cycle);
        if here != style && !run.is_empty() {
            spans.push(Span::styled(std::mem::take(&mut run), style));
        }
        style = here;
        run.push(ch);
    }
    spans.push(Span::styled(run, style));
    spans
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

/// The buttons, a space, the station Play plays (before anything has, the one played
/// `last`), two spaces, the `volume` (unless it has a row of its own). The room for the
/// station stays when something plays, so nothing moves.
///
/// `playing`: `Some` whether the station is active, or `None` before anything has played.
pub fn controls(ui: &mut Ui, row: Rect, playing: Option<bool>, last: Option<&str>, volume: Option<f32>) {
    let bar = row.right().saturating_sub(row.x + BUTTONS_WIDTH + 2 + LAST_ROOM + 2 + VOLUME_LABEL).min(VOLUME_BAR);
    let mut left_end = row.right();
    if let Some(volume) = volume.filter(|_| bar >= VOLUME_MIN) {
        let start = row.right() - (VOLUME_LABEL + bar);
        volume_bar(ui, Rect { x: start, width: VOLUME_LABEL + bar, ..row }, volume);
        left_end = start.saturating_sub(2);
    }
    let x = play_buttons(ui, row, playing, last.is_some()) + 1;
    let Some(last) = last.filter(|_| playing.is_none()) else { return };
    let after = truncate(Line::from(last.to_string().fg(ui.t.dim)), usize::from(left_end.saturating_sub(x)));
    let width = after.width() as u16;
    ui.text(Rect { x, width, ..row }, after);
}

/// Play/Pause, then Previous and Next once something has played. Before anything has
/// played, Play appears alone if there's a last station. Returns where the buttons end.
///
/// `playing`: `Some` whether the station is active, or `None` before anything has played.
pub fn play_buttons(ui: &mut Ui, row: Rect, playing: Option<bool>, has_last: bool) -> u16 {
    if playing.is_none() && !has_last {
        return row.x;
    }
    let label = if playing.unwrap_or(false) { " ❚❚ Pause " } else { "  ▶ Play  " };
    let mut x = row.x;
    if x + 12 > row.right() {
        return x;
    }
    ui.primary_button(Rect { x, width: 12, ..row }, label, Action::PlayPause);
    x += 13; // the button, and a space after it
    if playing.is_none() {
        return x;
    }
    for (label, action) in [(" ‹‹ ", Action::Previous), (" ›› ", Action::Next)] {
        if x + 4 > row.right() {
            break;
        }
        ui.button(Rect { x, width: 4, ..row }, label, action);
        x += 4;
    }
    x
}

/// `vol ━━━━━━━━━━━━──────── 60%` across `area`: a line that fills up. A click on the
/// line sets it. Nothing in too little room.
pub fn volume_bar(ui: &mut Ui, area: Rect, volume: f32) {
    if area.width < VOLUME_LABEL + VOLUME_MIN {
        return;
    }
    let t = ui.t;
    let bar = area.width - VOLUME_LABEL;
    let filled = (volume * f32::from(bar)).round() as u16;
    let line = Line::from(vec![
        "vol ".fg(t.dim),
        "━".repeat(usize::from(filled)).fg(t.accent),
        "─".repeat(usize::from(bar - filled)).fg(t.border),
        format!(" {:>3}%", (volume * 100.0).round() as u32).fg(t.dim),
    ]);
    ui.text(area, line);
    ui.hits.volume = Rect { x: area.x + 4, width: bar, ..area };
}

/// The equalizer across `area`, in its `style`; off, a note that says how to bring it
/// back. A click on it changes the style. Returns how many bars it has room for, if it
/// drew bars.
pub fn equalizer(ui: &mut Ui, area: Rect, style: equalizer::Style, meter: &Meter) -> Option<usize> {
    let bars = match style {
        equalizer::Style::Bar => bars(ui, area, meter, false),
        equalizer::Style::Led => bars(ui, area, meter, true),
        equalizer::Style::Off => {
            let t = ui.t;
            let note = Line::from(vec!["equalizer off · ".fg(t.dim), "e".fg(t.accent), " or click to show".fg(t.dim)]);
            let middle = Rect { y: area.y + area.height.saturating_sub(1) / 2, height: 1, ..area };
            ui.text(middle.intersection(area), note);
            ui.hits.equalizer = area;
            return None;
        }
    };
    ui.hits.equalizer = if bars.is_some() { area } else { Rect::default() };
    bars
}

/// Equalizer bars across `area`, side by side: a column wide, or two in lit `segments`
/// (a few are wider when the width doesn't divide evenly), graded in the theme's
/// colours, with a fading afterglow where they fell from and marks that hold recent
/// peaks. Returns how many, or None if there's no room.
fn bars(ui: &mut Ui, area: Rect, meter: &Meter, segments: bool) -> Option<usize> {
    let rows = usize::from(area.height);
    let bar = if segments { 2 } else { 1 };
    let count = usize::from(area.width / bar).min(EQ_MAX_BARS);
    if rows == 0 || count < 4 {
        return None;
    }
    let t = ui.t;
    // Where a bar starts; the next one's start is its end.
    let start = |i: usize| area.x + (i * usize::from(area.width) / count) as u16;
    let bottom = area.bottom() - 1;
    let buffer = ui.frame.buffer_mut();
    let eighths = |share: f32| (share * (rows * 8) as f32).round() as usize;
    for (i, heights) in meter.bars(count).into_iter().enumerate() {
        let (top, glow, peak) = (eighths(heights.level), eighths(heights.glow), eighths(heights.peak));
        for row in 0..rows {
            let fill = top.saturating_sub(row * 8).min(8);
            let glow_fill = glow.saturating_sub(row * 8).min(8);
            let peak_here = peak > top + 2 && peak > row * 8 && peak <= (row + 1) * 8;
            let height = (row as f32 + 0.5) / rows as f32;
            // Brightest right above the bar, fading to nothing at the afterglow's top.
            let strength = (heights.glow - row as f32 / rows as f32) / (heights.glow - heights.level).max(f32::EPSILON);
            // Where the bar's top cuts a cell and the afterglow fills the rest of it, the
            // afterglow is the cell's background.
            let mut under = None;
            let (symbol, color) = if segments {
                // A segment, a sliver of gap above it: lit from half full; unlit, still
                // there, dim, as on a hi-fi.
                let color = if fill >= 4 {
                    t.equalizer(height)
                } else if peak_here {
                    t.peak
                } else if glow_fill >= 4 {
                    t.afterglow(height, strength)
                } else {
                    t.border
                };
                ("▆", color)
            } else if fill > 0 {
                if fill < 8 && glow >= (row + 1) * 8 {
                    under = Some(t.afterglow(height, strength));
                }
                (BLOCKS[fill], t.equalizer(height))
            } else if peak_here {
                (if peak - row * 8 >= 5 { "▔" } else { "▁" }, t.peak)
            } else if glow_fill > 0 {
                (BLOCKS[glow_fill], t.afterglow(height, strength))
            } else if row == 0 {
                ("▁", t.border)
            } else {
                continue;
            };
            for x in start(i)..start(i + 1) {
                if let Some(cell) = buffer.cell_mut((x, bottom - row as u16)) {
                    cell.set_symbol(symbol).set_fg(color);
                    if let Some(under) = under {
                        cell.set_bg(under);
                    }
                }
            }
        }
    }
    Some(count)
}
