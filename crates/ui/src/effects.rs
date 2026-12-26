//! Effects: what moves for a moment when something happens, unless motion is off (`x`).
//! The columns slide; a new song's title types itself in; a station comes in through
//! static; and the app opens, and closes, like an old television. Popups are just there.
//!
//! The clock's tick starts and ends them ([`State::move_effects`]): it compares what's on
//! screen with what was there a tick ago, so nothing else has to say what moves. Drawing
//! draws the screen as it will be, then takes it back to where the effect is
//! ([`Effects::progress`]), mostly by drawing cells again from another place ([`redraw`]).

use std::time::{Duration, Instant};

use ratatui::buffer::{Buffer, Cell};
use ratatui::layout::Rect;
use ratatui::style::{Color, Stylize};
use ratatui::text::Line;
use unicode_width::UnicodeWidthStr;

use crate::lists::view::columns_shown;
use crate::pixels::Pixels;
use crate::player::state::{Ffmpeg, Playback};
use crate::shared::scatter;
use crate::state::{Command, State, thousands};
use crate::theme::Theme;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Effect {
    /// The lists' columns, when others come into view.
    Columns,
    /// The title of a new song.
    Song,
    /// Another station: static on its name.
    Station,
    /// The app opens: a few lines about it, then the screen.
    Boot,
    /// The screen collapses, then the app closes.
    Quit,
}

impl Effect {
    fn lasts(self) -> Duration {
        Duration::from_millis(match self {
            Self::Columns => 250,
            Self::Song | Self::Station => 400,
            Self::Boot => 1000,
            Self::Quit => 350,
        })
    }
}

/// The part of [`Effect::Boot`] with the lines; the rest is the screen opening.
const BOOT_LINES: f32 = 0.65;
/// The part of the screen opening or collapsing when it's only a bright line.
const TUBE_LINE: f32 = 0.35;
/// The static clears in this many steps: the name in pixels is painted again for each.
pub const STATIC_STEPS: u8 = 8;

#[derive(Default)]
pub struct Effects {
    /// What's moving, and since when.
    running: Vec<(Effect, Instant)>,
    /// The last tick.
    now: Option<Instant>,
    /// How far right of their places the columns start to slide (negative: left).
    slide: i32,
    seen: Seen,
}

/// What was on screen at the last tick: when it changes, something moves.
#[derive(Default)]
struct Seen {
    station: Option<String>,
    /// The last song shown, even while the station buffers.
    song: Option<String>,
    /// The lists' width, and the first column in view.
    columns: (u16, usize),
}

impl Effects {
    fn start(&mut self, effect: Effect, now: Instant) {
        self.stop(effect);
        self.running.push((effect, now));
    }

    fn stop(&mut self, effect: Effect) {
        self.running.retain(|&(running, _)| running != effect);
    }

    /// How far `effect` has come, from 0 to 1, as of the last tick. None if it's not on.
    pub fn progress(&self, effect: Effect) -> Option<f32> {
        let &(_, since) = self.running.iter().find(|&&(running, _)| running == effect)?;
        let elapsed = self.now.map_or(Duration::ZERO, |now| now.saturating_duration_since(since));
        Some((elapsed.as_secs_f32() / effect.lasts().as_secs_f32()).min(1.0))
    }

    pub fn is_running(&self) -> bool {
        !self.running.is_empty()
    }

    /// Whether the app is opening or closing.
    fn on_whole_screen(&self) -> bool {
        self.progress(Effect::Boot).or(self.progress(Effect::Quit)).is_some()
    }

    /// How many of its steps the static on the station's name has cleared.
    pub fn static_step(&self) -> Option<u8> {
        self.progress(Effect::Station).map(|progress| (progress * f32::from(STATIC_STEPS)) as u8)
    }
}

impl State {
    /// The app opens, unless motion is off.
    pub fn boot(&mut self) {
        if !self.look.still {
            self.effects.start(Effect::Boot, Instant::now());
        }
    }

    /// `q`: the sound stops and the screen collapses, then the app closes (see
    /// [`State::move_effects`]). With motion off, or asked again, it closes at once.
    pub(crate) fn quit(&mut self) -> Vec<Command> {
        if self.look.still || self.effects.progress(Effect::Quit).is_some() {
            return vec![Command::Quit];
        }
        self.effects.stop(Effect::Boot);
        self.effects.start(Effect::Quit, Instant::now());
        vec![Command::Stop]
    }

    /// A key or a click while the app opens or closes skips the rest of it, and does
    /// nothing else. None at any other time.
    pub(crate) fn skip_effect(&mut self) -> Option<Vec<Command>> {
        if self.effects.progress(Effect::Quit).is_some() {
            return Some(vec![Command::Quit]);
        }
        self.effects.progress(Effect::Boot)?;
        self.effects.stop(Effect::Boot);
        Some(Vec::new())
    }

