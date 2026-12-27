//! Everything a key or a click can ask the app to do.

use std::time::Instant;

use ratatui::crossterm::event::KeyCode;
use termamp_app::jobs::Service;
use termamp_core::index::StationRef;

use crate::lists::browse::Source;
use crate::state::Pane;

#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    // Playing.
    PlayPause,
    PlaySelected,
    Play(StationRef),
    PlayFavorite(usize),
    Next,
    Previous,
    ChangeVolume(f32),

    // The playlist and songs.
    ToggleFavorite,
    ToggleFavoritePlaying,
    ToggleFavoriteOn(StationRef),
    Like,
    LikePlaying,
    Undo,
    MoveFavorite(isize),
    OpenSongMenu,
    OpenPlayingSong,
    LookupSong(Service),
    Share,
    TogglePick(usize),
    MovePicker(KeyCode),
    IntroKey(KeyCode),

    // Search and browsing.
    StartSearch,
    CloseSearch,
    FinishSearch(Instant),
    DeleteSearchChar(Instant),
    TypeSearch { ch: char, at: Instant },
    ClearSearch(Instant),
    SearchTag(usize),
    CycleSort,
    ToggleBestStreams,
    ToggleLikedOnly,
    Focus(Pane),
    CyclePane(isize),
    LeaveBox,
    GoRight,
    GoLeft,
    MoveCursor(KeyCode),
    Jump(Source),

    // The look and popups.
    CycleEqualizer,
    CycleTheme,
    ToggleGlobe,
    ToggleUnits,
    ToggleMotion,
    OpenHelp,
    OpenPage(&'static str),
    StartOver,
    ClosePopup,
    RetryFfmpeg,
    Quit,
}
