use ratatui::crossterm::event::KeyCode;
use ratatui_image::picker::Picker;
use termamp_audio::Event;

use super::*;
use crate::action::Action;
use crate::pixels::Pixels;
use crate::state::tests::{key, on_top_stations};
use crate::view::tests::{browsing, click, find, playing, render, screen, text_of};

const SIZE: (u16, u16) = (132, 44);

/// The screen `millis` after `start`, as the tick and drawing leave it.
fn at(state: &mut State, start: Instant, millis: u64) -> Buffer {
    state.on_tick(start + Duration::from_millis(millis));
    render(state, SIZE.0, SIZE.1)
}

/// Browsing, drawn once, and what's on screen seen by a tick.
fn ready() -> (State, Instant) {
    let mut state = browsing();
    let start = Instant::now();
    state.places.home = None;
    at(&mut state, start, 0);
    at(&mut state, start, 0);
    (state, start)
}

fn press(state: &mut State, code: KeyCode) -> Vec<Command> {
    state.on_key(key(code), Instant::now())
}

#[test]
fn popups_are_just_there() {
    let (mut state, start) = ready();
    press(&mut state, KeyCode::Char('f'));
    for code in ['?', 'c'] {
        press(&mut state, KeyCode::Char(code));
        let first = at(&mut state, start, 0);
        assert!(!state.effects.is_running());
        assert_eq!(first, at(&mut state, start, 500), "all of it, at once");
        press(&mut state, KeyCode::Esc);
    }
}

#[test]
fn the_columns_slide_as_one_strip() {
    let (mut state, start) = ready();
    on_top_stations(&mut state);
    state.select(0, 0); // Genres
    state.lists.focus = 0;
    at(&mut state, start, 0);
    let x = |buffer: &Buffer| find(&text_of(buffer), "Genres ·").0;
    let before = x(&at(&mut state, start, 10));
    press(&mut state, KeyCode::Right);
    press(&mut state, KeyCode::Down);
    let first = x(&at(&mut state, start, 20));
    assert!(first.abs_diff(before) <= 1, "Genres starts where it was: {before} then {first}");
    let (middle, end) = (x(&at(&mut state, start, 120)), x(&at(&mut state, start, 400)));
    assert!(before > middle && middle > end, "to the left: {before}, {middle}, {end}");
    // Back: from the left.
    press(&mut state, KeyCode::Left);
    let back = x(&at(&mut state, start, 410));
    assert!(back.abs_diff(end) <= 1 && x(&at(&mut state, start, 700)) == before, "and back: {back}");
    // A window of another size doesn't slide.
    render(&mut state, 100, 44);
    state.on_tick(start + Duration::from_millis(710));
    assert!(state.effects.progress(Effect::Columns).is_none());
}

#[test]
fn a_new_song_types_itself_in() {
    let (mut state, start) = ready();
    playing(&mut state);
    at(&mut state, start, 0);
    let part = text_of(&at(&mut state, start, 200));
    assert!(part.contains("♪ Clini") && !part.contains("♪ Clinic - Energies  ♡"), "{part}");
    assert!(part.contains("MP3 · "), "the format stays on the right");
    assert!(text_of(&at(&mut state, start, 500)).contains("♪ Clinic - Energies  ♡"));
    // Buffering and back: the same song, all there at once.
    state.on_engine(Event::Buffering(true));
    at(&mut state, start, 510);
    state.on_engine(Event::Buffering(false));
    assert!(text_of(&at(&mut state, start, 520)).contains("♪ Clinic - Energies  ♡"));
    state.on_engine(Event::Title("Neu! - Hallogallo".into()));
    assert!(!text_of(&at(&mut state, start, 530)).contains("Hallogallo  ♡"), "another types in");
}

