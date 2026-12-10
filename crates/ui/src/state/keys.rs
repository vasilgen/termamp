//! Keys, and the look: themes, the equalizer, the station's name and the globe.

use super::*;

impl State {
    pub fn on_key(&mut self, key: KeyEvent, now: Instant) -> Vec<Command> {
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        let shift = key.modifiers.contains(KeyModifiers::SHIFT);
        if ctrl && key.code == KeyCode::Char('c') {
            return vec![Command::Quit];
        }
        if self.popup.is_some() {
            return self.on_popup_key(key);
        }
        if self.intro {
            // Any key closes it; `?` goes on to the help.
            self.intro = false;
            self.help = key.code == KeyCode::Char('?');
            return vec![Command::SaveSettings];
        }
        if self.song_menu.is_some() {
            return self.on_song_menu_key(key);
        }
        if self.qr.is_some() {
            self.on_picker_key(key.code);
            return Vec::new();
        }
        if self.help {
            if matches!(key.code, KeyCode::Esc | KeyCode::Enter | KeyCode::Char('q' | '?')) {
                self.help = false;
            }
            return Vec::new();
        }
        if self.search_active {
            return self.on_search_key(key, ctrl, now);
        }
        match key.code {
            KeyCode::Char('q') => return vec![Command::Quit],
            KeyCode::Char('/') => self.search_active = true,
            KeyCode::Tab => self.cycle_pane(1),
            KeyCode::BackTab => self.cycle_pane(-1),
            KeyCode::Esc if self.results.is_some() || !self.search_text.is_empty() => {
                self.search_text.clear();
                return self.text_changed(now);
            }
            KeyCode::Esc if self.box_focus.is_some() && self.lists => self.box_focus = None,
            // In the playlist, ← → change station, like a radio's tuning buttons.
            KeyCode::Right if self.pane() == Pane::Box(MINE) && self.results.is_none() => return self.step(1),
            KeyCode::Left if self.pane() == Pane::Box(MINE) && self.results.is_none() => return self.step(-1),
            KeyCode::Enter => return self.enter(),
            KeyCode::Right | KeyCode::Char('l') => self.go_right(),
            KeyCode::Left | KeyCode::Char('h') | KeyCode::Backspace => self.go_left(),
            KeyCode::Char(' ') => return self.toggle(),
            KeyCode::Char('f') => match self.target_station() {
                Some(station) => return self.toggle_favorite(station),
                None => self.say("Select a station first, then press f.".into()),
            },
            KeyCode::Char('c') => self.share(),
            KeyCode::Char('u') => return self.undo_remove(),
            KeyCode::Char('L') => return self.toggle_like(),
            KeyCode::Char('o') => return self.open_song_menu(),
            KeyCode::Char('J') => return self.move_favorite(1),
            KeyCode::Char('K') => return self.move_favorite(-1),
            KeyCode::Down if shift => return self.move_favorite(1),
            KeyCode::Up if shift => return self.move_favorite(-1),
            KeyCode::Char(digit @ '1'..='9') => return self.play_favorite(digit as usize - '1' as usize),
            KeyCode::Char('s') => self.cycle_sort(),
            KeyCode::Char('b') => return self.toggle_best_streams(),
            KeyCode::Char('+' | '=') => return self.change_volume(VOLUME_STEP),
            KeyCode::Char('-' | '_') => return self.change_volume(-VOLUME_STEP),
            KeyCode::Char('?') => self.help = true,
            KeyCode::Char('e') => return self.cycle_equalizer(),
            KeyCode::Char('T') => return self.cycle_title(),
            KeyCode::Char('t') => return self.cycle_theme(),
            KeyCode::Char('m') => return self.toggle_globe(),
            KeyCode::Char('w') => return self.toggle_units(),
            KeyCode::Char('n' | '>') => return self.step(1),
            KeyCode::Char('p' | '<') => return self.step(-1),
            // The letters underlined in the boxes' titles (see `Source::key`).
            KeyCode::Char('a') => self.jump(Source::Library),
            KeyCode::Char('y') => self.jump(Source::Section(Section::Favorites)),
            KeyCode::Char('d') => self.jump(Source::Played),
            KeyCode::Char('i') => self.jump(Source::Section(Section::Recent)),
            KeyCode::Char('r') => self.jump(Source::Similar),
            KeyCode::Char('v') => self.toggle_liked_only(),
            code => self.move_cursor(code),
        }
        Vec::new()
    }

    pub(super) fn enter(&mut self) -> Vec<Command> {
        if self.selected_song().is_some() {
            return self.open_song_menu();
        }
        match self.selected_station().cloned() {
            Some(station) => self.play(station),
            None => {
                self.go_right();
                Vec::new()
            }
        }
    }

    pub(super) fn on_search_key(&mut self, key: KeyEvent, ctrl: bool, now: Instant) -> Vec<Command> {
        match key.code {
            KeyCode::Esc => self.search_active = false,
            KeyCode::Enter => {
                self.search_active = false;
                if self.search_due.is_some() {
                    self.search_due = Some(now); // search now instead of waiting
                    return self.on_tick(now);
                }
            }
            KeyCode::Backspace => {
                self.search_text.pop();
                return self.text_changed(now);
            }
            KeyCode::Char('u') if ctrl => {
                self.search_text.clear();
                return self.text_changed(now);
            }
            KeyCode::Char(c) if !ctrl => {
                self.search_text.push(c);
                return self.text_changed(now);
            }
            code => self.move_cursor(code),
        }
        Vec::new()
    }

    pub(super) fn on_popup_key(&mut self, key: KeyEvent) -> Vec<Command> {
        match key.code {
            KeyCode::Esc | KeyCode::Enter | KeyCode::Char('q') => self.popup = None,
            KeyCode::Char('r') => return self.get_ffmpeg(),
            _ => {}
        }
        Vec::new()
    }

    /// `T`, or a click on the name: the next way of drawing it (pixel letters, large,
    /// dots, plain).
    pub(super) fn cycle_title(&mut self) -> Vec<Command> {
        self.title_style = self.title_style.next();
        self.say(format!("Title: {}. Click it or press T to change.", self.title_style.label()));
        vec![Command::SaveSettings]
    }

    pub(super) fn cycle_equalizer(&mut self) -> Vec<Command> {
        self.eq_style = self.eq_style.next();
        self.say(format!("Equalizer: {}. Press e to change.", self.eq_style.label()));
        vec![Command::SaveSettings]
    }

    /// `w`, or a click on the weather: the temperature in °C or °F.
    pub(super) fn toggle_units(&mut self) -> Vec<Command> {
        let units = self.units().next();
        self.units = Some(units);
        self.say(format!("Weather: {}. Click it or press w to change.", units.label()));
        vec![Command::SaveSettings]
    }

    /// `m`: the globe off, or back on.
    pub(super) fn toggle_globe(&mut self) -> Vec<Command> {
        self.map_style = self.map_style.next();
        self.say(match self.map_style {
            MapStyle::Globe => "Globe on. Press m to turn it off.".into(),
            MapStyle::Off => "Globe off. Press m to bring it back.".into(),
        });
        vec![Command::SaveSettings]
    }

    pub(super) fn cycle_theme(&mut self) -> Vec<Command> {
        self.theme_index = (self.theme_index + 1) % self.themes.len();
        self.theme = Theme::new(&self.themes[self.theme_index], self.depth);
        let (number, of) = (self.theme_index + 1, self.themes.len());
        self.say(format!("Theme: {} ({number} of {of}). Press t for the next.", self.theme.name));
        vec![Command::SaveSettings]
    }
}
