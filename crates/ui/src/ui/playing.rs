//! What's playing, row by row: the name (in big letters), its tags, the equalizer, the
//! song, the buttons and the volume. And how long it has played, for the header.

use super::*;

/// The station's name in big letters, in a box `width` columns wide and `rows` rows for
/// the name: on one line or two, cut short with "…" when it's longer. None if there's no
/// room, or the font hasn't its letters.
pub(super) fn big_name(state: &State, width: u16, rows: usize) -> Option<Vec<String>> {
    let name = state.now.as_ref()?.station.display_name();
    let inner = width.saturating_sub(1 + 2 * panel_padding(width));
    bigtext::render(name, inner.saturating_sub(BIG_STAR_GAP + 1), rows / bigtext::LINE)
}

/// The columns between big letters and the ☆ after them.
pub(super) const BIG_STAR_GAP: u16 = 2;

/// The station's name in plain letters, and the ☆ after it.
pub(super) fn draw_name(frame: &mut Frame, row: Rect, state: &mut State, t: &Theme) {
    let Some(now) = &state.now else { return };
    let name = now.station.display_name().to_string();
    let name = if now.playback == Playback::Stopped { name.fg(t.dim) } else { name.fg(t.text).bold() };
    let name = truncate(Line::from(name), usize::from(row.width.saturating_sub(2)));
    let width = name.width() as u16;
    frame.render_widget(Paragraph::new(name), Rect { width, ..row });
    draw_star(frame, Rect { x: row.x + width + 1, width: 1, ..row }.intersection(row), state, t);
}

/// The station's name in big letters (from [`big_name`]), and a small ☆ after its first
/// line, at the top.
pub(super) fn draw_big_name(frame: &mut Frame, area: Rect, state: &mut State, t: &Theme, letters: Vec<String>) {
    let Some(now) = &state.now else { return };
    let color = if now.playback == Playback::Stopped { t.dim } else { t.text };
    let width = letters.first().map_or(0, |row| row.width() as u16).min(area.width);
    let lines: Vec<Line> = letters.into_iter().map(|row| Line::from(row.fg(color))).collect();
    frame.render_widget(Paragraph::new(lines), area);
    draw_star(
        frame,
        Rect { x: area.x + width + BIG_STAR_GAP, width: 1, height: 1, ..area }.intersection(area),
        state,
        t,
    );
}

/// `its · tags` under the name, as many as fit. A click on a tag lists the stations
/// with it.
/// The station's tags under its name, each a button that lists the stations with it.
/// With `with_place` (there's no globe), where the station is, its time and weather on
/// the right.
pub(super) fn draw_tags(frame: &mut Frame, row: Rect, state: &mut State, t: &Theme, with_place: bool) {
    if state.now.is_none() {
        return;
    }
    let mut row = row;
    // The place has what the first tag leaves, half the row at least; with no tags, all of it.
    let first = state.now.as_ref().and_then(|now| now.station.tag_list().next()).map(|tag| tag.width() as u16);
    let room = first.map_or(row.width, |first| row.width.saturating_sub(first + 3).max(row.width / 2));
    if let Some(place) = with_place.then(|| place_line(state, t, usize::from(room), Caption::All)).flatten() {
        let width = place.width() as u16;
        frame.render_widget(Paragraph::new(place), Rect { x: row.right() - width, width, ..row });
        row.width = row.width.saturating_sub(width + 3);
    }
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
        tags.push((Rect { x: row.x + x + gap, width, ..row }, Action::SearchTag(i)));
        spans.push(tag.fg(t.dim));
        x += gap + width;
    }
    frame.render_widget(Paragraph::new(Line::from(spans)), row);
    state.hits.buttons.extend(tags);
}