    /// Whether the globe and the station's name show in pixels, where pictures can be
    /// shown: not while the whole screen moves, nor in a terminal under a popup, which
    /// can't cover a part of a picture there. In a window it can.
    pub fn pictures(&self) -> bool {
        let covered = self.modal() && !matches!(self.pixels, Some(Pixels::Window { .. }));
        !covered && !self.effects.on_whole_screen()
    }

    /// Paints them again if they aren't the size of the rows drawing just kept for them (the
    /// window's size changed, or they're new on screen). True if one was.
    pub(crate) fn resize_pictures(&mut self, now: Instant) -> bool {
        if self.pixels.is_none() || !self.pictures() {
            return false;
        }
        let size = |area: Rect| (!area.is_empty()).then_some((area.width, area.height));
        let (map, title) = (size(self.hits.map), size(self.hits.title));
        let globe = map.is_some() && map != self.globe.painted.as_ref().map(|painted| painted.shows.cells);
        let name = title.is_some() && title != self.player.title.as_ref().map(|painted| painted.shows.cells);
        if globe {
            self.paint_globe(now);
        }
        if name {
            self.paint_title();
        }
        globe || name
    }

    /// Whether they're faded with the rest, under a popup.
    pub(crate) fn pictures_faded(&self) -> bool {
        self.modal() && self.pictures()
    }

    /// Each tick: ends the effects that are over, and starts what moves now that something
    /// changed on screen. True when the screen has collapsed: time to close. While the app
    /// opens or closes nothing else moves, and with motion off nothing does.
    pub(crate) fn move_effects(&mut self, now: Instant) -> bool {
        let quitting = self.effects.progress(Effect::Quit).is_some();
        self.effects.now = Some(now);
        self.effects.running.retain(|&(effect, since)| now.saturating_duration_since(since) < effect.lasts());
        if quitting && self.effects.progress(Effect::Quit).is_none() {
            return true;
        }

        let before = std::mem::take(&mut self.effects.seen);
        let width = self.hits.lists.width;
        let (widths, first) = if width == 0 {
            (Vec::new(), 0) // not on screen
        } else {
            let (widths, shown) = columns_shown(self, width);
            (widths, *shown.start())
        };
        let on = self.player.now.as_ref();
        let station = on.map(|on| on.station.stationuuid.clone());
        let title = on.filter(|on| on.playback == Playback::Playing).and_then(|on| on.title.clone());
        let song = title.or_else(|| before.song.clone().filter(|_| station == before.station));
        self.effects.seen = Seen { station, song, columns: (width, first) };

        if self.look.still {
            self.effects.running.clear();
        }
        if self.look.still || self.effects.on_whole_screen() {
            return false;
        }
        let seen = &self.effects.seen;
        let mut starts = Vec::new();
        if seen.station.is_some() && seen.station != before.station {
            starts.push(Effect::Station);
        }
        if seen.song.is_some() && seen.song != before.song {
            starts.push(Effect::Song);
        }
        let (width_before, first_before) = before.columns;
        if width == width_before && first != first_before {
            // As if all the columns were one strip: it moves by those that go, or come.
            let (from, to) = (first.min(first_before), first.max(first_before));
            let moved = widths.iter().take(to).skip(from).sum::<u16>().min(width);
            self.effects.slide = if first > first_before { i32::from(moved) } else { -i32::from(moved) };
            starts.push(Effect::Columns);
        }
        for effect in starts {
            self.effects.start(effect, now);
        }
        false
    }
}

/// Fast at first, then slower: how far a thing has moved after `progress` of its time.
fn eased(progress: f32) -> f32 {
    1.0 - (1.0 - progress).powi(2)
}

/// Draws `area` again: each cell as the one now at the place `from` gives for it, or
/// blank where it gives none.
fn redraw(buffer: &mut Buffer, area: Rect, t: &Theme, from: impl Fn(i32, i32) -> Option<(i32, i32)>) {
    let (drawn, blank) = (buffer.clone(), blank(t));
    let area = area.intersection(buffer.area);
    for at in area.positions() {
        let source = from(i32::from(at.x), i32::from(at.y));
        let cell = source.and_then(|(x, y)| drawn.cell((u16::try_from(x).ok()?, u16::try_from(y).ok()?)));
        buffer[at] = cell.unwrap_or(&blank).clone();
        // Half a wide letter at the edge would push the terminal's next line along.
        if at.x + 1 == area.right() && buffer[at].symbol().width() > 1 {
            buffer[at].set_symbol(" ");
        }
    }
}

