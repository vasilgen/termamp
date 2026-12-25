//! How the top of the screen is laid out: the player, and the playlist and the globe
//! beside it. And the player's box, which hands each of its components (see
//! `player::view`) its part of the state. Before anything plays, a greeting.

use ratatui_image::Image;

use super::*;
use crate::action::Action;
use crate::effects::Effect;
use crate::globe::view::{MAP_ROWS_MIN, map_box};
use crate::globe::weather::Showing;
use crate::lists::view::draw_column;
use crate::player::view::{
    Part, big_letters, big_name, controls, equalizer, greeting, name, player_rows, song, tags, volume_bar,
};
use crate::search::view::search_box;

/// The top of the screen, under the header, planned from the window's size. A wide
/// window has a main row of boxes: the player three sixths, the playlist two, the globe
/// one (the playlist takes its place when it's off, or the window is short). The search
/// goes over the playlist, and its results in the playlist's box. A narrow one stacks
/// them, 2/2/1 as the wide one's rows: the player, the playlist under it, then the
/// lists, with no globe and no middle row. Where the station is goes in the player when
/// there's no globe. A very short window has only the player and the playlist.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Top {
    /// The rows the player's box takes: in a wide window, the whole row of boxes.
    pub(super) height: u16,
    /// The player's rows, inside its border.
    pub(super) rows: Vec<Part>,
    /// Wide: the player's width and the globe's (0 with no globe). Narrow: None.
    pub(super) widths: Option<(u16, u16)>,
    /// Narrow: the rows the search and the playlist take, under the player. Wide: 0.
    pub(super) mine: u16,
    /// The middle row's height (Recent, Played, More like this): none in a narrow or
    /// short window.
    pub(super) middle: u16,
    /// Whether the lists show: not in a very short window.
    pub(super) lists: bool,
}

impl Top {
    pub(super) fn plan(state: &State, area: Rect) -> Self {
        let search = search_rows(area.height);
        let lists = area.height >= LISTS_FROM;
        if area.width >= TOP_ROW_FROM {
            // Under the header: two fifths for the main row, two for the middle row
            // (Recent, Played, More like this) and one for the lists, which keep at least
            // LISTS_KEEP rows (the middle row makes way). With no middle row, the main
            // row and the lists share the window. The same for every station, and before
            // anything plays, so nothing jumps.
            let room = area.height.saturating_sub(2);
            let (height, middle) = if !lists {
                (room.max(3), 0) // all of it, for the player and the playlist
            } else if area.height >= MIDDLE_FROM {
                let two_fifths = (room * 2 + 2) / 5;
                (two_fifths, two_fifths.min(room.saturating_sub(two_fifths + LISTS_KEEP)))
            } else {
                let most = area.height.saturating_sub(1 + LISTS_KEEP);
                (area.height.div_ceil(2).min(most).saturating_sub(1).max(3), 0)
            };
            let sixths = |n: u16| (area.width * n + GRID / 2) / GRID;
            let player = sixths(3);
            // The globe's box at its smallest: its borders, the globe and the caption.
            let map_least = 2 + MAP_ROWS_MIN + 2;
            let map = if lists && state.look.map_style != MapStyle::Off && height >= map_least { sixths(1) } else { 0 };
            let rows = player_rows(&state.player, player < PLAYER_NARROW, height - 2);
            return Self { height, rows, widths: Some((player, map)), mine: 0, middle, lists };
        }
        // Stacked, 2/2/1 as in a wide window: two fifths for the player, two for the
        // search and the playlist, one for the lists, which keep LISTS_KEEP rows when
        // they can (the playlist makes way, down to three rows of its own).
        let room = area.height.saturating_sub(2);
        let two_fifths = (room * 2 + 2) / 5;
        let height = if lists { two_fifths } else { room / 2 }.max(3);
        let mine = if lists {
            two_fifths.min(room.saturating_sub(height + LISTS_KEEP)).max(search + 3)
        } else {
            room.saturating_sub(height) // the rest, with no lists under it
        };
        let rows = player_rows(&state.player, area.width < PLAYER_NARROW, height - 2);
        Self { height, rows, widths: None, mine, middle: 0, lists }
    }
}

/// The top of the screen: the player, the search over the playlist, and the globe in a
/// row; or in a narrow window the player, with the search and the playlist in `below`.
pub(super) fn draw_top(ui: &mut Ui, area: Rect, below: Rect, state: &State, top: &Top) {
    let search_rows = search_rows(ui.frame.area().height);
    let Some((player, map)) = top.widths else {
        ui.hits.player = area;
        draw_player(ui, area, state, &top.rows, true);
        draw_search_and_mine(ui, below, state, search_rows);
        return;
    };
    let [player_area, mine, map_area] =
        Layout::horizontal([Constraint::Length(player), Constraint::Fill(1), Constraint::Length(map)]).areas(area);
    ui.hits.player = player_area;
    draw_player(ui, player_area, state, &top.rows, map == 0);
    draw_search_and_mine(ui, mine, state, search_rows);
    if map > 0 {
        let spot = state.spot();
        let painted = state.globe.painted.as_ref().filter(|_| state.pictures());
        let view = (state.look.map_style != MapStyle::Off)
            .then(|| (state.globe_view(Instant::now()), state.cell_aspect, painted));
        let picture = state.globe.weather.as_ref().and_then(Showing::picture);
        map_box(ui, map_area, &spot, view, picture, state.twinkle(), state.config.weather);
    }
}

