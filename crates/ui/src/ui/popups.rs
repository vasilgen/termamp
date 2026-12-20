//! Popups over the screen: ffmpeg's, the introduction on the first start, the menu that
//! looks a song up, the QR picker that takes stations to your phone, and help. Under a
//! popup the rest is drawn faded (see [`Theme::faded`]).

use qrcode::{EcLevel, QrCode};
use termamp_app::share::session_link;

use super::*;

/// The margin round the code, in squares, in its light colour: scanners need one.
const QR_MARGIN: usize = 2;
/// A popup's borders and padding, both sides: the lists' padding.
/// Room inside a popup's frame, left and right.
const POPUP_PADDING: u16 = 2;
const POPUP_EDGES: u16 = 2 + 2 * POPUP_PADDING;
/// Between the code and the playlist beside it.
const QR_GAP: u16 = 3;
/// Under the code and the playlist: a blank row, the note, the link and the keys.
const QR_FOOT: u16 = 4;
/// Over the code and the playlist: room under the popup's title.
const QR_TOP: u16 = 1;
/// The playlist's width in the QR picker, at least and at most.
const PICKER_WIDTH: (u16, u16) = (38, 44);

pub(super) fn popup_block(title: &str, t: &Theme) -> Block<'static> {
    let mut block = Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(Style::new().fg(t.accent))
        .padding(Padding::horizontal(POPUP_PADDING))
        .title(Line::from(format!(" {title} ").fg(t.accent).bold()));
    if let Some(panel) = t.panel {
        block = block.style(Style::new().bg(panel).fg(t.text));
    }
    block
}

pub(super) fn draw_ffmpeg_popup(frame: &mut Frame, state: &mut State, t: &Theme) {
    let Some(Popup::Ffmpeg(popup)) = &state.popup else { return };
    let mut lines = vec![
        Line::from(vec![
            popup.station.display_name().to_string().bold(),
            format!(" streams {}, which needs ffmpeg.", popup.format).into(),
        ]),
        Line::from("ffmpeg is a free audio tool. With it, every station plays.".fg(t.dim)),
        Line::default(),
    ];
    let mut keys = Vec::new();
    match &state.player.ffmpeg {
        Ffmpeg::Downloading(percent) => {
            lines.push(Line::from(format!("Downloading it: {percent}%. The station plays as soon as it's ready.")));
        }
        Ffmpeg::Missing(why) if termamp_audio::download::available() => {
            lines.push(Line::from(format!("Couldn't download it: {why}").fg(t.warn)));
            keys.push(("r", "try again"));
        }
        Ffmpeg::Missing(_) => {
            lines.push(Line::from("Install it from".fg(t.dim)));
            lines.push(Line::from(vec!["   ".into(), termamp_audio::ffmpeg::DOWNLOAD_PAGE.fg(t.accent)]));
        }
        Ffmpeg::Ready => lines.push(Line::from("It's ready.")),
    }
    lines.push(Line::default());
    keys.push(("esc", "close"));
    draw_text_popup(frame, state, t, "ffmpeg needed", lines, &keys);
}

/// The introduction, on the first start: what termamp is, and the few keys to begin
/// with. Any key closes it, or a click; `?` goes on to the help.
pub(super) fn draw_intro(frame: &mut Frame, state: &mut State, t: &Theme) {
    // `Keys` in backticks are in the accent colour.
    let marked = |text: &str| {
        let parts = text.split('`').enumerate();
        Line::from(
            parts
                .map(
                    |(i, part)| if i % 2 == 1 { part.to_string().fg(t.accent).bold() } else { part.to_string().into() },
                )
                .collect::<Vec<_>>(),
        )
    };
    let step = |what: &str, how: &str| {
        let mut line = marked(how);
        line.spans.insert(0, format!("{what:<8}").bold());
        line
    };
    let lines = vec![
        Line::default(),
        Line::from("Radio stations from all over the world, free, in your terminal.".fg(t.dim)),
        Line::default(),
        step("Find", "browse the Library with `↑↓` and `→`, or press `/` to search"),
        step("Play", "`⏎`, or click a station twice"),
        step("Keep", "`f` adds it to the playlist, at the top"),
        step("Switch", "`n` and `p` go through the playlist, like a radio's buttons"),
        step("Listen", "`space` pauses, `+` and `-` change the volume"),
        Line::default(),
        marked("The mouse works too: what lights up can be clicked."),
        marked("`?` shows every key, any time."),
        Line::default(),
    ];
    draw_text_popup(frame, state, t, "Welcome to termamp", lines, &[("⏎", "start listening"), ("?", "all the keys")]);
}

