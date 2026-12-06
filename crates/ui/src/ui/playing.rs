//! What's playing, row by row: the name (in big letters), its tags, how long it has
//! played, the equalizer, the song, the buttons and the volume.

use super::*;

/// The station's name in big letters, in the style chosen (`T`), in a box `width`
/// columns wide: its rows, cut short with "…" when it's long. None in the plain style,
/// or if the font hasn't its letters.
pub(super) fn big_name(state: &State, width: u16) -> Option<Vec<String>> {
    let name = state.now.as_ref()?.station.display_name();
    let inner = width.saturating_sub(2 + 2 * panel_padding(width));
    bigtext::render(name, inner.saturating_sub(BIG_STAR_GAP + 1), state.title_style)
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
    state.hits.name = Rect { width, ..row };
    draw_star(frame, Rect { x: row.x + width + 1, width: 1, ..row }.intersection(row), state, t);
}

/// The station's name in big letters (from [`big_name`]), and a small ☆ after them, at
/// the top. A click on the letters changes their style.
pub(super) fn draw_big_name(frame: &mut Frame, area: Rect, state: &mut State, t: &Theme, letters: Vec<String>) {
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
pub(super) fn draw_tags(frame: &mut Frame, row: Rect, state: &mut State, t: &Theme) {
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
pub(super) fn draw_star(frame: &mut Frame, at: Rect, state: &mut State, t: &Theme) {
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
pub(super) fn draw_live(frame: &mut Frame, row: Rect, state: &State, t: &Theme, with_place: bool) {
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
pub(super) fn elapsed_label(elapsed: Duration) -> String {
    let seconds = elapsed.as_secs();
    let (hours, minutes, seconds) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    if hours > 0 { format!("{hours}:{minutes:02}:{seconds:02}") } else { format!("{minutes:02}:{seconds:02}") }
}

/// `♪ Song title  ♡` on the left, scrolling when it's too long: click the heart (or
/// press L) to like the song. The format on the right.
pub(super) fn draw_song(frame: &mut Frame, row: Rect, state: &mut State, t: &Theme) {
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
pub(super) fn draw_controls(frame: &mut Frame, row: Rect, state: &mut State, t: &Theme, with_volume: bool) {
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
        None if !state.library.recent.is_empty() => vec![("  ▶ Play  ", primary, Button::Play)],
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
        && let Some(last) = state.library.recent.first()
    {
        let x = x + 1;
        let room = usize::from(left_end.saturating_sub(x));
        let name = truncate(Line::from(last.display_name().to_string().fg(t.dim)), room);
        let width = name.width() as u16;
        frame.render_widget(Paragraph::new(name), Rect { x, width, ..row });
    }
}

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

/// Equalizer bars in `area`, from its left edge: `bar` columns wide, `gap` apart and
/// at most `most` of them, graded in the theme's colours, with marks that hold recent
/// peaks. Returns where they are.
pub(super) fn draw_bars(
    frame: &mut Frame,
    area: Rect,
    state: &mut State,
    t: &Theme,
    bar: u16,
    gap: u16,
    most: usize,
) -> Rect {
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
