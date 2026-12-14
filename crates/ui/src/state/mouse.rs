//! The mouse: what lights up under the pointer, clicks, double-clicks and the wheel.

use super::*;

impl State {
    /// The mouse pointer moved to `at`. True if what lights up under it changed, so the
    /// screen needs drawing again (most moves don't change it, and draw nothing).
    pub fn on_pointer(&mut self, at: Position) -> bool {
        let before = self.hover();
        self.pointer = Some(at);
        self.hover() != before
    }

    /// What's under the mouse pointer and can be clicked, from where things were on the
    /// last screen drawn: the smallest key, button or back arrow there (a key inside a
    /// hint wins over the whole hint), or else a row of a list. While a popup is open,
    /// only its keys, and the QR picker's rows.
    pub fn hover(&self) -> Option<Hover> {
        let at = self.pointer?;
        let smallest =
            |areas: Vec<Rect>| areas.into_iter().filter(|area| area.contains(at)).min_by_key(|area| area.area());
        if self.modal() {
            let key = smallest(self.hits.overlay_keys.iter().map(|&(area, _)| area).collect()).map(Hover::Button);
            let cursor = match &self.popup {
                Some(Popup::Qr(picker)) => picker.table.selected(),
                _ => None,
            };
            let row = self.hits.picks.iter().find(|&&(area, row)| area.contains(at) && Some(row) != cursor);
            return key.or(row.map(|&(area, _)| Hover::Faint(area)));
        }
        let clickable = (self.hits.keys.iter().map(|&(area, _)| area))
            .chain(self.hits.titles.iter().map(|&(area, _)| area))
            .chain(self.hits.buttons.iter().map(|&(area, _)| area))
            .collect();
        if let Some(area) = smallest(clickable) {
            // The weather is big: a faint bar.
            return Some(if area.height > 1 { Hover::Faint(area) } else { Hover::Button(area) });
        }
        // The volume and the equalizer: a faint bar too.
        if let Some(area) = [self.hits.volume, self.hits.equalizer].into_iter().find(|area| area.contains(at)) {
            return Some(Hover::Faint(area));
        }
        let (area, pane) = self.hits.column_at(at)?;
        let column = self.column(pane)?;
        let row = column.table.offset() + usize::from(at.y - area.y);
        let selected = self.pane() == pane && column.selected() == Some(row);
        (row < column.len() && !selected).then_some(Hover::Faint(Rect { y: at.y, height: 1, ..area }))
    }

    pub fn on_mouse(&mut self, mouse: MouseEvent, now: Instant) -> Vec<Command> {
        let at = Position::new(mouse.column, mouse.row);
        self.pointer = Some(at);
        if self.modal() {
            if matches!(self.popup, Some(Popup::Qr(_))) {
                return self.on_picker_mouse(mouse.kind, at, now);
            }
            if !matches!(mouse.kind, MouseEventKind::Down(_)) {
                return Vec::new();
            }
            let key = self.hits.overlay_keys.iter().find(|(area, _)| area.contains(at)).map(|&(_, code)| code);
            return match &self.popup {
                Some(Popup::Ffmpeg(_)) => key.map(|code| self.on_hint(code, now)).unwrap_or_default(),
                Some(Popup::Intro) => {
                    // A click anywhere closes it, as a key does; its `?` opens the help.
                    self.on_hint(key.unwrap_or(KeyCode::Esc), now)
                }
                Some(Popup::SongMenu(_)) => match key {
                    // A service does what it says; anywhere else closes the menu.
                    Some(code) => self.on_hint(code, now),
                    None => self.update(Action::ClosePopup),
                },
                Some(Popup::Help) => {
                    // A key does what it says; anywhere else closes help. The ones whose
                    // setting help shows keep it open, so you see it change.
                    self.popup = None;
                    let Some(code) = key else { return Vec::new() };
                    let commands = self.on_hint(code, now);
                    if matches!(code, KeyCode::Char('e' | 'm' | 'w' | 't' | 's' | 'b')) {
                        self.popup = Some(Popup::Help);
                    }
                    commands
                }
                Some(Popup::Qr(_)) | None => Vec::new(),
            };
        }
        match mouse.kind {
            MouseEventKind::ScrollDown | MouseEventKind::ScrollUp if self.hits.player.contains(at) => {
                let step = if mouse.kind == MouseEventKind::ScrollUp { VOLUME_STEP } else { -VOLUME_STEP };
                self.update(Action::ChangeVolume(step))
            }
            MouseEventKind::ScrollDown | MouseEventKind::ScrollUp => {
                if let Some((_, pane)) = self.hits.column_at(at) {
                    self.focus_pane(pane);
                    let code = if mouse.kind == MouseEventKind::ScrollDown { KeyCode::Down } else { KeyCode::Up };
                    return self.update(Action::MoveCursor(code));
                }
                Vec::new()
            }
            MouseEventKind::Down(MouseButton::Left) => self.on_click(at, now),
            _ => Vec::new(),
        }
    }