/// A popup of text with its keys on the last row, where they can be clicked. As wide as
/// the longest line, if the window is; on a narrow one long lines wrap.
fn draw_text_popup(
    frame: &mut Frame,
    state: &mut State,
    t: &Theme,
    title: &str,
    lines: Vec<Line>,
    keys: &[(&str, &str)],
) {
    let (hints, spots) = key_hints(keys, usize::MAX, "", t);
    let longest = lines.iter().chain([&hints]).map(Line::width).max().unwrap_or(0) as u16;
    let width = (longest + POPUP_EDGES).max(40).min(frame.area().width.saturating_sub(2));
    let inner_width = usize::from(width.saturating_sub(POPUP_EDGES)).max(1);
    let text_height = lines.iter().map(|line| wrapped_rows(line, inner_width)).sum::<usize>() as u16;
    let area = centered(frame.area(), width, text_height + 1 + 2);
    frame.render_widget(Clear, area);
    let block = popup_block(title, t);
    let inner = block.inner(area);
    frame.render_widget(block, area);
    let [text, keys_row] = Layout::vertical([Constraint::Fill(1), Constraint::Length(1)]).areas(inner);
    frame.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), text);
    frame.render_widget(Paragraph::new(hints), keys_row);
    clickable(&mut state.hits.overlay_keys, keys_row, spots);
}

/// The rows `line` takes, wrapped at spaces to `width` columns.
fn wrapped_rows(line: &Line, width: usize) -> usize {
    let text: String = line.spans.iter().map(|span| span.content.as_ref()).collect();
    let (mut rows, mut used) = (1, 0);
    for word in text.split(' ') {
        let word = word.width();
        if used > 0 && used + 1 + word > width {
            rows += 1 + word.saturating_sub(1) / width;
            used = word % width;
        } else {
            used += word + usize::from(used > 0);
        }
    }
    rows
}

/// The menu `o` opens: the song, and where to look it up, two services to a row. Each
/// can be clicked.
pub(super) fn draw_song_menu(frame: &mut Frame, state: &mut State, t: &Theme) {
    let Some(Popup::SongMenu(title)) = &state.popup else { return };
    let title = title.clone();
    let rows = Service::ALL.len().div_ceil(2);
    let width = (title.width() as u16 + POPUP_EDGES).max(40).min(frame.area().width.saturating_sub(2));
    let area = centered(frame.area(), width, rows as u16 + 6);
    frame.render_widget(Clear, area);
    let block = popup_block("Look the song up on", t);
    let inner = block.inner(area);
    frame.render_widget(block, area);
    let [name, _, services, _, close] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Fill(1),
        Constraint::Length(1),
        Constraint::Length(1),
    ])
    .areas(inner);
    frame.render_widget(Paragraph::new(truncate(Line::from(title.fg(t.text).bold()), usize::from(name.width))), name);
    let mut hint = |key: &str, what: &str, row: Rect| {
        let (hints, spots) = key_hints(&[(key, what)], usize::MAX, "", t);
        frame.render_widget(Paragraph::new(hints), row);
        clickable(&mut state.hits.overlay_keys, row, spots);
    };
    let columns: [Rect; 2] = Layout::horizontal([Constraint::Fill(1); 2]).areas(services);
    for (i, service) in Service::ALL.iter().enumerate() {
        let column = columns[i % 2];
        let row = Rect { y: column.y + (i / 2) as u16, height: 1, ..column }.intersection(column);
        hint(&service.key().to_string(), service.name(), row);
    }
    hint("esc", "close", close);
}

