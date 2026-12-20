//! ffmpeg's popup: a station needs ffmpeg, which is downloading, or couldn't be got.
//! The station plays as soon as ffmpeg is ready.

use ratatui::crossterm::event::KeyCode;
use ratatui::style::Stylize;
use ratatui::text::Line;
use termamp_core::index::StationRef;

use super::{Popup, text_popup};
use crate::action::Action;
use crate::player::state::Ffmpeg;
use crate::shared::Ui;
use crate::state::{Command, State};

/// The box that says a station needs ffmpeg. It plays when ffmpeg is ready.
pub struct FfmpegPopup {
    pub station: StationRef,
    /// Why ffmpeg is needed, e.g. "HLS".
    pub format: String,
}

/// esc, ⏎ or q close it; r tries the download again.
pub fn action_for(code: KeyCode) -> Option<Action> {
    match code {
        KeyCode::Esc | KeyCode::Enter | KeyCode::Char('q') => Some(Action::ClosePopup),
        KeyCode::Char('r') => Some(Action::RetryFfmpeg),
        _ => None,
    }
}

impl State {
    /// News about ffmpeg: how the download is going, or that it's ready, or failed. When
    /// it's ready, what was waiting for it plays, or the muffled station plays again,
    /// properly.
    pub fn on_ffmpeg(&mut self, status: Ffmpeg) -> Vec<Command> {
        let was_ready = self.player.ffmpeg == Ffmpeg::Ready;
        self.player.ffmpeg = status;
        let ready = self.player.ffmpeg == Ffmpeg::Ready;
        if ready == was_ready {
            return Vec::new();
        }
        if self.lists.best_streams {
            self.refresh(); // the best stream can be one that needs ffmpeg now, or not
        }
        if !ready {
            return Vec::new();
        }
        if matches!(self.popup, Some(Popup::Ffmpeg(_))) {
            let Some(Popup::Ffmpeg(popup)) = self.popup.take() else { unreachable!() };
            return self.play(popup.station);
        }
        if self.player.now.as_ref().is_some_and(|now| now.muffled && now.playback.is_active()) {
            return self.play_again();
        }
        Vec::new()
    }
}

pub fn view(ui: &mut Ui, popup: &FfmpegPopup, ffmpeg: &Ffmpeg) {
    let t = ui.t;
    let mut lines = vec![
        Line::from(vec![
            popup.station.display_name().to_string().bold(),
            format!(" streams {}, which needs ffmpeg.", popup.format).into(),
        ]),
        Line::from("ffmpeg is a free audio tool. With it, every station plays.".fg(t.dim)),
        Line::default(),
    ];
    let mut keys = Vec::new();
    match ffmpeg {
        Ffmpeg::Downloading(percent) => {
            lines.push(Line::from(format!("Downloading it: {percent}%. The station plays as soon as it's ready.")));
        }
        Ffmpeg::Missing(why) if termamp_audio::download::available() => {
            lines.push(Line::from(format!("Couldn't download it: {why}").fg(t.warn)));
            keys.push(("r", "try again"));
        }
        Ffmpeg::Missing(_) => {
            lines.push(Line::from("Install it from".fg(t.dim)));
            lines.push(Line::from(vec!["   ".into(), termamp_audio::ffmpeg::DOWNLOAD_PAGE.fg(t.accent)]));
        }
        Ffmpeg::Ready => lines.push(Line::from("It's ready.")),
    }
    lines.push(Line::default());
    keys.push(("esc", "close"));
    text_popup(ui, "ffmpeg needed", lines, &keys);
}