/// The search, and under it the playlist's box, where its results show.
fn draw_search_and_mine(ui: &mut Ui, area: Rect, state: &State, search_rows: u16) {
    let [search, mine] = Layout::vertical([Constraint::Length(search_rows), Constraint::Fill(1)]).areas(area);
    search_box(ui, search, &state.search, state.clock);
    draw_column(ui, mine, state, Pane::Box(MINE), None);
}

/// The player: the station, how long it has played, the equalizer, the song and the
/// controls, one under the other. `with_place`: there's no map, so where the station
/// is goes on the right of the second row.
pub(super) fn draw_player(ui: &mut Ui, area: Rect, state: &State, rows: &[Part], with_place: bool) {
    let t = ui.t;
    let block = framed(false, t).padding(sides(panel_padding(area.width)));
    let inner = block.inner(area);
    ui.frame.render_widget(block, area);
    if inner.height == 0 || inner.width == 0 {
        return;
    }
    let row_at = |i: usize| Rect { y: inner.y + i as u16, height: 1, ..inner }.intersection(inner);

    // What the player shows from the rest of the state: whether the station is in the
    // playlist and the song liked; before anything plays, the station played last.
    let station = state.player.station();
    let favorite = station.is_some_and(|station| state.is_favorite(&station.stationuuid));
    let title = state.player.now.as_ref().and_then(|now| now.title.as_deref());
    let liked = title.is_some_and(|title| state.is_liked(title));
    let last = state.library.recent.first().map(|station| station.display_name().to_string());
    // Where it is, with the time and weather there, when there's no globe to show it.
    let spot = with_place.then(|| state.spot());
    let hour = (state.now_unix + i64::from(state.local_offset)).rem_euclid(86_400) / 3600;

    for (i, part) in rows.iter().enumerate() {
        let row = row_at(i);
        let now = state.player.now.as_ref();
        match (part, now) {
            // Before anything plays, the same rows welcome you: a greeting, the keys, and
            // the station you played last.
            (Part::Name, None) => greeting(ui, row, hour, spot.as_ref()),
            (Part::Song, None) => {
                let keys = [("↑↓ ←→", "browse"), ("⏎", "play"), ("n p", "station"), ("/", "search"), ("?", "keys")];
                let (line, spots) = key_hints(&keys, usize::from(row.width), "", t);
                ui.frame.render_widget(Paragraph::new(line), row);
                clickable(&mut ui.hits.keys, row, spots);
            }
            (Part::Name, Some(now)) => {
                let more = rows[i + 1..].iter().take_while(|part| **part == Part::NameMore).count();
                // The name is right over the tags; a second line goes on top of it.
                let last = row.y + more as u16;
                let (station, stopped) = (now.station.display_name(), now.playback == Playback::Stopped);
                // In pixels if it's painted for these rows, or else in big letters.
                let title = Rect { y: row.y, height: more as u16 + 1, ..row }.intersection(inner);
                ui.hits.title = title;
                let painted = state
                    .player
                    .title
                    .as_ref()
                    .filter(|painted| state.pictures() && painted.shows.cells == (title.width, title.height));
                ui.hits.title_shown = painted.map(|painted| painted.shows.clone());
                match (painted.and_then(|painted| painted.picture.as_ref()), big_letters(station, area.width, more + 1))
                {
                    (Some((picture, star)), _) => {
                        ui.frame.render_widget(Image::new(picture), title);
                        let star = Rect { x: title.x + star.x, y: title.y + star.y, ..*star }.intersection(title);
                        ui.hits.buttons.push((star, Action::ToggleFavoritePlaying));
                    }
                    (None, letters) => {
                        let height = letters.as_ref().map_or(1, Vec::len) as u16;
                        let at = Rect { y: last + 1 - height, height, ..row }.intersection(inner);
                        let step = state.effects.static_step();
                        match letters {
                            Some(letters) => big_name(ui, at, letters, stopped, favorite, step),
                            None => name(ui, at, station, stopped, favorite, step),
                        }
                    }
                }
            }
            (Part::Tags, Some(now)) => {
                tags(ui, row, &now.station, spot.as_ref());
            }
            (Part::Song, Some(now)) => {
                let typed = state.effects.progress(Effect::Song);
                song(ui, row, now, &state.player.ffmpeg, liked, state.look.still, typed);
            }
            (Part::Controls, _) => {
                let playing = now.map(|now| now.playback.is_active());
                let volume = (!rows.contains(&Part::Volume)).then_some(state.player.volume);
                controls(ui, row, playing, last.as_deref(), volume);
            }
            (Part::Volume, _) => volume_bar(ui, row, state.player.volume),
            (Part::Tags | Part::NameMore | Part::Eq | Part::Gap | Part::Pad, _) => {}
        }
    }

    // A line between the station and the sound, in the middle of the spare rows between
    // them (in a window 44 rows tall, there's one; under that, none).
    let station_end =
        rows.iter().rposition(|part| matches!(part, Part::Name | Part::NameMore | Part::Tags)).map_or(0, |i| i + 1);
    let gaps = rows[station_end..].iter().take_while(|part| **part == Part::Gap).count();
    if gaps > 0 {
        let line = "─".repeat(usize::from(inner.width)).fg(t.border_faint);
        ui.frame.render_widget(Paragraph::new(line), row_at(station_end + gaps / 2));
    }

    // The equalizer, across the whole width.
    let Some(eq_first) = rows.iter().position(|part| *part == Part::Eq) else { return };
    let eq_rows = rows.iter().filter(|part| **part == Part::Eq).count() as u16;
    let eq_area = Rect { y: inner.y + eq_first as u16, height: eq_rows, ..inner }.intersection(inner);
    ui.hits.eq_bars = equalizer(ui, eq_area, state.player.eq_style, &state.player.meter);
}
