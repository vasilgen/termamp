//! Popups over the screen: ffmpeg's, the introduction on the first start, the menu that
//! looks a song up, the QR code that takes a station to your phone, and help. Under a
//! popup the rest is drawn faded (see [`Theme::faded`]).

use qrcode::{EcLevel, QrCode};
use termamp_app::share::session_link;

use super::*;

/// The QR code is black on white, whatever the theme, so any phone can read it.
const QR_DARK: Color = Color::Indexed(16);
const QR_LIGHT: Color = Color::Indexed(231);
/// The white margin round the code, in squares: scanners need one.
const QR_MARGIN: usize = 2;
/// A popup's borders and padding, both sides: the lists' padding.
const POPUP_EDGES: u16 = 2 + 2 * LIST_PADDING;

/// The most stations in one code: more would never fit a terminal.
const QR_MOST: usize = 20;

pub(super) fn popup_block(title: &str, t: &Theme) -> Block<'static> {
    let mut block = Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(Style::new().fg(t.accent))
        .padding(Padding::horizontal(LIST_PADDING))
        .title(Line::from(format!(" {title} ").fg(t.accent).bold()));
    if let Some(background) = t.background {
        block = block.style(Style::new().bg(background).fg(t.text));
    }
    block
}

pub(super) fn draw_ffmpeg_popup(frame: &mut Frame, state: &mut State, t: &Theme) {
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
        step("Keep", "`f` adds it to My stations, at the top"),
        step("Switch", "`n` and `p` go through My stations, like a radio's buttons"),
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

/// The menu `o` opens: the song, and where to look it up. Each service can be clicked.
pub(super) fn draw_song_menu(frame: &mut Frame, state: &mut State, t: &Theme) {
    let Some(title) = state.song_menu.clone() else { return };
    let keys: Vec<(String, &str)> = Service::ALL
        .iter()
        .map(|service| (service.key().to_string(), service.name()))
        .chain([("esc".to_string(), "close")])
        .collect();
    let keys: Vec<(&str, &str)> = keys.iter().map(|(key, what)| (key.as_str(), *what)).collect();
    let (hints, spots) = key_hints(&keys, usize::MAX, "", t);
    let width =
        (title.width().max(hints.width()) as u16 + POPUP_EDGES).max(40).min(frame.area().width.saturating_sub(2));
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

/// A QR code of a link to termamp's page for phones (`c`), with these stations: the
/// phone's camera opens it, and the page plays them (see [`termamp_app::share`]). As
/// many stations as the window has room for. Two rows of the code to a line of text, in
/// half blocks.
pub(super) fn draw_qr(frame: &mut Frame, state: &mut State, t: &Theme) {
    let Some(stations) = state.qr.clone() else { return };
    let (rows_free, columns_free) =
        (frame.area().height.saturating_sub(2 + 5), frame.area().width.saturating_sub(2 + POPUP_EDGES));
    let mut count = stations.len().min(QR_MOST);
    let (link, code, size) = loop {
        let link = session_link(stations[..count].iter().map(|station| station.stationuuid.as_str()));
        // The lowest error correction keeps the code small: a screen doesn't get scratched.
        let code = QrCode::with_error_correction_level(&link, EcLevel::L).ok();
        let size = code.as_ref().map_or(0, |code| code.width() + 2 * QR_MARGIN);
        if count == 1 || (size.div_ceil(2) <= usize::from(rows_free) && size <= usize::from(columns_free)) {
            break (link, code, size);
        }
        count -= 1;
    };
    let code_rows = size.div_ceil(2) as u16;
    let name = match (stations.len(), count) {
        (1, _) => stations[0].display_name().to_string(),
        (all, shown) if shown == all => format!("All {all} of My stations"),
        (all, shown) => format!("The first {shown} of {all}: a bigger window fits more"),
    };
    let (hints, spots) = key_hints(&[("esc", "close")], usize::MAX, "", t);
    // Wide enough for one station's link, so it can be typed in; longer ones are cut short.
    let width = (size.max(name.width()).max(link.width().min(60)) as u16 + POPUP_EDGES).max(48);
    let area = centered(frame.area(), width, code_rows + 2 + 5);
    frame.render_widget(Clear, area);
    let block = popup_block("Listen on your phone", t);
    let inner = block.inner(area);
    frame.render_widget(block, area);
    let fits = inner.height >= code_rows + 5 && usize::from(inner.width) >= size;
    let room = usize::from(inner.width);
    let note = if fits { "Scan it with your phone's camera." } else { "Make the window bigger to see the code." };
    let lines = vec![
        truncate(Line::from(name.fg(t.text).bold()), room),
        Line::from(note.fg(t.dim)),
        truncate(Line::from(link.fg(t.dim)), room),
    ];
    let [picture, text, keys_row] =
        Layout::vertical([Constraint::Fill(1), Constraint::Length(4), Constraint::Length(1)]).areas(inner);
    frame.render_widget(Paragraph::new(lines), text);
    frame.render_widget(Paragraph::new(hints), keys_row);
    clickable(&mut state.hits.overlay_keys, keys_row, spots);
    let Some(code) = code.filter(|_| fits) else { return };
    let dark = |x: usize, y: usize| {
        // Below zero wraps round to a huge number, which is outside the code too.
        let (x, y) = (x.wrapping_sub(QR_MARGIN), y.wrapping_sub(QR_MARGIN));
        x < code.width() && y < code.width() && code[(x, y)] == qrcode::Color::Dark
    };
    let color = |x, y| if dark(x, y) { QR_DARK } else { QR_LIGHT };
    let left = picture.x + (picture.width - size as u16) / 2;
    let buffer = frame.buffer_mut();
    for row in 0..code_rows {
        for x in 0..size {
            let (top, bottom) = (color(x, 2 * usize::from(row)), color(x, 2 * usize::from(row) + 1));
            buffer[(left + x as u16, picture.y + row)].set_char('▀').set_fg(top).set_bg(bottom);
        }
    }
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
        key("n  p", "My stations: next, prev.".into()),
        key("1 – 9", "play that one of yours".into()),
        key("+ −", "volume".into()),
        blank(),
        heading("My stations and songs"),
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
        note("☆ to add to My stations, ♡ to like"),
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
        key("e", format!("equalizer: {}", state.eq_style.label())),
        key("T", format!("title: {}", state.title_style.label())),
        key("m", format!("globe: {}", state.map_style.label())),
        key("t", format!("theme: {}", t.name)),
        key("?", "this help".into()),
        key("q", "quit".into()),
    ];
    let count = state.index.as_ref().map_or_else(
        || "Stations".to_string(),
        |index| format!("{} stations", thousands(index.count(state.streams()))),
    );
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
