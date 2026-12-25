//! Which key sends which action. While a popup is open, its own keys (see
//! [`crate::popups::Popup::action_for`]).

use std::time::Instant;

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use crate::action::Action;
use crate::lists::browse::{Section, Source};
use crate::player::state::VOLUME_STEP;
use crate::state::{Command, MINE, Pane, State};

impl State {
    pub fn on_key(&mut self, key: KeyEvent, now: Instant) -> Vec<Command> {
        let action = self.action_for(key, now);
        if !matches!(action, Some(Action::Quit))
            && let Some(commands) = self.skip_effect()
        {
            return commands;
        }
        action.map(|action| self.update(action)).unwrap_or_default()
    }

    /// A clickable key hint sends the same action as the key it shows.
    pub(crate) fn on_hint(&mut self, code: KeyCode, now: Instant) -> Vec<Command> {
        self.action_for(KeyEvent::from(code), now).map(|action| self.update(action)).unwrap_or_default()
    }

    fn action_for(&self, key: KeyEvent, now: Instant) -> Option<Action> {
        // Windows says Ctrl and Alt for AltGr, which types a `#` on some keyboards.
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL) && !key.modifiers.contains(KeyModifiers::ALT);
        let shift = key.modifiers.contains(KeyModifiers::SHIFT);
        if ctrl && key.code == KeyCode::Char('c') {
            return Some(Action::Quit);
        }
        if let Some(popup) = &self.popup {
            return popup.action_for(key.code);
        }
        if self.search.active {
            return Some(match key.code {
                KeyCode::Esc => Action::CloseSearch,
                KeyCode::Enter => Action::FinishSearch(now),
                KeyCode::Backspace => Action::DeleteSearchChar(now),
                KeyCode::Char('u') if ctrl => Action::ClearSearch(now),
                KeyCode::Char(ch) if !ctrl => Action::TypeSearch { ch, at: now },
                code => Action::MoveCursor(code),
            });
        }
        if ctrl && matches!(key.code, KeyCode::Char(_)) {
            return None; // Ctrl+U isn't u
        }
        Some(match key.code {
            KeyCode::Char('q') => Action::Quit,
            KeyCode::Char('/') => Action::StartSearch,
            KeyCode::Tab => Action::CyclePane(1),
            KeyCode::BackTab => Action::CyclePane(-1),
            KeyCode::Esc if self.search.results.is_some() || !self.search.text.is_empty() => Action::ClearSearch(now),
            KeyCode::Esc if self.lists.box_focus.is_some() && self.lists.on_screen => Action::LeaveBox,
            // In the playlist, ← → change station, like a radio's tuning buttons.
            KeyCode::Right if self.pane() == Pane::Box(MINE) && self.search.results.is_none() => Action::Next,
            KeyCode::Left if self.pane() == Pane::Box(MINE) && self.search.results.is_none() => Action::Previous,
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
            KeyCode::Char('x') => Action::ToggleMotion,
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
}
