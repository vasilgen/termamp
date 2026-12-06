//! The globe's box: the globe turning to the station, and where it is, the time there
//! and the weather.

use super::*;

/// How many columns the globe takes per row: a cell is about twice as tall as it's
/// wide, so at 2 it's round.
pub(super) const GLOBE_ASPECT: u16 = 2;

/// Room inside the player's border on each side: more in a wider box.
pub(super) fn panel_padding(width: u16) -> u16 {
    match width {
        100.. => 4,
        70.. => 3,
        _ => 2,
    }
}

/// `Munich, DE · 12:01 · 1° cloudy`: where the station playing is (its town, or its
/// region, and its country's code), the time there and the weather; before anything
/// plays, your city. In at most `room` columns: the weather's words go first, then the
/// weather, the time and the town. `…` while the weather is on its way.
/// Which part of where the station is: all of it on one line, or the place and the time
/// and weather apart, for two.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Caption {
    Both,
    Place,
    Weather,
}

pub(super) fn place_line(state: &State, t: &Theme, room: usize, caption: Caption) -> Option<Line<'static>> {
    let (name, code, location) = match &state.now {
        Some(now) => (
            state.playing_place_name(),
            now.station.countrycode.trim().to_uppercase(),
            state.playing_location().map(|place| (place.latitude, place.longitude, place.exact)),
        ),
        None => {
            let home = state.places.home.as_ref()?;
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
        match state.places.weather_at(latitude, longitude) {
            Some(found) => {
                time = Some(clock(state.now_unix, found.utc_offset, state.config.clock == Clock::H12).fg(t.text));
                let short = found.short();
                degrees = short.split(' ').next().map(|text| text.to_string().fg(t.text));
                weather = Some(short.fg(t.text));
            }
            None if !state.places.weather_failed(latitude, longitude) => time = Some("…".fg(t.dim)),
            None => {}
        }
    }
    let variants = match caption {
        Caption::Both => vec![
            [place(true), time.clone(), weather],
            [place(true), time.clone(), degrees],
            [place(true), time.clone(), None],
            [place(false), time, None],
            [place(true), None, None],
            [place(false), None, None],
        ],
        Caption::Place => vec![[place(true), None, None], [place(false), None, None]],
        Caption::Weather => vec![[None, time.clone(), weather], [None, time.clone(), degrees], [None, time, None]],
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

/// The globe's box: the globe in the middle, and under it where the station is, the time
/// there and the weather.
pub(super) fn draw_map_box(frame: &mut Frame, area: Rect, state: &mut State, t: &Theme) {
    let block = Block::bordered()
        .border_type(MAIN_BORDER)
        .border_style(Style::new().fg(t.border))
        .padding(Padding::horizontal(2));
    let inner = block.inner(area);
    frame.render_widget(block, area);
    let aspect = GLOBE_ASPECT;
    if state.map_style == MapStyle::Off || inner.height < 2 {
        return;
    }
    // Under the globe, where the station is, and on the next row the time and weather
    // there; a blank row above them, and a row above and below everything, as room allows.
    // The words may go a column into the globe's padding.
    let words = Rect { x: area.x + 2, width: area.width.saturating_sub(4), ..inner };
    let caption: Vec<Line> = [Caption::Place, Caption::Weather]
        .into_iter()
        .filter_map(|part| place_line(state, t, usize::from(words.width), part))
        .collect();
    let text = caption.len() as u16;
    let room = inner.height.saturating_sub(text);
    let gap = u16::from(room > MAP_ROWS_MIN);
    let pads = if room >= MAP_ROWS_MIN + gap + 2 { 2 } else { 0 };
    let rows = (room - gap).saturating_sub(pads).min(inner.width / aspect);
    if rows == 0 {
        return;
    }
    let width = rows * aspect;
    let y = inner.y + (inner.height - (rows + gap + text)) / 2;
    let map = Rect { x: inner.x + (inner.width - width) / 2, y, width, height: rows };
    draw_map(frame, map, state, t);
    for (i, line) in caption.into_iter().enumerate() {
        let width = line.width() as u16;
        let at = Rect {
            x: words.x + words.width.saturating_sub(width) / 2,
            y: map.bottom() + gap + i as u16,
            width,
            height: 1,
        };
        frame.render_widget(Paragraph::new(line), at.intersection(words));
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