#[test]
fn another_station_comes_in_through_static() {
    let (mut state, start) = ready();
    playing(&mut state);
    let (thick, thin, clear) = (at(&mut state, start, 0), at(&mut state, start, 300), at(&mut state, start, 450));
    let (title, star) = (state.hits.title, state.look.theme.star);
    let noisy = |buffer: &Buffer| title.positions().filter(|&at| buffer[at] != clear[at]).collect::<Vec<_>>();
    assert!(noisy(&thick).len() > noisy(&thin).len() && !noisy(&thin).is_empty(), "it clears");
    // On the letters only: not in the space around them, nor on the star.
    assert!(noisy(&thick).iter().all(|&at| clear[at].symbol() != " " && clear[at].fg != star));
    // Paused, and on again: the same station, no static.
    press(&mut state, KeyCode::Char(' '));
    press(&mut state, KeyCode::Char(' '));
    assert!(noisy(&at(&mut state, start, 460)).is_empty());
}

#[test]
fn the_name_in_pixels_has_static_too() {
    let (mut state, start) = ready();
    state.pixels = Some(Pixels::Terminal(Picker::halfblocks()));
    playing(&mut state);
    at(&mut state, start, 0); // the name's rows are noted
    let step = |state: &State| state.hits.title_shown.as_ref().map(|shows| shows.static_step);
    at(&mut state, start, 100);
    assert_eq!(step(&state), Some(Some(2)));
    at(&mut state, start, 450);
    assert_eq!(step(&state), Some(None), "painted again, clear");
}

#[test]
fn the_app_opens_and_a_key_skips_it() {
    let mut state = browsing();
    state.pixels = Some(Pixels::Terminal(Picker::halfblocks()));
    state.boot();
    let start = Instant::now();
    let lines = text_of(&at(&mut state, start, 600));
    assert!(lines.contains("speakers   ok") && lines.contains("directory  4 stations"), "{lines}");
    assert!(!lines.contains("Library"), "only that");
    let opening = text_of(&at(&mut state, start, 850));
    assert!(!opening.contains("speakers") && opening.lines().next() == Some(""), "from the middle: {opening}");
    assert!(state.hits.sphere.is_none() && !state.pictures(), "no pictures while it opens");
    assert!(text_of(&at(&mut state, start, 1100)).contains("Library"));

    // A key or a click skips it, and does nothing else; ctrl-c and q still quit.
    state.boot();
    assert!(press(&mut state, KeyCode::Char('?')).is_empty() && state.popup.is_none());
    assert!(screen(&mut state, SIZE.0, SIZE.1).contains("Library"));
    state.boot();
    assert!(click(&mut state, (20, 5), Instant::now()).is_empty());
    assert!(state.pictures());
    state.boot();
    assert_eq!(press(&mut state, KeyCode::Char('q')), [Command::Stop]);
}

#[test]
fn quitting_collapses_the_screen_first() {
    let (mut state, _) = ready();
    assert_eq!(state.update(Action::Quit), [Command::Stop], "silence at once");
    let start = Instant::now();
    let squashed = text_of(&at(&mut state, start, 200));
    assert!(squashed.lines().next() == Some("") && squashed.lines().last() == Some(""), "{squashed}");
    let line = text_of(&at(&mut state, start, 300));
    assert!(line.lines().filter(|row| !row.is_empty()).all(|row| row.trim().chars().all(|c| c == '━')), "{line}");
    assert_eq!(state.on_tick(start + Duration::from_millis(400)), [Command::Quit]);

    // Any key meanwhile, or motion off: at once.
    let (mut state, _) = ready();
    press(&mut state, KeyCode::Char('q'));
    assert_eq!(press(&mut state, KeyCode::Char('x')), [Command::Quit]);
    let (mut state, _) = ready();
    state.look.still = true;
    assert_eq!(press(&mut state, KeyCode::Char('q')), [Command::Quit]);
}

#[test]
fn nothing_moves_with_motion_off() {
    let (mut state, start) = ready();
    state.look.still = true;
    state.boot();
    assert!(!state.effects.is_running());
    playing(&mut state);
    let text = text_of(&at(&mut state, start, 10));
    assert!(text.contains("♪ Clinic - Energies  ♡") && !text.contains('░'), "{text}");
    assert!(!state.effects.is_running());
    // Turned off while something moves, it stops.
    state.look.still = false;
    state.on_engine(Event::Title("Neu! - Hallogallo".into()));
    at(&mut state, start, 40);
    assert!(state.effects.is_running());
    state.look.still = true;
    at(&mut state, start, 50);
    assert!(!state.effects.is_running());
}
