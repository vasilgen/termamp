//! The globe's box: the globe turning to the station, and where it is, the time there
//! and the weather. And the line that says where the station is, which the player shows
//! too when there's no globe.

use ratatui::crossterm::event::KeyCode;
use ratatui::layout::Rect;
use ratatui::style::{Color, Stylize};
use ratatui::symbols::Marker;
use ratatui::text::Line;
use ratatui::widgets::canvas::{Canvas, Circle, Line as CanvasLine, Points};

use ratatui_image::Image;

use super::state::{Painted, Spot, Twinkle};
use super::weather::Picture;
use super::{View, coastline, is_day, project};
use crate::shared::{Ui, framed, sides};
use crate::theme::Theme;

/// How many columns the globe takes per row: a cell is about twice as tall as it's
/// wide, so at 2 it's round.
const GLOBE_ASPECT: u16 = 2;
/// The globe's rows at the least: the blank row at the bottom of its box makes way first.
pub const MAP_ROWS_MIN: u16 = 6;

/// Which part of where the station is: all of it on one line, or the place or the time
/// alone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Caption {
    All,
    Place,
    Time,
}

/// `Munich, DE · 12:01 · 1° cloudy`: where the station playing is (its town, or its
/// region, and its country's code), the time there and the weather; before anything
/// plays, your city. In at most `room` columns: the weather's words go first, then the
/// weather, the time and the town. `…` while the weather is on its way.
pub fn place_line(spot: &Spot, t: &Theme, room: usize, caption: Caption) -> Option<Line<'static>> {
    let (name, code) = spot.place.as_ref()?;
    let place = |with_name: bool| {
        let text = match (name.as_deref().filter(|_| with_name), code.is_empty()) {
            (Some(name), false) => format!("{name}, {code}"),
            (Some(name), true) => name.to_string(),
            (None, _) => code.clone(),
        };
        (!text.is_empty()).then(|| text.fg(t.text))
    };
    let time = match &spot.time {
        Some(time) => Some(time.clone().fg(t.text)),
        None => spot.waiting.then(|| "…".fg(t.dim)),
    };
    let weather = spot.weather.clone().map(|weather| weather.fg(t.text));
    let degrees =
        spot.weather.as_ref().and_then(|weather| weather.split(' ').next()).map(|text| text.to_string().fg(t.text));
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

/// The weather on two rows: its `picture`, and beside it the temperature and the
/// words, if they fit in `room` columns.
fn weather_lines(weather: &str, picture: Option<Picture>, t: &Theme, room: usize) -> Vec<Line<'static>> {
    let (degrees, words) = weather.split_once(' ').unwrap_or((weather, ""));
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
    lines
}

/// The globe's box: at the bottom, where the station is and the time there, and under a
/// faint line the weather (`with_weather`) and its `picture`; the globe, facing `view`,
/// in the middle of what's left, in pixels if it's `painted` the size it fits (None:
/// the globe is off, the box empty); at night there, stars around it, one of which may
/// `twinkle`. A click on the weather switches °C and °F.
pub fn map_box(
    ui: &mut Ui,
    area: Rect,
    spot: &Spot,
    globe_view: Option<(View, Option<&Painted>)>,
    picture: Option<Picture>,
    twinkle: Option<Twinkle>,
    with_weather: bool,
) {
    let t = ui.t;
    let block = framed(false, t).padding(sides(3));
    let inner = block.inner(area);
    ui.frame.render_widget(block, area);
    let aspect = GLOBE_ASPECT;
    let Some((view, painted)) = globe_view.filter(|_| inner.height >= 2) else { return };
    // From the bottom up: a blank row when the globe has one to spare, the weather's two
    // rows, the line, the time, the place, and at least a blank row under the globe. The
    // rows are kept while the weather's on its way, so nothing moves.
    let widest = inner.width / aspect;
    let (text, line) = if with_weather { (4, 1) } else { (1, 0) };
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
    ui.hits.map = map;
    match painted.filter(|painted| painted.shows.cells == (map.width, map.height)) {
        Some(painted) => {
            ui.frame.render_widget(Image::new(&painted.picture), map);
            ui.hits.sphere = Some(painted.shows.clone());
        }
        None => globe(ui, map, view, spot),
    }
    if spot.night {
        // Over the globe, beside it and under it, a column in from the box's sides, and a
        // row clear of the caption.
        let top = area.y + 1;
        let sky = Rect {
            x: area.x + 2,
            y: top,
            width: area.width.saturating_sub(4),
            height: place_at.saturating_sub(top + 1),
        };
        stars(ui, sky, twinkle);
    }
    ui.hits.twinkle = twinkle;
    // The words may go a column into the globe's padding. Each line is in the middle, the
    // weather's two as one.
    let words = Rect { x: area.x + 2, width: area.width.saturating_sub(4), ..inner };
    let room = usize::from(words.width);
    let mut draw = |lines: Vec<Line<'static>>, y: u16| {
        let width = lines.iter().map(Line::width).max().unwrap_or_default() as u16;
        let at = Rect { x: words.x + words.width.saturating_sub(width) / 2, y, width, height: lines.len() as u16 };
        let at = at.intersection(words);
        ui.text(at, lines);
        at
    };
    let place = place_line(spot, t, room, Caption::Place);
    let time = place_line(spot, t, room, Caption::Time);
    let weather_at = bottom - 2;
    if time.is_some() {
        draw(vec![Line::from("─".repeat(room / 2).fg(t.border_faint))], weather_at - 1);
    }
    for (line, y) in place.into_iter().chain(time).zip(place_at..) {
        draw(vec![line], y);
    }
    if let Some(weather) = &spot.weather {
        let at = draw(weather_lines(weather, picture, t, room), weather_at);
        ui.hits.weather = picture;
        ui.hits.keys.push((at, KeyCode::Char('w')));
    }
}