/// The ☆ after the station's name, ★ once it's in the playlist: a button that adds it to
/// the playlist or takes it out.
pub(super) fn draw_star(frame: &mut Frame, at: Rect, state: &mut State, t: &Theme) {
    let Some(now) = &state.now else { return };
    if at.is_empty() {
        return;
    }
    let star = if state.is_favorite(&now.station.stationuuid) { "★".fg(t.star) } else { "☆".fg(t.dim) };
    frame.render_widget(Paragraph::new(star), at);
    state.hits.buttons.push((at, Action::ToggleFavoritePlaying));
}

/// In the header, after the dot: how long it has played (dim while paused: the
/// button says Play), or what's happening, like a classic player's display.
pub(super) fn status(state: &State, t: &Theme) -> Line<'static> {
    let Some(now) = &state.now else { return Line::default() };
    let busy = |what: String| Line::from(vec![spinner(state).fg(t.accent), format!(" {what}").fg(t.dim)]);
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
pub(super) fn elapsed_label(elapsed: Duration) -> String {
    let seconds = elapsed.as_secs();
    let (hours, minutes, seconds) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    if hours > 0 { format!("{hours}:{minutes:02}:{seconds:02}") } else { format!("{minutes:02}:{seconds:02}") }
}

/// `♪ Song title  ♡` on the left, scrolling when it's too long: click the song to look
/// it up (as `o`), the heart (or press L) to like it. The format on the right.
pub(super) fn draw_song(frame: &mut Frame, row: Rect, state: &mut State, t: &Theme) {
    let Some(now) = &state.now else { return };
    let format = format_line(now, &state.ffmpeg, t);
    let beside = usize::from(row.width).saturating_sub(format.width() + 4);
    let (room, with_format) =
        if format.width() > 0 && beside >= 16 { (beside, true) } else { (usize::from(row.width), false) };
    let (mut song_at, mut heart) = (None, None);
    if let Some(title) = now.title.as_ref().filter(|_| now.playback == Playback::Playing) {
        // "♪ " before the title, "  ♡" after it.
        let (song, start) = marquee(title, room.saturating_sub(5), now.title_since.elapsed());
        let mark = if state.is_liked(title) { "♥".fg(t.star) } else { "♡".fg(t.dim) };
        let heart_x = row.x + 2 + song.width() as u16 + 2;
        let mut spans = vec!["♪ ".fg(t.accent)];
        spans.extend(song_spans(title, &song, start, t));
        spans.extend(["  ".into(), mark]);
        let line = Line::from(spans);
        frame.render_widget(Paragraph::new(line), Rect { width: room as u16, ..row });
        song_at = Some(Rect { width: (2 + song.width() as u16).min(room as u16), ..row });
        if heart_x < row.x + room as u16 {
            heart = Some(Rect { x: heart_x, width: 1, ..row });
        }
    }
    if with_format {
        let width = format.width() as u16;
        frame.render_widget(Paragraph::new(format), Rect { x: row.right() - width, width, ..row });
    }
    if let Some(song) = song_at {
        state.hits.buttons.push((song, Action::OpenPlayingSong));
    }
    if let Some(heart) = heart {
        state.hits.buttons.push((heart, Action::Like));
    }
}

/// The song in colour, bold: `Artist - Title`, the artist in the accent colour, the dash
/// dim, the title in the text colour; with no dash, all of it in the accent colour.
/// `shown` is the part that fits, from character `start` on (see `marquee`).
pub(super) fn song_spans(title: &str, shown: &str, start: usize, t: &Theme) -> Vec<Span<'static>> {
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

