//! The QR picker (`c`): a code of a link to termamp's page for phones, and beside it the
//! playlist, with the stations in the code ticked. The phone's camera opens the link, and
//! the page plays them (see [`termamp_app::share`]).

use std::time::Instant;

use qrcode::{EcLevel, QrCode};
use ratatui::crossterm::event::{KeyCode, MouseEventKind};
use ratatui::layout::{Constraint, Layout, Position, Rect};
use ratatui::style::{Style, Stylize};
use ratatui::text::Line;
use ratatui::widgets::{Padding, TableState};
use termamp_app::share::session_link;
use termamp_core::index::StationRef;
use termamp_core::station::Station;
use unicode_width::UnicodeWidthStr;

use super::{POPUP_EDGES, POPUP_PADDING, Popup, centered, open, popup_block};
use crate::action::Action;
use crate::shared::{Ui, clickable, draw_scroll_thumb, key_hints, truncate, window};
use crate::state::{Command, PAGE, State};

/// The most stations the QR code takes: the phone's player shows five.
pub const SHARE_MOST: usize = 5;
/// The margin round the code, in squares, in its light colour: scanners need one.
const QR_MARGIN: usize = 2;
/// Between the code and the playlist beside it.
const QR_GAP: u16 = 3;
/// Under the code and the playlist: a blank row, the note, the link and the keys.
const QR_FOOT: u16 = 4;
/// Over the code and the playlist: room under the popup's title.
const QR_TOP: u16 = 1;
/// The playlist's width in the QR picker, at least and at most.
const PICKER_WIDTH: (u16, u16) = (38, 44);

/// The playlist, with the stations the code takes to your phone ticked.
#[derive(Debug, Default)]
pub struct Picker {
    /// One for each station in the playlist, in its order: in the code or not.
    pub ticked: Vec<bool>,
    /// The row with the cursor, and how far the list is scrolled.
    pub table: TableState,
}

impl Picker {
    /// The stations ticked, in the `playlist`'s order.
    pub fn shared<'a>(&self, playlist: &'a [StationRef]) -> Vec<&'a StationRef> {
        playlist.iter().zip(&self.ticked).filter(|&(_, &on)| on).map(|(station, _)| station).collect()
    }
}

/// esc, ⏎, q or c close it; the other keys move the cursor and tick (see
/// [`State::on_picker_key`]).
pub fn action_for(code: KeyCode) -> Action {
    match code {
        KeyCode::Esc | KeyCode::Enter | KeyCode::Char('q' | 'c') => Action::ClosePopup,
        code => Action::MovePicker(code),
    }
}

impl State {
    /// `c`: the QR picker, on the playlist. The first [`SHARE_MOST`] are ticked.
    pub(crate) fn share(&mut self) {
        let count = self.library.favorites.len();
        if count == 0 {
            self.say("The playlist is empty. Press f on a station to add it, then c.".into());
            return;
        }
        self.message = None; // the picker shows what's said while it's open
        let ticked = (0..count).map(|row| row < SHARE_MOST).collect();
        self.popup = Some(Popup::Qr(Picker { ticked, table: TableState::default().with_selected(Some(0)) }));
    }

    /// A key in the QR picker: ↑↓ and the like move, space ticks and unticks. Other keys
    /// do nothing while it's open.
    pub(crate) fn on_picker_key(&mut self, code: KeyCode) {
        let Some(Popup::Qr(picker)) = &mut self.popup else { return };
        let (row, last) = (picker.table.selected().unwrap_or(0), picker.ticked.len().saturating_sub(1));
        let to = match code {
            KeyCode::Char(' ') => return self.tick(row),
            KeyCode::Up | KeyCode::Char('k') => row.saturating_sub(1),
            KeyCode::Down | KeyCode::Char('j') => row + 1,
            KeyCode::PageUp => row.saturating_sub(PAGE),
            KeyCode::PageDown => row + PAGE,
            KeyCode::Home | KeyCode::Char('g') => 0,
            KeyCode::End | KeyCode::Char('G') => last,
            _ => return,
        };
        picker.table.select(Some(to.min(last)));
    }

    /// Ticks the station on `row`, or unticks it. One more than [`SHARE_MOST`] is refused.
    pub(crate) fn tick(&mut self, row: usize) {
        let Some(Popup::Qr(picker)) = &mut self.popup else { return };
        let full = picker.ticked.iter().filter(|&&on| on).count() >= SHARE_MOST;
        let Some(ticked) = picker.ticked.get_mut(row) else { return };
        if !*ticked && full {
            self.say(format!("{SHARE_MOST} at most: untick one first."));
            return;
        }
        *ticked = !*ticked;
        self.message = None;
    }

