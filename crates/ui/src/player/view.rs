//! Drawing components for the player.

use ratatui::layout::Rect;

use crate::action::Action;
use crate::shared::Ui;

/// Play/Pause, then Previous and Next once something has played. Before anything has
/// played, Play appears alone if there's a last station. Returns where the buttons end.
///
/// `playing`: `Some` whether the station is active, or `None` before anything has played.
pub(crate) fn play_buttons(ui: &mut Ui, row: Rect, playing: Option<bool>, has_last: bool) -> u16 {
    if playing.is_none() && !has_last {
        return row.x;
    }
    let label = if playing.unwrap_or(false) { " ❚❚ Pause " } else { "  ▶ Play  " };
    let mut x = row.x;
    if x + 12 > row.right() {
        return x;
    }
    ui.primary_button(Rect { x, width: 12, ..row }, label, Action::PlayPause);
    x += 13; // the button, and a space after it
    if playing.is_none() {
        return x;
    }
    for (label, action) in [(" ‹‹ ", Action::Previous), (" ›› ", Action::Next)] {
        if x + 4 > row.right() {
            break;
        }
        ui.button(Rect { x, width: 4, ..row }, label, action);
        x += 4;
    }
    x
}