/// Pause (or Play), on a block of colour, then Previous and Next, only their symbols;
/// the volume, a line that fills up, on the right. Before anything plays: Play, for the station you played
/// last.
pub(super) fn draw_controls(frame: &mut Frame, row: Rect, state: &mut State, t: &Theme, with_volume: bool) {
    // The buttons, a space, the station Play plays (before anything has), two spaces,
    // the volume. The room stays when something plays, so nothing moves.
    let bar = row.right().saturating_sub(row.x + BUTTONS_WIDTH + 2 + LAST_ROOM + 2 + VOLUME_LABEL).min(VOLUME_BAR);
    let mut left_end = row.right();
    if with_volume && bar >= VOLUME_MIN {
        let start = row.right() - (VOLUME_LABEL + bar);
        draw_volume_bar(frame, Rect { x: start, width: VOLUME_LABEL + bar, ..row }, state, t);
        left_end = start.saturating_sub(2);
    }

    let buttons: Vec<(&str, Action)> = match &state.now {
        Some(now) => {
            let play = if now.playback.is_active() { " ❚❚ Pause " } else { "  ▶ Play  " };
            vec![(play, Action::PlayPause), (" ‹‹ ", Action::Previous), (" ›› ", Action::Next)]
        }
        None if !state.library.recent.is_empty() => vec![("  ▶ Play  ", Action::PlayPause)],
        None => Vec::new(),
    };
    let mut x = row.x;
    for (label, button) in buttons {
        let main = button == Action::PlayPause;
        let line = if main {
            let label = label.fg(t.on_accent).bg(t.accent).bold();
            Line::from(vec!["▐".fg(t.accent), label, "▌".fg(t.accent)])
        } else {
            Line::from(label.fg(t.text))
        };
        let width = line.width() as u16;
        if x + width > row.right() {
            break;
        }
        let area = Rect { x, width, ..row };
        frame.render_widget(Paragraph::new(line), area);
        // What a click presses and the pointer lights up; of Play, the label on its colour.
        let area = if main { Rect { x: x + 1, width: width - 2, ..row } } else { area };
        state.hits.buttons.push((area, button));
        x += width + u16::from(main);
    }
    // Before anything has played, which station Play plays.
    let Some(last) = state.library.recent.first().filter(|_| state.now.is_none()) else { return };
    let after = Line::from(last.display_name().to_string().fg(t.dim));
    let x = x + 1;
    let after = truncate(after, usize::from(left_end.saturating_sub(x)));
    let width = after.width() as u16;
    frame.render_widget(Paragraph::new(after), Rect { x, width, ..row });
}

/// The columns kept after the buttons for the station Play plays.
const LAST_ROOM: u16 = 11;

/// The columns `vol ` and ` 100%` take around the volume's line.
pub(super) const VOLUME_LABEL: u16 = 4 + 5;

/// The volume on a row of its own, across the player: a narrow window's.
pub(super) fn draw_volume(frame: &mut Frame, row: Rect, state: &mut State, t: &Theme) {
    if row.width >= VOLUME_LABEL + VOLUME_MIN {
        draw_volume_bar(frame, row, state, t);
    }
}

/// `vol ━━━━━━━━━━━━──────── 60%` across `area`: a line that fills up. A click on the
/// line sets it.
pub(super) fn draw_volume_bar(frame: &mut Frame, area: Rect, state: &mut State, t: &Theme) {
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
pub(super) fn format_line(now: &NowPlaying, ffmpeg: &Ffmpeg, t: &Theme) -> Line<'static> {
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

/// Equalizer bars across `area`, side by side: a column wide, or two in lit `segments`
/// (a few are wider when the width doesn't divide evenly), graded in the theme's
/// colours, with a fading afterglow where they fell from and marks that hold recent
/// peaks. Returns where they are.
pub(super) fn draw_bars(frame: &mut Frame, area: Rect, state: &mut State, t: &Theme, segments: bool) -> Rect {
    let rows = usize::from(area.height);
    let bar = if segments { 2 } else { 1 };
    let count = usize::from(area.width / bar).min(EQ_MAX_BARS);
    if rows == 0 || count < 4 {
        return Rect::default();
    }
    state.eq_bars = count;
    // Where a bar starts; the next one's start is its end.
    let start = |i: usize| area.x + (i * usize::from(area.width) / count) as u16;
    let bottom = area.bottom() - 1;
    let buffer = frame.buffer_mut();
    let eighths = |share: f32| (share * (rows * 8) as f32).round() as usize;
    for (i, heights) in state.meter.bars(count).into_iter().enumerate() {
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
    area
}
