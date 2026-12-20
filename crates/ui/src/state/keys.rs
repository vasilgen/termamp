//! Which key sends which action, and the look's actions.

use super::*;

impl State {
    pub fn on_key(&mut self, key: KeyEvent, now: Instant) -> Vec<Command> {
        self.action_for(key, now).map(|action| self.update(action)).unwrap_or_default()
    }

    /// A clickable key hint sends the same action as the key it shows.
    pub(super) fn on_hint(&mut self, code: KeyCode, now: Instant) -> Vec<Command> {
        self.action_for(KeyEvent::from(code), now).map(|action| self.update(action)).unwrap_or_default()
    }

    fn action_for(&self, key: KeyEvent, now: Instant) -> Option<Action> {
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        let shift = key.modifiers.contains(KeyModifiers::SHIFT);
        if ctrl && key.code == KeyCode::Char('c') {
            return Some(Action::Quit);
        }
        match &self.popup {
            Some(Popup::Ffmpeg(_)) => {
                return match key.code {
                    KeyCode::Esc | KeyCode::Enter | KeyCode::Char('q') => Some(Action::ClosePopup),
                    KeyCode::Char('r') => Some(Action::RetryFfmpeg),
                    _ => None,
                };
            }
            Some(Popup::Intro) => {
                return Some(if key.code == KeyCode::Char('?') { Action::OpenHelp } else { Action::ClosePopup });
            }
            Some(Popup::SongMenu(_)) => {
                return match key.code {
                    KeyCode::Esc | KeyCode::Char('q' | 'o') => Some(Action::ClosePopup),
                    KeyCode::Char(ch) => Service::ALL
                        .into_iter()
                        .find(|service| service.key() == ch.to_ascii_lowercase())
                        .map(Action::LookupSong),
                    _ => None,
                };
            }
            Some(Popup::Qr(_)) => {
                return Some(match key.code {
                    KeyCode::Esc | KeyCode::Enter | KeyCode::Char('q' | 'c') => Action::ClosePopup,
                    code => Action::MovePicker(code),
                });
            }
            Some(Popup::Help) => {
                return matches!(key.code, KeyCode::Esc | KeyCode::Enter | KeyCode::Char('q' | '?'))
                    .then_some(Action::ClosePopup);
            }
            None => {}
        }
        if self.search_active {
            return Some(match key.code {
                KeyCode::Esc => Action::CloseSearch,
                KeyCode::Enter => Action::FinishSearch(now),
                KeyCode::Backspace => Action::DeleteSearchChar(now),
                KeyCode::Char('u') if ctrl => Action::ClearSearch(now),
                KeyCode::Char(ch) if !ctrl => Action::TypeSearch { ch, at: now },
                code => Action::MoveCursor(code),
            });
        }
        Some(match key.code {
            KeyCode::Char('q') => Action::Quit,
            KeyCode::Char('/') => Action::StartSearch,
            KeyCode::Tab => Action::CyclePane(1),
            KeyCode::BackTab => Action::CyclePane(-1),
            KeyCode::Esc if self.results.is_some() || !self.search_text.is_empty() => Action::ClearSearch(now),
            KeyCode::Esc if self.box_focus.is_some() && self.lists => Action::LeaveBox,
            // In the playlist, ← → change station, like a radio's tuning buttons.
            KeyCode::Right if self.pane() == Pane::Box(MINE) && self.results.is_none() => Action::Next,
            KeyCode::Left if self.pane() == Pane::Box(MINE) && self.results.is_none() => Action::Previous,
            KeyCode::Enter => Action::PlaySelected,
            KeyCode::Right | KeyCode::Char('l') => Action::GoRight,
            KeyCode::Left | KeyCode::Char('h') | KeyCode::Backspace => Action::GoLeft,
            KeyCode::Char(' ') => Action::PlayPause,
            KeyCode::Char('f') => Action::ToggleFavorite,
            KeyCode::Char('c') => Action::Share,
            KeyCode::Char('u') => Action::Undo,
            KeyCode::Char('L') => Action::Like,
            KeyCode::Char('o') => Action::OpenSongMenu,
            KeyCode::Char('J') => Action::MoveFavorite(1),
            KeyCode::Char('K') => Action::MoveFavorite(-1),
            KeyCode::Down if shift => Action::MoveFavorite(1),
            KeyCode::Up if shift => Action::MoveFavorite(-1),
            KeyCode::Char(digit @ '1'..='9') => Action::PlayFavorite(digit as usize - '1' as usize),
            KeyCode::Char('s') => Action::CycleSort,
            KeyCode::Char('b') => Action::ToggleBestStreams,
            KeyCode::Char('+' | '=') => Action::ChangeVolume(VOLUME_STEP),
            KeyCode::Char('-' | '_') => Action::ChangeVolume(-VOLUME_STEP),
            KeyCode::Char('?') => Action::OpenHelp,
            KeyCode::Char('e') => Action::CycleEqualizer,
            KeyCode::Char('t') => Action::CycleTheme,
            KeyCode::Char('m') => Action::ToggleGlobe,
            KeyCode::Char('w') => Action::ToggleUnits,
            KeyCode::Char('n' | '>') => Action::Next,
            KeyCode::Char('p' | '<') => Action::Previous,
            // The letters underlined in the boxes' titles (see `Source::key`).
            KeyCode::Char('a') => Action::Jump(Source::Library),
            KeyCode::Char('y') => Action::Jump(Source::Section(Section::Favorites)),
            KeyCode::Char('d') => Action::Jump(Source::Played),
            KeyCode::Char('i') => Action::Jump(Source::Section(Section::Recent)),
            KeyCode::Char('r') => Action::Jump(Source::Similar),
            KeyCode::Char('v') => Action::ToggleLikedOnly,
            code => Action::MoveCursor(code),
        })
    }

    pub(super) fn cycle_equalizer(&mut self) -> Vec<Command> {
        self.player.eq_style = self.player.eq_style.next();
        self.say(format!("Equalizer: {}. Press e to change.", self.player.eq_style.label()));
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