/// The QR picker (`c`): a code of a link to termamp's page for phones, and beside it
/// (under it in a narrow window) the playlist, with the stations in the code ticked. The
/// phone's camera opens the link, and the page plays them (see [`termamp_app::share`]).
/// The code is two rows of squares to a line of text, in half blocks.
pub(super) fn draw_qr(frame: &mut Frame, state: &mut State, t: &Theme) {
    let Some(Popup::Qr(picker)) = &state.popup else { return };
    let (ticked, mut table) = (picker.ticked.clone(), picker.table);
    let playlist = state.library.favorites.clone();
    let ids: Vec<String> = state.shared().iter().map(|station| station.stationuuid.clone()).collect();
    let link = session_link(t.base(), ids.iter().map(String::as_str));
    let qr = |link: &str| QrCode::with_error_correction_level(link, EcLevel::L).ok();
    let width_of = |code: &QrCode| code.width() + 2 * QR_MARGIN;
    let code = qr(&link).filter(|_| !ids.is_empty());
    // Room for the biggest code as many stations can make (IDs that only fit a code
    // byte by byte), so the picker keeps its size as you tick and untick.
    let most = ticked.len().min(SHARE_MOST);
    let biggest = session_link(t.base(), std::iter::repeat_n("ffffffff-ffff-ffff-ffff-ffffffffffff", most));
    let size = qr(&biggest).as_ref().map_or(0, width_of);
    let (size, code_rows) = (size as u16, size.div_ceil(2) as u16);

    let http = playlist.iter().any(|station| plain_http(station));
    let legend = if http { 2 } else { 0 }; // a blank row, and what ↗ means
    let longest = playlist.iter().map(|station| station.display_name().width()).max().unwrap_or(0) as u16;
    // The cursor's bar, the tick, the mark, the name and the scroll bar.
    let list_width = (longest + 7).clamp(PICKER_WIDTH.0, PICKER_WIDTH.1);
    let list_height = 1 + playlist.len() as u16 + legend;
    let screen = frame.area();
    let wide = size + QR_GAP + list_width + POPUP_EDGES <= screen.width.saturating_sub(2);
    let (width, body) = if wide {
        (size + QR_GAP + list_width, code_rows.max(list_height))
    } else {
        (size.max(list_width), code_rows + 1 + list_height)
    };
    let area = centered(screen, width + POPUP_EDGES, QR_TOP + body + QR_FOOT + 2);
    frame.render_widget(Clear, area);
    let block = popup_block("Listen on your phone", t).padding(Padding::new(POPUP_PADDING, POPUP_PADDING, QR_TOP, 0));
    let inner = block.inner(area);
    frame.render_widget(block, area);
    let [body, _, note_row, link_row, keys_row] = Layout::vertical([
        Constraint::Fill(1),
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Length(1),
    ])
    .areas(inner);
    let (picture, list) = if wide {
        let [picture, _, list] =
            Layout::horizontal([Constraint::Length(size), Constraint::Length(QR_GAP), Constraint::Fill(1)]).areas(body);
        (picture, list)
    } else {
        // The code on top while it leaves the list three rows, or all of a shorter one.
        let room = body.height >= code_rows + 2 + (playlist.len() as u16).min(3) + legend;
        let [picture, list] =
            Layout::vertical([Constraint::Length(if room { code_rows + 1 } else { 0 }), Constraint::Fill(1)])
                .areas(body);
        (picture, list)
    };
    let [heading, rows, legend_row] =
        Layout::vertical([Constraint::Length(1), Constraint::Fill(1), Constraint::Length(legend)]).areas(list);

    let heading_line = Line::from(vec![
        format!("Tick up to {SHARE_MOST}").fg(t.text).bold(),
        format!(" · {} ticked", ids.len()).fg(t.dim),
    ]);
    frame.render_widget(Paragraph::new(heading_line), heading);
    let range = if rows.height == 0 { 0..0 } else { window(&mut table, playlist.len(), usize::from(rows.height)) };
    for row in range.clone() {
        let station = &playlist[row];
        let on = ticked.get(row).copied().unwrap_or(false);
        let line_area = Rect { y: rows.y + (row - range.start) as u16, height: 1, ..rows };
        let tick = if on { "✓".fg(t.accent).bold() } else { "·".fg(t.dim) };
        let mark = if plain_http(station) { "↗" } else { "▶" };
        let name = station.display_name().to_string().fg(if on { t.text } else { t.dim });
        let line = Line::from(vec!["  ".into(), tick, " ".into(), mark.fg(t.dim), " ".into(), name]);
        let cursor = table.selected() == Some(row);
        let buffer = frame.buffer_mut();
        if cursor {
            buffer.set_style(line_area, Style::new().bg(t.selection));
        }
        buffer.set_line(
            line_area.x,
            line_area.y,
            &truncate(line, usize::from(rows.width.saturating_sub(2))),
            rows.width,
        );
        if cursor {
            buffer[(line_area.x, line_area.y)].set_symbol("▌").set_fg(t.accent);
        }
        state.hits.picks.push((line_area, row));
    }
    draw_scroll_thumb(frame, rows, range.start, playlist.len(), true, t);
    let legend_lines = vec![Line::default(), Line::from("↗ plain http: may open in a new tab".fg(t.dim))];
    frame.render_widget(Paragraph::new(legend_lines), legend_row);

    let fits = code.as_ref().is_some_and(|code| {
        let size = width_of(code);
        size <= usize::from(picture.width) && size.div_ceil(2) <= usize::from(picture.height)
    });
    let note = match (&state.message, &code) {
        (Some((message, _)), _) => message.clone().fg(t.accent),
        (None, None) => "Tick a station to share it.".fg(t.dim),
        (None, Some(_)) if !fits => "Make the window bigger to see the code.".fg(t.dim),
        (None, Some(_)) => "Scan it with your phone's camera.".fg(t.dim),
    };
    let room = usize::from(inner.width);
    frame.render_widget(Paragraph::new(truncate(Line::from(note), room)), note_row);
    if code.is_some() {
        frame.render_widget(Paragraph::new(truncate(Line::from(link.fg(t.dim)), room)), link_row);
    }
    let keys = [("↑↓", "move"), ("space", "tick"), ("esc", "close")];
    let (hints, spots) = key_hints(&keys, usize::MAX, "", t);
    frame.render_widget(Paragraph::new(hints), keys_row);
    clickable(&mut state.hits.overlay_keys, keys_row, spots);
    if let Some(Popup::Qr(picker)) = &mut state.popup {
        picker.table = table; // keep the scroll position
    }

    let Some(code) = code.filter(|_| fits) else { return };
    let (dark, light) = t.qr_colours();
    let is_dark = |x: usize, y: usize| {
        // Below zero wraps round to a huge number, which is outside the code too.
        let (x, y) = (x.wrapping_sub(QR_MARGIN), y.wrapping_sub(QR_MARGIN));
        x < code.width() && y < code.width() && code[(x, y)] == qrcode::Color::Dark
    };
    let color = |x, y| if is_dark(x, y) { dark } else { light };
    // At the top left of the room kept for the biggest code, level with the playlist.
    let (width, left, top) = (width_of(&code), picture.x, picture.y);
    let buffer = frame.buffer_mut();
    for row in 0..width.div_ceil(2) {
        for x in 0..width {
            let (upper, lower) = (color(x, 2 * row), color(x, 2 * row + 1));
            buffer[(left + x as u16, top + row as u16)].set_char('▀').set_fg(upper).set_bg(lower);
        }
    }
}