    /// The mouse in the QR picker: a click on a station ticks or unticks it, a key does
    /// what it says, a click anywhere else closes the picker; the wheel moves the cursor.
    fn on_picker_mouse(&mut self, kind: MouseEventKind, at: Position, now: Instant) -> Vec<Command> {
        let key = self.hits.overlay_keys.iter().find(|(area, _)| area.contains(at)).map(|&(_, code)| code);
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
            (MouseEventKind::Down(_), None, None) => self.update(Action::ClosePopup),
            _ => Vec::new(),
        }
    }

    /// Click selects; clicking the selected station (or double-clicking) plays it;
    /// clicking the star column adds it to the playlist or takes it out.
    pub(super) fn on_click(&mut self, at: Position, now: Instant) -> Vec<Command> {
        if let Some(&(_, code)) = self.hits.keys.iter().find(|(area, _)| area.contains(at)) {
            return self.on_hint(code, now);
        }
        if let Some(&(_, pane)) = self.hits.titles.iter().find(|(area, _)| area.contains(at)) {
            return self.update(Action::Focus(pane));
        }
        if self.hits.search.contains(at) {
            return self.update(Action::StartSearch);
        }
        self.search_active = false;
        if self.hits.volume.contains(at) {
            // The wedge has one step per cell: the cell clicked is the new top.
            let cells = f32::from(self.hits.volume.width.max(1));
            self.volume = f32::from(at.x - self.hits.volume.x + 1) / cells;
            return vec![Command::SetVolume(self.volume), Command::SaveSettings];
        }
        if self.hits.equalizer.contains(at) {
            // The next style, off too, as e does; off, a click on its place brings it
            // back. A double-click doesn't switch it twice.
            if self.last_eq_click.is_some_and(|when| now.duration_since(when) <= DOUBLE_CLICK) {
                return Vec::new();
            }
            self.last_eq_click = Some(now);
            self.eq_style = self.eq_style.next();
            self.say(format!("Equalizer: {}. Click it or press e to change.", self.eq_style.label()));
            return vec![Command::SaveSettings];
        }
        if let Some(action) = self.hits.button_at(at) {
            return self.update(action);
        }
        if self.hits.player.contains(at) {
            return Vec::new();
        }
        let Some((area, pane)) = self.hits.column_at(at) else { return Vec::new() };
        let Some(column) = self.column(pane) else { return Vec::new() };
        let row = column.table.offset() + usize::from(at.y - area.y);
        let in_list = row < column.len();
        let was_current = self.pane() == pane && column.selected() == Some(row);
        let station = column.station_at(row).cloned();
        let song = column.song_at(row).is_some();
        self.focus_pane(pane);
        if !in_list {
            return Vec::new();
        }
        let double = self
            .last_click
            .is_some_and(|(when, p, r)| p == pane && r == row && now.duration_since(when) <= DOUBLE_CLICK);
        self.last_click = Some((now, pane, row));
        if !was_current {
            self.select_in(pane, row);
        }
        if song {
            // The heart likes or unlikes it; a double-click looks it up.
            return if at.x == area.x {
                self.update(Action::Like)
            } else if double {
                self.update(Action::OpenSongMenu)
            } else {
                Vec::new()
            };
        }
        match station {
            Some(station) if at.x == area.x => self.update(Action::ToggleFavoriteOn(station)),
            Some(station) if (was_current || double) && !self.is_playing(&station.stationuuid) => {
                self.update(Action::Play(station))
            }
            None if double => self.update(Action::GoRight),
            _ => Vec::new(),
        }
    }
}