    /// The mouse: a click on a station ticks or unticks it, on a `key` does what the key
    /// does, anywhere else closes the picker; the wheel moves the cursor.
    pub(crate) fn on_picker_mouse(
        &mut self,
        kind: MouseEventKind,
        at: Position,
        key: Option<KeyCode>,
        now: Instant,
    ) -> Vec<Command> {
        let row = self.hits.picks.iter().find(|(area, _)| area.contains(at)).map(|&(_, row)| row);
        match (kind, row, key) {
            (MouseEventKind::ScrollDown, ..) => self.update(Action::MovePicker(KeyCode::Down)),
            (MouseEventKind::ScrollUp, ..) => self.update(Action::MovePicker(KeyCode::Up)),
            (MouseEventKind::Down(_), Some(row), _) => {
                if let Some(Popup::Qr(picker)) = &mut self.popup {
                    picker.table.select(Some(row));
                }
                self.update(Action::TogglePick(row))
            }
            (MouseEventKind::Down(_), None, Some(code)) => self.on_hint(code, now),
            (MouseEventKind::Down(_), None, None) => self.close_popup(),
            _ => Vec::new(),
        }
    }
}

/// The code, and beside it (under it in a narrow window) the `playlist` to tick; under
/// them what's been said (`message`), or how to use it. The code is two rows of squares
/// to a line of text, in half blocks. Returns how far the list is scrolled.
pub fn view(ui: &mut Ui, picker: &Picker, playlist: &[StationRef], message: Option<&str>) -> usize {
    let t = ui.t;
    let (ticked, mut table) = (&picker.ticked, picker.table);
    let ids: Vec<&str> = picker.shared(playlist).iter().map(|station| station.stationuuid.as_str()).collect();
    let link = session_link(t.base(), ids.iter().copied());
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
    let screen = ui.frame.area();
    let wide = size + QR_GAP + list_width + POPUP_EDGES <= screen.width.saturating_sub(2);
    let (width, body) = if wide {
        (size + QR_GAP + list_width, code_rows.max(list_height))
    } else {
        (size.max(list_width), code_rows + 1 + list_height)
    };
    let area = centered(screen, width + POPUP_EDGES, QR_TOP + body + QR_FOOT + 2);
    let block = popup_block("Listen on your phone", t).padding(Padding::new(POPUP_PADDING, POPUP_PADDING, QR_TOP, 0));
    let inner = open(ui, area, block);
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
    ui.text(heading, heading_line);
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
        let buffer = ui.frame.buffer_mut();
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
        ui.hits.picks.push((line_area, row));
    }
    draw_scroll_thumb(ui.frame, rows, range.start, playlist.len(), true, t);
    let legend_lines = vec![Line::default(), Line::from("↗ plain http: may open in a new tab".fg(t.dim))];
    ui.text(legend_row, legend_lines);

    let fits = code.as_ref().is_some_and(|code| {
        let size = width_of(code);
        size <= usize::from(picture.width) && size.div_ceil(2) <= usize::from(picture.height)
    });
    let note = match (message, &code) {
        (Some(message), _) => message.to_string().fg(t.accent),
        (None, None) => "Tick a station to share it.".fg(t.dim),
        (None, Some(_)) if !fits => "Make the window bigger to see the code.".fg(t.dim),
        (None, Some(_)) => "Scan it with your phone's camera.".fg(t.dim),
    };
    let room = usize::from(inner.width);
    ui.text(note_row, truncate(Line::from(note), room));
    if code.is_some() {
        ui.text(link_row, truncate(Line::from(link.fg(t.dim)), room));
    }
    let keys = [("↑↓", "move"), ("space", "tick"), ("esc", "close")];
    let (hints, spots) = key_hints(&keys, usize::MAX, "", t);
    ui.text(keys_row, hints);
    clickable(&mut ui.hits.overlay_keys, keys_row, spots);

    if let Some(code) = code.filter(|_| fits) {
        let (dark, light) = t.qr_colours();
        let is_dark = |x: usize, y: usize| {
            // Below zero wraps round to a huge number, which is outside the code too.
            let (x, y) = (x.wrapping_sub(QR_MARGIN), y.wrapping_sub(QR_MARGIN));
            x < code.width() && y < code.width() && code[(x, y)] == qrcode::Color::Dark
        };
        let color = |x, y| if is_dark(x, y) { dark } else { light };
        // At the top left of the room kept for the biggest code, level with the playlist.
        let (width, left, top) = (width_of(&code), picture.x, picture.y);
        let buffer = ui.frame.buffer_mut();
        for row in 0..width.div_ceil(2) {
            for x in 0..width {
                let (upper, lower) = (color(x, 2 * row), color(x, 2 * row + 1));
                buffer[(left + x as u16, top + row as u16)].set_char('▀').set_fg(upper).set_bg(lower);
            }
        }
    }
    table.offset()
}

/// Whether a station streams only over plain http, which a secure web page can't play:
/// the phone's player tries it over https, and else offers to open it in a new tab.
fn plain_http(station: &Station) -> bool {
    station.stream_url().get(..7).is_some_and(|start| start.eq_ignore_ascii_case("http://"))
}
