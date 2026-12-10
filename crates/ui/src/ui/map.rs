//! The globe's box: the globe turning to the station, and where it is, the time there
//! and the weather.

use super::*;

/// How many columns the globe takes per row: a cell is about twice as tall as it's
/// wide, so at 2 it's round.
pub(super) const GLOBE_ASPECT: u16 = 2;

/// Room inside the player's box on its right (see [`sides`]): more in a wider box.
pub(super) fn panel_padding(width: u16) -> u16 {
    match width {
        100.. => 5,
        70.. => 4,
        _ => 3,
    }
}

/// Which part of where the station is: all of it on one line, or the place or the time
/// alone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Caption {
    All,
    Place,
    Time,
}

/// Where the station playing is, or your city before anything plays: its latitude and
/// longitude.
fn location(state: &State) -> Option<(f64, f64)> {
    match &state.now {
        Some(_) => state.playing_location().map(|place| (place.latitude, place.longitude)),
        None => state.places.home.as_ref().map(|home| (home.latitude, home.longitude)),
    }
}

/// `Munich, DE · 12:01 · 1° cloudy`: where the station playing is (its town, or its
/// region, and its country's code), the time there and the weather; before anything
/// plays, your city. In at most `room` columns: the weather's words go first, then the
/// weather, the time and the town. `…` while the weather is on its way.
pub(super) fn place_line(state: &State, t: &Theme, room: usize, caption: Caption) -> Option<Line<'static>> {
    let (name, code) = match &state.now {
        Some(now) => (state.playing_place_name(), now.station.countrycode.trim().to_uppercase()),
        None => {
            let home = state.places.home.as_ref()?;
            (Some(home.name.clone()), home.country_code.trim().to_uppercase())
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
        && let Some((latitude, longitude)) = location(state)
    {
        match state.places.weather_at(latitude, longitude) {
            Some(found) => {
                time = Some(clock(state.now_unix, found.utc_offset, state.config.clock == Clock::H12).fg(t.text));
                let short = found.short(state.units());
                degrees = short.split(' ').next().map(|text| text.to_string().fg(t.text));
                weather = Some(short.fg(t.text));
            }
            None if !state.places.weather_failed(latitude, longitude) => time = Some("…".fg(t.dim)),
            None => {}
        }
    }
    let variants = match caption {
        Caption::All => vec![
            [place(true), time.clone(), weather],
            [place(true), time.clone(), degrees],
            [place(true), time.clone(), None],
            [place(false), time, None],
            [place(true), None, None],
            [place(false), None, None],
        ],
        Caption::Place => vec![[place(true), None, None], [place(false), None, None]],
        Caption::Time => vec![[None, time, None]],
    };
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

/// The weather where the station is, on two rows: its picture, and beside it the
/// temperature and the words, if they fit in `room` columns.
fn weather_lines(state: &mut State, t: &Theme, room: usize) -> Option<Vec<Line<'static>>> {
    let (latitude, longitude) = location(state)?;
    let found = state.places.weather_at(latitude, longitude)?;
    let (code, short) = (found.code, found.short(state.units()));
    let (degrees, words) = short.split_once(' ').unwrap_or((&short, ""));
    // The sun or the moon by where the sun is now, as the globe has it.
    let day = globe::is_day(globe::subsolar(state.now_unix), longitude, latitude);
    // Another station, or other weather: the picture moves again.
    let station = state.now.as_ref().map(|now| now.station.stationuuid.clone());
    let same = |shown: &Showing| shown.station == station && shown.text == short && shown.day == day;
    if !state.weather.as_ref().is_some_and(same) {
        state.weather = Some(Showing { station, text: short.clone(), code, day, since: Instant::now() });
    }
    let picture = state.weather.as_ref().and_then(Showing::picture);
    state.hits.weather = picture;
    let line = |row: usize, words: &str| {
        let picture = picture.map(|picture| {
            let color = if picture.bright { t.accent } else { t.text };
            format!("{}  ", picture.rows[row]).fg(color)
        });
        Line::from_iter(picture.into_iter().chain([words.to_string().fg(t.text)]))
    };
    let mut lines = vec![line(0, degrees), line(1, words)];
    if lines[1].width() > room {
        lines[1] = line(1, "");
    }
    Some(lines)
}

/// The globe's box: at the bottom, where the station is and the time there, and under a
/// faint line the weather; the globe in the middle of what's left.
pub(super) fn draw_map_box(frame: &mut Frame, area: Rect, state: &mut State, t: &Theme) {
    let block = framed(false, t).padding(sides(3));
    let inner = block.inner(area);
    frame.render_widget(block, area);
    let aspect = GLOBE_ASPECT;
    if state.map_style == MapStyle::Off || inner.height < 2 {
        return;
    }
    // From the bottom up: a blank row when the globe has one to spare, the weather's two
    // rows, the line, the time, the place, and at least a blank row under the globe. The
    // rows are kept while the weather's on its way, so nothing moves.
    let widest = inner.width / aspect;
    let (text, line) = if state.config.weather { (4, 1) } else { (1, 0) };
    let room = inner.height.saturating_sub(text + line + 1);
    let pad = u16::from(room > MAP_ROWS_MIN.min(widest));
    let rows = (room - pad).min(widest);
    if rows == 0 {
        return;
    }
    let bottom = inner.bottom() - pad;
    let place_at = bottom - text - line;
    let width = rows * aspect;
    let map = Rect {
        x: inner.x + (inner.width - width) / 2,
        y: inner.y + (place_at - inner.y - rows) / 2,
        width,
        height: rows,
    };
    draw_map(frame, map, state, t);
    // The words may go a column into the globe's padding. Each line is in the middle, the
    // weather's two as one.
    let words = Rect { x: area.x + 2, width: area.width.saturating_sub(4), ..inner };
    let room = usize::from(words.width);
    let mut draw = |lines: Vec<Line>, y: u16| {
        let width = lines.iter().map(Line::width).max().unwrap_or_default() as u16;
        let at = Rect { x: words.x + words.width.saturating_sub(width) / 2, y, width, height: lines.len() as u16 };
        let at = at.intersection(words);
        frame.render_widget(Paragraph::new(lines), at);
        at
    };
    let place = place_line(state, t, room, Caption::Place);
    let time = place_line(state, t, room, Caption::Time);
    let weather_at = bottom - 2;
    if time.is_some() {
        draw(vec![Line::from("─".repeat(room / 2).fg(t.border_faint))], weather_at - 1);
    }
    for (line, y) in place.into_iter().chain(time).zip(place_at..) {
        draw(vec![line], y);
    }
    if let Some(lines) = weather_lines(state, t, room) {
        let at = draw(lines, weather_at);
        state.hits.keys.push((at, KeyCode::Char('w')));
    }
}

/// The globe in its box.
pub(super) fn draw_map(frame: &mut Frame, area: Rect, state: &mut State, t: &Theme) {
    state.hits.map = area;
    draw_globe(frame, area, state, t, false);
}

/// The globe, turning to face the station playing (or your city): coastlines, bright
/// where it's day and dim where it's night, over a faint grid every 30°. The station is
/// an amber dot, your city a small white one. `small`: the folded bar's, a few
/// characters across, without the grid or your city.
pub(super) fn draw_globe(frame: &mut Frame, area: Rect, state: &mut State, t: &Theme, small: bool) {
    let now = Instant::now();
    let station = state.playing_location().map(|place| (place.longitude, place.latitude));
    let home = state.places.home.as_ref().map(|home| (home.longitude, home.latitude));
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
    for pair in globe::coastline().windows(2) {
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
        .background_color(t.panel.unwrap_or(Color::Reset))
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