/// A cell with nothing in it but the page's colour.
fn blank(t: &Theme) -> Cell {
    let mut cell = Cell::default();
    cell.set_bg(t.background.unwrap_or(Color::Reset));
    cell
}

/// The lists in `area` sliding to their places.
pub fn slide_columns(buffer: &mut Buffer, area: Rect, effects: &Effects, t: &Theme) {
    let Some(progress) = effects.progress(Effect::Columns) else { return };
    let right = (effects.slide as f32 * (1.0 - eased(progress))) as i32;
    let columns = i32::from(area.x)..i32::from(area.right());
    redraw(buffer, area, t, |x, y| columns.contains(&(x - right)).then_some((x - right, y)));
}

/// The static at (`x`, `y`), `step` steps into clearing: a number that looks random, or
/// None where it has cleared. Each step has its own.
pub fn noise(x: u32, y: u32, step: u8) -> Option<u64> {
    let n = scatter(u64::from(step) << 48 | u64::from(x) << 24 | u64::from(y));
    (n % u64::from(STATIC_STEPS) >= u64::from(step)).then_some(n >> 8)
}

/// Static on the letters in `area`, `step` steps into clearing: some of their cells are
/// dim, some out. What's empty stays so.
pub fn static_on(buffer: &mut Buffer, area: Rect, step: u8, t: &Theme) {
    for at in area.intersection(buffer.area).positions() {
        match noise(u32::from(at.x), u32::from(at.y), step) {
            _ if buffer[at].symbol() == " " => continue,
            Some(n) if n % 2 == 0 => buffer[at].set_fg(t.dim),
            Some(_) => buffer[at].set_symbol(" "),
            None => continue,
        };
    }
}

/// The whole screen, while the app opens or closes: over everything else.
pub fn whole_screen(buffer: &mut Buffer, state: &State) {
    let t = &state.look.theme;
    if let Some(progress) = state.effects.progress(Effect::Quit) {
        tube(buffer, 1.0 - progress, t);
    } else if let Some(progress) = state.effects.progress(Effect::Boot) {
        match (progress - BOOT_LINES) / (1.0 - BOOT_LINES) {
            opening if opening >= 0.0 => tube(buffer, opening, t),
            _ => boot_lines(buffer, state, progress / BOOT_LINES),
        }
    }
}

/// The screen as an old television's when it's turned on or off, `open` from 0 to 1: a
/// bright line grows from the middle, then the picture opens from it.
fn tube(buffer: &mut Buffer, open: f32, t: &Theme) {
    let area = buffer.area;
    let tall = f32::from(area.height);
    let height = tall * eased((open - TUBE_LINE).max(0.0) / (1.0 - TUBE_LINE));
    // Each row from the one as far from the middle in the whole picture.
    redraw(buffer, area, t, |x, y| {
        let from = (y as f32 + 0.5 - tall / 2.0) * tall / height + tall / 2.0;
        (height >= 1.0 && (0.0..tall).contains(&from)).then_some((x, from as i32))
    });
    if height < 2.0 {
        let line = (f32::from(area.width) * (open / TUBE_LINE).min(1.0)) as u16;
        let line = Rect { x: area.x + (area.width - line) / 2, y: area.y + area.height / 2, width: line, height: 1 };
        for at in line.intersection(area).positions() {
            buffer[at].set_char('━').set_fg(t.text);
        }
    }
}

/// What the app starts with, a line after another, as an old computer does, up to
/// `progress` of them: what's there, then how it is.
fn boot_lines(buffer: &mut Buffer, state: &State, progress: f32) {
    let t = &state.look.theme;
    let area = buffer.area;
    *buffer = Buffer::filled(area, blank(t));
    let stations = |count: usize| format!("{} {}", thousands(count), if count == 1 { "station" } else { "stations" });
    let lines = [
        ("termamp", env!("CARGO_PKG_VERSION").to_string()),
        ("speakers", "ok".into()), // the app doesn't start without them
        ("ffmpeg", if state.player.ffmpeg == Ffmpeg::Ready { "ok" } else { "not here yet" }.into()),
        ("playlist", stations(state.library.favorites.len())),
        ("directory", state.index.as_ref().map_or("loading".into(), |index| stations(index.count(state.streams())))),
    ];
    let shown = progress * lines.len() as f32;
    for (i, (what, how)) in lines.into_iter().enumerate() {
        let mut line = Line::from(format!("{what:<11}").fg(if i == 0 { t.accent } else { t.dim }));
        if shown >= i as f32 + 0.5 {
            line.push_span(how.fg(t.text));
        }
        let y = area.y + 1 + i as u16;
        if shown >= i as f32 && y < area.bottom() {
            buffer.set_line(area.x + 3, y, &line, area.width.saturating_sub(3));
        }
    }
}

#[cfg(test)]
mod tests;