/// How many cells of the sky have a star: one in this many.
const STAR_EVERY: u64 = 11;
/// A star is one dot of a braille cell, any of the eight.
pub const STAR_DOTS: [char; 8] = ['⠁', '⠂', '⠄', '⡀', '⠈', '⠐', '⠠', '⢀'];

/// Stars in the `sky` around the globe: a dot here and there in the cells left empty,
/// always the same ones, in the night coasts' colour. The one that's to `twinkle` is
/// brighter for a moment.
fn stars(ui: &mut Ui, sky: Rect, twinkle: Option<Twinkle>) {
    let t = ui.t;
    let buffer = ui.frame.buffer_mut();
    let sky = sky.intersection(buffer.area);
    let stars: Vec<_> = sky
        .positions()
        .filter_map(|at| {
            let n = scatter(u64::from(at.x - sky.x) << 16 | u64::from(at.y - sky.y));
            (n.is_multiple_of(STAR_EVERY) && buffer[at].symbol() == " ")
                .then_some((at, STAR_DOTS[(n >> 8) as usize % 8]))
        })
        .collect();
    let lit = twinkle.filter(|_| !stars.is_empty()).map(|twinkle| (twinkle.star % stars.len() as u64) as usize);
    for (i, (at, dot)) in stars.into_iter().enumerate() {
        let color = match twinkle {
            Some(twinkle) if lit == Some(i) => {
                if twinkle.level == 2 {
                    t.text
                } else {
                    t.dim
                }
            }
            _ => t.border,
        };
        buffer[at].set_char(dot).set_fg(color);
    }
}

/// A number that looks random, from `n`, always the same one (splitmix64).
fn scatter(n: u64) -> u64 {
    let mut z = n.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// The globe, facing `view`: coastlines, bright where it's day and dim where it's night,
/// over a faint grid every 30°. The station is an amber dot, your city a small white one.
pub fn globe(ui: &mut Ui, area: Rect, view: View, spot: &Spot) {
    let t = ui.t;
    let place = |lon: f64, lat: f64| project(view, lon, lat);

    // The grid, dotted: a point every 6° along the parallels and meridians.
    let mut grid = Vec::new();
    for i in 0..60 {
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
    let (mut day, mut night) = ((Vec::new(), Vec::new()), (Vec::new(), Vec::new()));
    for pair in coastline().windows(2) {
        let ((lon, lat), (next_lon, next_lat)) = (pair[0], pair[1]);
        let Some(here) = place(lon, lat) else { continue };
        let (points, lines) = if is_day(spot.sun, lon, lat) { &mut day } else { &mut night };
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
            if let Some((x, y)) = spot.home.and_then(|(lon, lat)| place(lon, lat)) {
                ctx.print(x, y, "•".fg(t.text).bold());
            }
            if let Some((x, y)) = spot.station.and_then(|(lon, lat)| place(lon, lat)) {
                ctx.print(x, y, "●".fg(t.matched).bold());
            }
        });
    ui.frame.render_widget(canvas, area);
}
