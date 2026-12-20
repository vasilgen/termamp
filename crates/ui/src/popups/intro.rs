//! The introduction, on the first start: what termamp is, and the few keys to begin
//! with. Closing it is remembered (see [`State::close_popup`]).

use ratatui::crossterm::event::KeyCode;
use ratatui::style::Stylize;
use ratatui::text::Line;

use super::text_popup;
use crate::action::Action;
use crate::shared::Ui;
#[cfg(doc)]
use crate::state::State;

/// Any key closes it; `?` goes on to the help.
pub fn action_for(code: KeyCode) -> Action {
    if code == KeyCode::Char('?') { Action::OpenHelp } else { Action::ClosePopup }
}

pub fn view(ui: &mut Ui) {
    let t = ui.t;
    // `Keys` in backticks are in the accent colour.
    let marked = |text: &str| {
        let parts = text.split('`').enumerate();
        Line::from(
            parts
                .map(
                    |(i, part)| if i % 2 == 1 { part.to_string().fg(t.accent).bold() } else { part.to_string().into() },
                )
                .collect::<Vec<_>>(),
        )
    };
    let step = |what: &str, how: &str| {
        let mut line = marked(how);
        line.spans.insert(0, format!("{what:<8}").bold());
        line
    };
    let lines = vec![
        Line::default(),
        Line::from("Radio stations from all over the world, free, in your terminal.".fg(t.dim)),
        Line::default(),
        step("Find", "browse the Library with `↑↓` and `→`, or press `/` to search"),
        step("Play", "`⏎`, or click a station twice"),
        step("Keep", "`f` adds it to the playlist, at the top"),
        step("Switch", "`n` and `p` go through the playlist, like a radio's buttons"),
        step("Listen", "`space` pauses, `+` and `-` change the volume"),
        Line::default(),
        marked("The mouse works too: what lights up can be clicked."),
        marked("`?` shows every key, any time."),
        Line::default(),
    ];
    text_popup(ui, "Welcome to termamp", lines, &[("⏎", "start listening"), ("?", "all the keys")]);
}