/// Whether a station streams only over plain http, which a secure web page can't play:
/// the phone's player tries it over https, and else offers to open it in a new tab.
fn plain_http(station: &Station) -> bool {
    station.stream_url().get(..7).is_some_and(|start| start.eq_ignore_ascii_case("http://"))
}

/// Every key in the help can be clicked, as if pressed (see [`State::on_mouse`]).
pub(super) fn draw_help(frame: &mut Frame, state: &mut State, t: &Theme) {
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
        key("n  p", "Playlist: next, prev.".into()),
        key("1 – 9", "play that one of yours".into()),
        key("+ −", "volume".into()),
        blank(),
        heading("Playlist and songs"),
        key("f", "add / remove".into()),
        key("J K", "move down / up".into()),
        key("L", "like the song / unlike".into()),
        key("o", "open in Spotify, YouTube…".into()),
        key("u", "undo a removal".into()),
        key("c", "QR code, for your phone".into()),
    ];
    let mouse = vec![
        blank(),
        heading("Mouse"),
        note("click to select, again to play"),
        note("☆ to add to the playlist, ♡ to like"),
        note("‹ in a list's title to go back"),
        note("a tag under the name: its stations"),
        note("click any key, here or at the bottom"),
        note("wheel: scroll; on the player, volume"),
    ];
    let right = vec![
        heading("Browse"),
        key("↑↓  j k", "move".into()),
        key("←→  h l", "columns".into()),
        key("a y i d r", "go to a box: its letter".into()),
        key("PgUp PgDn", "a page".into()),
        key("g  G", "top, bottom".into()),
        key("s", format!("sort: {}", state.sort.label(&Source::Library))),
        key("b", format!("best stream only: {}", if state.best_streams { "on" } else { "off" })),
        key("/", "search, #tag by tag".into()),
        key("tab", "from box to box".into()),
        key("esc", "clear the search".into()),
        blank(),
        heading("Look"),
        key("e", format!("equalizer: {}", state.player.eq_style.label())),
        key("m", format!("globe: {}", state.map_style.label())),
        key("t", format!("theme: {}", t.name)),
        key("w", format!("weather: {}", state.units().label())),
        key("q", "quit".into()),
    ];
    let count = state.index.as_ref().map_or_else(
        || "Stations".to_string(),
        |index| format!("{} stations", thousands(index.count(state.streams()))),
    );
    let ffmpeg = match &state.player.ffmpeg {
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
        let area = centered(screen, column_width + POPUP_EDGES, lines.len() as u16 + 2);
        frame.render_widget(Clear, area);
        let block = popup_block("termamp · keys", t);
        let inner = block.inner(area);
        frame.render_widget(block, area);
        help_column(frame, inner, lines, keys);
        return;
    }
    let left: Vec<HelpLine> = left.into_iter().chain(mouse).collect();
    let height = left.len().max(right.len()) as u16 + 1 + footer.len() as u16 + 2;
    let area = centered(frame.area(), column_width * 2 + POPUP_EDGES, height);
    frame.render_widget(Clear, area);
    let block = popup_block("termamp · keys", t);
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
pub(super) fn help_column(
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

pub(super) fn centered(area: Rect, width: u16, height: u16) -> Rect {
    let width = width.min(area.width.saturating_sub(2));
    let height = height.min(area.height);
    Rect { x: area.x + (area.width - width) / 2, y: area.y + (area.height - height) / 2, width, height }
}
