use std::time::Instant;

use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::buffer::Buffer;
use ratatui::crossterm::event::{KeyCode, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use ratatui::style::Modifier;
use termamp_app::jobs::{Done, Job, Service};
use termamp_audio::Event;
use termamp_core::genres::Genres;
use termamp_core::index::Index;
use termamp_core::station::Station;
use termamp_core::weather::Place;

use super::*;
use crate::action::Action;
use crate::globe::view::MAP_ROWS_MIN;
use crate::lists::browse::Section;
use crate::lists::view::format_cell;
use crate::pixels::{FIRST_MARK, Pixels};
use crate::player::view::{EQ_ROWS, Part, VOLUME_LABEL, big_letters, player_rows, song_spans};
use crate::player::{bigtext, equalizer};
use crate::popups::Popup;
use crate::popups::intro::Step;
use crate::settings::Settings;
use crate::shared::{MARQUEE_GAP, MARQUEE_PAUSE, MARQUEE_SPEED, marquee};
use crate::state::Command;
use crate::state::tests::{key, loaded, names, place, play_command, sample_index, station};
use crate::theme::{Depth, Palette};

/// Longer than a double-click.
const DOUBLE_CLICK_GAP: Duration = Duration::from_secs(1);

/// The screen, as the app draws it: after a tick has moved the globe.
pub fn render(state: &mut State, width: u16, height: u16) -> Buffer {
    // What the clock's tick does for the screen: the globe, the name in pixels.
    state.move_globe(Instant::now());
    state.paint_title();
    let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
    terminal.draw(|frame| draw(frame, state)).unwrap();
    terminal.backend().buffer().clone()
}

pub fn text_of(buffer: &Buffer) -> String {
    let area = buffer.area;
    (0..area.height)
        .map(|y| (0..area.width).map(|x| buffer[(x, y)].symbol()).collect::<String>().trim_end().to_string())
        .collect::<Vec<_>>()
        .join("\n")
}

pub fn screen(state: &mut State, width: u16, height: u16) -> String {
    text_of(&render(state, width, height))
}

/// Where `text` is on screen (column, row).
pub fn find(text: &str, needle: &str) -> (u16, u16) {
    for (y, line) in text.lines().enumerate() {
        if let Some(byte) = line.find(needle) {
            return (line[..byte].chars().count() as u16, y as u16);
        }
    }
    panic!("{needle:?} not on screen:\n{text}");
}

pub fn click(state: &mut State, (x, y): (u16, u16), now: Instant) -> Vec<Command> {
    let event =
        MouseEvent { kind: MouseEventKind::Down(MouseButton::Left), column: x, row: y, modifiers: KeyModifiers::NONE };
    state.on_mouse(event, now)
}

pub fn browsing() -> State {
    let mut state = loaded();
    state.player.ffmpeg = Ffmpeg::Missing("not installed".into());
    state.on_index(sample_index());
    state
}

/// Boxes in the page's colour, so the app has no frame and the boxes reach its edges:
/// the tests that measure the layout were written for that.
fn framed_everywhere(mut state: State) -> State {
    let mut phosphor = Palette::builtin().into_iter().find(|p| p.name == "Phosphor").unwrap();
    phosphor.panel = None;
    state.look.theme = Theme::new(&phosphor, Depth::TrueColor);
    state
}

pub fn playing(state: &mut State) {
    let now = Instant::now();
    state.on_key(key(KeyCode::Enter), now);
    state.on_engine(Event::Playing {
        decoder: termamp_audio::engine::DecoderKind::Native,
        format: "MP3 · 44.1 kHz · stereo".into(),
    });
    state.on_engine(Event::Title("Clinic - Energies".into()));
}

#[test]
fn draws_the_main_screen() {
    let mut state = framed_everywhere(browsing());
    let now = Instant::now();
    state.on_key(key(KeyCode::Char('f')), now);
    state.on_key(key(KeyCode::Down), now);
    playing(&mut state);
    render(&mut state, 110, 44); // learns how many bars fit
    let bars = state.player.eq_bars;
    state.player.meter.feed(Some(&vec![0.2; bars]), 0.03);
    state.player.now.as_mut().unwrap().started = Instant::now().checked_sub(Duration::from_secs(111));
    state.message = None;
    let text = screen(&mut state, 110, 44); // narrow: the player across the window
    println!("{text}");
    let header = text.lines().next().unwrap();
    assert!(
        header.starts_with("   ◉ 01:51  ") && header.ends_with(" ffmpeg ✗ · 00:00"),
        "how long it has played on the left; the clock, and a warning, on the right: {header}"
    );
    assert_eq!(find(&text, "termamp"), ((110 - 7) / 2, 0), "the name in the middle: {header}");
    let letters = bigtext::render("Kamakura Wave", 200, 1).unwrap();
    let (x, y) = find(&text, letters[1].trim_end());
    let before: String = text.lines().nth(usize::from(y)).unwrap().chars().take(usize::from(x)).collect();
    assert_eq!(before.trim_matches(['│', '┃', ' ']), "", "nothing before the big letters: {before}");
    let tags = text.lines().nth(usize::from(y) + 2).unwrap().split("││").next().unwrap().trim_matches(['│', '┃', ' ']);
    assert!(text.contains(&format!("{} ☆", letters[0])), "a small star at the name's top right: {text}");
    assert!(tags.starts_with("ambient") && !tags.contains('☆'), "the name in big letters, its tags under it: {tags}");
    assert!(
        text.lines().any(|line| line.contains("♪ Clinic - Energies  ♡") && line.trim_end().ends_with("MP3 · 70 kbps")),
        "the song, ♡ to like it; the format on the right"
    );
    let controls = text.lines().find(|line| line.contains("‹‹")).unwrap();
    assert!(controls.contains("│    ▐ ❚❚ Pause ▌  ‹‹  ››  "), "the buttons on the left: {controls}");
    assert!(
        controls.trim_end().ends_with("vol ━━━━━━━━━━━━────────  60%"),
        "the volume on the right, a line that fills up"
    );
    assert!(bars > 60 && text.contains(&"▆".repeat(bars)), "the thin equalizer, across the player");
    assert!(text.contains("★ Berlin Jazz"), "favorites are starred");
    assert!(text.contains("│▌ ☆ ▶ Kamakura"), "the selection bar, then some room");
    let header = text.lines().next().unwrap();
    assert!(header.contains("4 stations · ffmpeg"), "the station count and ffmpeg in the header: {header}");
    let search = text.lines().find(|line| line.contains("/ search")).unwrap();
    assert!(search.starts_with("│  / search stations   #tag for tags"), "the search in a box: {search}");

    let narrow = screen(&mut state, 60, 24);
    println!("{narrow}");
    let controls = narrow.lines().find(|line| line.contains("‹‹")).unwrap();
    assert!(controls.contains("vol ━━━━━") && narrow.starts_with("   ◉ 01:51"), "a shorter bar: {narrow}");
    assert!(narrow.contains("♪ Clinic - Energies"));
}

#[test]
fn a_station_starting_moves_nothing_under_the_name() {
    // The rows from the equalizer down, in every height: the same before anything plays
    // and once a station does, whether its name is in big letters or not.
    let below = |state: &State, budget: u16| {
        let rows = player_rows(&state.player, false, budget);
        let eq = rows.iter().position(|part| *part == Part::Eq).unwrap_or(rows.len());
        (rows.len(), rows[eq..].to_vec())
    };
    let mut state = browsing();
    let before: Vec<_> = (3..=30).map(|budget| below(&state, budget)).collect();
    playing(&mut state);
    let name = |state: &State| state.player.station().unwrap().display_name().to_string();
    let big = big_letters(&name(&state), 66, 3).is_some();
    let after: Vec<_> = (3..=30).map(|budget| below(&state, budget)).collect();
    assert!(big);
    assert_eq!(before, after);
    let now = state.player.now.as_mut().unwrap();
    let renamed = Station { name: "Радио Тангра".into(), ..(*now.station).clone() };
    now.station = renamed.into(); // a name the font hasn't: plain letters
    assert!(big_letters(&name(&state), 66, 3).is_none());
    assert_eq!(before, (3..=30).map(|budget| below(&state, budget)).collect::<Vec<_>>());
}

#[test]
fn shows_how_long_it_has_played() {
    assert_eq!(elapsed_label(Duration::from_secs(111)), "01:51");
    assert_eq!(elapsed_label(Duration::from_secs(3753)), "1:02:33");
    let mut state = browsing();
    playing(&mut state);
    state.player.now.as_mut().unwrap().started = Instant::now().checked_sub(Duration::from_secs(111));
    state.on_key(key(KeyCode::Char(' ')), Instant::now()); // pause
    let later = Instant::now() + Duration::from_secs(60);
    assert_eq!(
        state.player.now.as_ref().unwrap().elapsed(later).map(|time| time.as_secs()),
        Some(111),
        "the clock stops"
    );
    let text = screen(&mut state, 130, 30);
    assert!(text.starts_with("╭─ ◉ 01:51 ─"), "in the header, after the dot: {text}");
    state.on_key(key(KeyCode::Char(' ')), Instant::now()); // play: live again, from now
    assert_eq!(state.player.now.as_ref().unwrap().elapsed(later), None, "starts again with the sound");
}

#[test]
fn the_dot_pulses_while_the_radio_plays() {
    let mut state = browsing();
    let dot = |state: &mut State| render(state, 132, 40)[(3, 0)].fg;
    assert_eq!(dot(&mut state), state.look.theme.accent, "steady before anything plays");
    playing(&mut state);
    state.player.now.as_mut().unwrap().started = Some(Instant::now());
    assert_eq!(dot(&mut state), state.look.theme.accent, "bright as the sound starts");
    state.player.now.as_mut().unwrap().started = Instant::now().checked_sub(Duration::from_secs_f32(PULSE / 2.0));
    assert_eq!(dot(&mut state), state.look.theme.accent_toward_page(PULSE_DEPTH), "faded half a breath later");
    state.player.now.as_mut().unwrap().started = Instant::now().checked_sub(Duration::from_secs_f32(PULSE));
    assert_eq!(dot(&mut state), state.look.theme.accent, "bright again");
    state.on_key(key(KeyCode::Char(' ')), Instant::now()); // pause
    assert_eq!(dot(&mut state), state.look.theme.accent, "steady while paused");
}

#[test]
fn motion_off_stops_what_moves() {
    use termamp_app::places::weather_key;
    use termamp_core::weather::{Place, Weather};

    use crate::globe::{Turn, View};

    let mut state = browsing();
    let now = Instant::now();
    // x turns motion off, says so, and it's kept; the help shows it.
    assert_eq!(state.on_key(key(KeyCode::Char('x')), now), vec![Command::SaveSettings]);
    assert!(state.look.still && state.settings().still);
    assert!(state.message.as_ref().is_some_and(|(text, _)| text.starts_with("Motion off")));
    state.popup = Some(Popup::Help);
    assert!(screen(&mut state, 132, 44).contains("motion: off"));
    state.popup = None;

    // The dot in the header stays lit while the radio plays.
    playing(&mut state);
    state.player.now.as_mut().unwrap().started = Instant::now().checked_sub(Duration::from_secs_f32(PULSE / 2.0));
    assert_eq!(render(&mut state, 132, 40)[(3, 0)].fg, state.look.theme.accent);

    // A long song title is cut with "…", and stays put.
    let long = "Artist – A very long song title, which goes on and on and on, far past the end of the row";
    state.on_engine(Event::Title(long.into()));
    let song = |state: &mut State| screen(state, 132, 40).lines().find(|line| line.contains('♪')).unwrap().to_string();
    let first = song(&mut state);
    assert!(first.contains("Artist – A very long") && first.contains('…'), "{first}");
    state.player.now.as_mut().unwrap().title_since = Instant::now().checked_sub(Duration::from_secs(10)).unwrap();
    assert_eq!(song(&mut state), first);

    // The globe jumps to a station instead of turning, even if it was turning.
    render(&mut state, 132, 44);
    assert!(!state.hits.map.is_empty(), "the globe is on screen");
    let away = View { longitude: -100.0, latitude: 0.0 };
    state.globe.turn = Some(Turn::facing(away, now));
    state.look.still = false;
    state.move_globe(now);
    assert!(state.globe.turn.unwrap().is_turning(now), "with motion on, it turns");
    state.look.still = true;
    state.move_globe(now);
    let turn = state.globe.turn.unwrap();
    assert!(turn.target() != away && !turn.is_turning(now), "with motion off, it's there");

    // The weather's picture rests from the start, so nothing is drawn again for it.
    let mut state = browsing();
    state.look.still = true;
    let tokyo = (35.7, 139.7);
    state.places.home = Some(Place {
        name: "Tokyo".into(),
        country: "Japan".into(),
        country_code: "JP".into(),
        latitude: tokyo.0,
        longitude: tokyo.1,
    });
    let rain = Weather { temperature: 11.0, code: 61, utc_offset: 9 * 3600 };
    state.places.on_weather(weather_key(tokyo.0, tokyo.1), Ok(rain), now);
    render(&mut state, 132, 44); // the globe goes on screen
    render(&mut state, 132, 44);
    let shown = state.globe.weather.as_ref().expect("the weather");
    assert!(shown.since.elapsed() >= Duration::from_secs(60), "at rest");
    assert!(!state.is_animating());
}

#[test]
fn scrolls_long_titles() {
    let title = "Artist – A very long song title";
    assert_eq!(marquee(title, 40, Duration::ZERO).0, title, "fits: stays put");
    assert_eq!(marquee(title, 10, Duration::ZERO), ("Artist – A".to_string(), 0), "starts at the start");
    let moved = marquee(title, 10, MARQUEE_PAUSE + Duration::from_millis(1400));
    assert_eq!(moved, ("– A very l".to_string(), 7), "moved 7 along");
    let round = Duration::from_secs_f64((title.chars().count() + MARQUEE_GAP.len()) as f64 / MARQUEE_SPEED);
    assert_eq!(marquee(title, 10, MARQUEE_PAUSE + round).0, "Artist – A", "and round again");

    // The artist in the accent colour, the dash dim, the song in the text colour; all
    // bold but the dash. Scrolled, each part keeps its colour.
    let t = Theme::default();
    let parts = |spans: Vec<Span>| -> Vec<(String, Style)> {
        spans.into_iter().map(|span| (span.content.to_string(), span.style)).collect()
    };
    let (artist, dash, song) =
        (Style::new().fg(t.accent).bold(), Style::new().fg(t.dim), Style::new().fg(t.text).bold());
    assert_eq!(
        parts(song_spans(title, "Artist – A", 0, &t)),
        [("Artist".into(), artist), (" – ".into(), dash), ("A".into(), song)]
    );
    assert_eq!(parts(song_spans(title, &moved.0, moved.1, &t)), [("– ".into(), dash), ("A very l".into(), song)]);
    assert_eq!(parts(song_spans("Just a name", "Just a name", 0, &t)), [("Just a name".into(), artist)], "no dash");
}

#[test]
fn introduces_the_app_after_an_update_over_a_faded_screen() {
    let mut state = browsing();
    let now = Instant::now();
    state.toggle_favorite(std::sync::Arc::new(station("Mine")));
    state.apply_settings(&Settings::default(), Palette::builtin(), Depth::TrueColor);
    assert!(matches!(state.popup, Some(Popup::Intro(_))) && state.settings().intro.is_none(), "not seen yet");
    let buffer = render(&mut state, 132, 40);
    let text = text_of(&buffer);
    println!("{text}");
    assert!(!text.contains("What do you like?") && !text.contains("of 3"), "there's a playlist: only how it works");
    assert!(text.contains("Welcome to termamp") && text.contains("Find    browse the Library with ↑↓ and →"));
    assert!(text.contains("Remove  f again, or click its ★; u brings it back"));
    assert!(text.contains("⏎ start listening"), "the keys, on its last row");
    // Behind it, everything faded towards the background.
    let (faded, theme) = (state.look.theme.faded(), state.look.theme.clone());
    let name = find(&text, "termamp");
    assert!(faded.accent != theme.accent && buffer[name].fg == faded.accent, "the header's name, faded");
    // A narrow window wraps it, keys and all.
    assert!(screen(&mut state, 50, 30).contains("start listening"));

    // Any key closes it, for good; `?` goes on to the help, still over a faded screen.
    assert_eq!(state.on_key(key(KeyCode::Char('?')), now), vec![Command::SaveSettings]);
    assert!(matches!(state.popup, Some(Popup::Help)) && state.settings().intro == Some(state.build.clone()));
    // A newer build shows it again, once. An older one doesn't: the terminal app and the
    // desktop app share these settings, and are seldom built at the same moment.
    state.build = "2".into();
    let seen = Settings { intro: Some("1".into()), ..Settings::default() };
    state.apply_settings(&seen, Palette::builtin(), Depth::TrueColor);
    assert!(matches!(state.popup, Some(Popup::Intro(_))));
    let newer = Settings { intro: Some("3".into()), ..Settings::default() };
    state.apply_settings(&newer, Palette::builtin(), Depth::TrueColor);
    assert!(state.popup.is_none() && state.settings().intro == newer.intro, "and the newer one stays the last seen");
    state.build = "2".into();
    state.popup = Some(Popup::Help);
    assert_eq!(render(&mut state, 132, 40)[name].fg, faded.accent);
    state.popup = None;
    assert_eq!(render(&mut state, 132, 40)[name].fg, theme.accent, "no popup: the theme's own colours");
    // A click anywhere closes it too, and ⏎, without playing anything: not a first start.
    for close in [KeyCode::Null, KeyCode::Enter] {
        state.apply_settings(&seen, Palette::builtin(), Depth::TrueColor);
        render(&mut state, 132, 40);
        let commands =
            if close == KeyCode::Null { click(&mut state, (0, 39), now) } else { state.on_key(key(close), now) };
        assert_eq!(commands, vec![Command::SaveSettings]);
        assert!(state.popup.is_none());
    }
}

/// The app on its first start: the introduction is open, and nothing is downloaded yet.
fn first_start() -> State {
    let mut state = State::new(0.6, true, Vec::new(), Vec::new());
    state.apply_settings(&Settings::default(), Palette::builtin(), Depth::TrueColor);
    state.start();
    state
}

/// Your city was looked up, and it's Tokyo.
fn located() -> Done {
    let (name, country, country_code) = ("Tokyo".into(), "Japan".into(), "JP".into());
    Done::Located(Ok(Some(Place { name, country, country_code, latitude: 35.7, longitude: 139.7 })))
}

#[test]
fn a_new_user_says_what_they_like_and_gets_stations() {
    let now = Instant::now();
    let mut state = first_start();
    let first = screen(&mut state, 100, 30);
    println!("{first}");
    assert!(first.contains("Welcome to termamp · 1 of 4") && first.contains("What do you like?"));

    // Keys and clicks tick; a click beside the rows does nothing.
    for code in [KeyCode::Up, KeyCode::Down, KeyCode::Down, KeyCode::Right] {
        state.on_key(key(code), now);
    }
    state.on_key(key(KeyCode::Char(' ')), now); // Jazz
    let ticked = screen(&mut state, 100, 30);
    assert!(ticked.contains("✓ Jazz") && ticked.contains("· Pop"), "{ticked}");
    let pop = find(&ticked, "Pop");
    click(&mut state, pop, now);
    assert!(screen(&mut state, 100, 30).contains("✓ Pop"));
    click(&mut state, pop, now);
    click(&mut state, (0, 0), now);
    assert!(screen(&mut state, 100, 30).contains("· Pop"));

    // Local radio: near your city is one ⏎ away.
    state.on_done(located());
    state.on_key(key(KeyCode::Enter), now);
    let second = screen(&mut state, 100, 30);
    println!("{second}");
    assert!(second.contains("2 of 4") && second.contains("Local radio too?"));
    assert!(second.contains("▌ Near Tokyo, Japan") && second.contains("No local radio, thanks"));
    assert_eq!(find(&first, "⏎ next").1, find(&second, "⏎ choose").1, "the popup keeps its size");
    state.on_key(key(KeyCode::Enter), now);

    // On a first start the station list is still downloading: the next step waits for it.
    state.on_index_progress(23_000);
    let waiting = screen(&mut state, 100, 30);
    assert!(waiting.contains("Getting the station list: 23,000 so far.") && !waiting.contains("add them"));
    assert!(state.on_key(key(KeyCode::Enter), now).is_empty());
    state.on_index(sample_index());
    let third = screen(&mut state, 100, 30);
    println!("{third}");
    assert!(third.contains("3 of 4") && third.contains("✓ Berlin Jazz  DE · Jazz"), "what you like first");
    assert!(third.contains("✓ Kamakura Wave") && third.contains("✓ Tokyo Jazz") && !third.contains("Paris Pop"));

    // Back, and without local radio.
    state.on_key(key(KeyCode::Left), now);
    state.on_key(key(KeyCode::Esc), now);
    let jazz = screen(&mut state, 100, 30);
    assert!(jazz.contains("3 of 4") && jazz.contains("✓ Tokyo Jazz") && !jazz.contains("Kamakura Wave"), "{jazz}");
    state.on_key(key(KeyCode::Left), now);
    let answers = screen(&mut state, 100, 30);
    click(&mut state, find(&answers, "Anywhere in the country"), now);
    assert!(screen(&mut state, 100, 30).contains("✓ Kamakura Wave"));

    // Without the first one, they go to the playlist, saved once; ⏎ plays the first.
    state.on_key(key(KeyCode::Char(' ')), now);
    assert_eq!(state.on_key(key(KeyCode::Enter), now), vec![Command::SaveFavorites]);
    let mine: Vec<&str> = state.library.favorites.iter().map(|station| station.name.as_str()).collect();
    assert_eq!(mine, ["Kamakura Wave", "Tokyo Jazz"]);
    let last = screen(&mut state, 100, 30);
    println!("{last}");
    assert!(last.contains("4 of 4") && last.contains("Your playlist is ready, at the top."));
    let commands = state.on_key(key(KeyCode::Enter), now);
    assert_eq!(play_command(&commands), Some("Kamakura Wave"));
    assert!(commands.contains(&Command::SaveSettings) && state.popup.is_none());
    assert_eq!(state.pane(), Pane::Box(MINE), "the playlist has the keys");
}

#[test]
fn a_new_user_chooses_where_local_radio_is_from() {
    let now = Instant::now();
    let mut state = first_start();
    let press = |state: &mut State, codes: &[KeyCode]| -> String {
        codes.iter().for_each(|&code| _ = state.on_key(key(code), now));
        screen(state, 100, 30)
    };
    // Your city isn't known (no network, or a time zone without one): only the country.
    let unknown = press(&mut state, &[KeyCode::Enter]);
    assert!(unknown.contains("▌ Choose your country…") && !unknown.contains("Near"), "{unknown}");
    // It's found late: the cursor stays on its answer.
    assert!(press(&mut state, &[KeyCode::Down]).contains("▌ No local radio, thanks"));
    state.on_done(Done::Located(Err("offline".into())));
    assert!(screen(&mut state, 100, 30).contains("▌ No local radio, thanks"));
    state.on_done(located());
    let known = screen(&mut state, 100, 30);
    assert!(known.contains("▌ No local radio, thanks") && known.contains("Near Tokyo, Japan"), "{known}");

    // Another country: the list of them comes with the stations. Letters look for one,
    // those that are keys elsewhere too.
    let waiting = press(&mut state, &[KeyCode::Up, KeyCode::Enter]);
    assert!(waiting.contains("Which country?") && waiting.contains("Getting the station list"), "{waiting}");
    assert!(press(&mut state, &[KeyCode::Enter]).contains("Which country?"), "none to choose yet");
    state.on_index(sample_index());
    let all = screen(&mut state, 100, 30);
    println!("{all}");
    assert!(all.contains("▌ France") && all.contains("Germany") && all.contains("Japan"));
    let typed = press(&mut state, &['k', 'q'].map(KeyCode::Char));
    assert!(typed.contains("Which country?  kq") && typed.contains("No country is called that."), "{typed}");
    let japan = press(&mut state, &[KeyCode::Backspace, KeyCode::Backspace, KeyCode::Char('j')]);
    assert!(japan.contains("▌ Japan") && !japan.contains("Germany"));
    assert!(press(&mut state, &[KeyCode::Esc]).contains("Local radio too?"), "back, not out");
    press(&mut state, &[KeyCode::Down, KeyCode::Down, KeyCode::Enter]);
    let germany = press(&mut state, &[KeyCode::Down, KeyCode::Enter]);
    assert!(germany.contains("3 of 4") && germany.contains("✓ Berlin Jazz") && !germany.contains("Tokyo Jazz"));
}

#[test]
fn starting_over_resets_the_settings_and_keeps_your_stations() {
    let now = Instant::now();
    let mut state = first_start();
    state.on_key(key(KeyCode::Esc), now);
    state.on_key(key(KeyCode::Enter), now);
    state.on_index(sample_index());
    let jazz = state.index.as_ref().unwrap().recommend(&["Jazz"], None, None, 1).remove(0).station;
    state.toggle_favorite(jazz.clone());
    let first = state.settings();
    for code in ['t', 'e', 'm', 'w', 'x', 'b', '+'] {
        state.on_key(key(KeyCode::Char(code)), now);
    }
    let volume = state.settings().volume;
    assert!(volume != first.volume && state.settings().theme != first.theme);

    // Only in the help. There, by key or by click: the settings go back, and are saved.
    assert!(state.on_key(key(KeyCode::Char('0')), now).is_empty() && state.popup.is_none());
    state.on_key(key(KeyCode::Char('?')), now);
    let help = screen(&mut state, 100, 40);
    let commands = click(&mut state, find(&help, "reset and start over"), now);
    assert_eq!(commands, vec![Command::SaveSettings]);
    let reset = Settings { volume, intro: None, ..first.clone() };
    assert_eq!(state.settings(), reset, "all but the volume, and the introduction isn't seen");
    let text = screen(&mut state, 100, 30);
    println!("{text}");
    assert!(text.contains("1 of 4") && text.contains("Your playlist and songs are still here."));

    // What it offers isn't in the playlist yet, so adding it takes nothing out.
    state.on_key(key(KeyCode::Enter), now);
    state.on_key(key(KeyCode::Esc), now);
    let offered = screen(&mut state, 100, 30);
    assert!(offered.contains("3 of 4") && !offered.contains(&format!("✓ {}", jazz.name)), "{offered}");
    state.on_key(key(KeyCode::Enter), now);
    assert!(state.library.favorites.len() > 1 && state.library.favorites[0].name == jazz.name);
    // Closed, it's seen: it doesn't open again at the next start.
    state.on_key(key(KeyCode::Char('x')), now);
    assert_eq!(state.settings(), Settings { volume, ..first });
}

#[test]
fn a_new_user_can_skip_and_swap() {
    let now = Instant::now();
    let new = || {
        let mut state = first_start();
        let many = (0..25).map(|i| place(&format!("Station {i:02}"), "FR", "pop", 100 - i)).collect();
        state.on_index(Index::build(many, Genres::builtin(), 0));
        state
    };
    // esc goes to how it works, then closes: nothing was added, nothing plays.
    let mut state = new();
    assert!(state.on_key(key(KeyCode::Esc), now).is_empty());
    assert!(screen(&mut state, 100, 30).contains("4 of 4"));
    assert_eq!(state.on_key(key(KeyCode::Enter), now), vec![Command::SaveSettings]);
    assert!(state.library.favorites.is_empty() && state.popup.is_none());

    // Nothing ticked, no local radio: the ten most played. Space only ticks and unticks, `s`
    // swaps the one under the cursor, and `r` the unticked ones, or all of them.
    let mut state = new();
    let offered = |state: &mut State| -> Vec<u32> {
        let text = screen(state, 100, 30);
        text.split("✓ Station ").skip(1).map(|rest| rest[..2].parse().unwrap()).collect()
    };
    let press = |state: &mut State, ch: char| -> Vec<u32> {
        state.on_key(key(KeyCode::Char(ch)), now);
        offered(state)
    };
    state.on_key(key(KeyCode::Enter), now);
    state.on_key(key(KeyCode::Esc), now);
    assert!(screen(&mut state, 100, 30).contains("s swap · r others · ← back · esc skip"), "all the keys fit");
    assert_eq!(press(&mut state, 'j'), [0, 1, 2, 3, 4, 5, 6, 7, 8, 9]);
    assert_eq!(press(&mut state, 's'), [0, 10, 2, 3, 4, 5, 6, 7, 8, 9]);
    assert_eq!(press(&mut state, ' '), [0, 2, 3, 4, 5, 6, 7, 8, 9]);
    assert_eq!(press(&mut state, ' '), [0, 10, 2, 3, 4, 5, 6, 7, 8, 9], "the same one again");
    press(&mut state, ' ');
    assert_eq!(press(&mut state, 'r'), [0, 11, 2, 3, 4, 5, 6, 7, 8, 9]);
    assert_eq!(press(&mut state, 'r'), (12..22).collect::<Vec<_>>());
    // Once there are no others, they stay.
    for last in [22, 23, 24, 24] {
        assert_eq!(press(&mut state, 's')[1], last);
    }
    press(&mut state, ' ');
    state.on_key(key(KeyCode::Enter), now);
    assert_eq!(state.library.favorites.len(), 9, "the unticked one isn't added");
}

#[test]
fn another_local_station_comes_for_a_local_one() {
    let now = Instant::now();
    let mut state = first_start();
    let jazz = (0..30).map(|i| place(&format!("Jazz {i:02}"), "FR", "jazz", 100 - i));
    let local = (0..12).map(|i| place(&format!("Japan {i:02}"), "JP", "news", 50 - i));
    state.on_index(Index::build(jazz.chain(local).collect(), Genres::builtin(), 0));
    state.on_done(located());
    let first = screen(&mut state, 100, 30);
    click(&mut state, find(&first, "Jazz"), now);
    state.on_key(key(KeyCode::Enter), now);
    state.on_key(key(KeyCode::Enter), now);
    let offered = screen(&mut state, 100, 30);
    println!("{offered}");
    assert!(offered.contains("✓ Jazz 04") && offered.contains("✓ Japan 04") && !offered.contains("Japan 05"), "half");
    // With the mouse: the row, then the key at the bottom.
    let row = find(&offered, "Japan 02");
    click(&mut state, row, now);
    let unticked = screen(&mut state, 100, 30);
    assert!(unticked.contains("· Japan 02"));
    click(&mut state, find(&unticked, "s swap"), now);
    let other = screen(&mut state, 100, 30);
    assert_eq!(find(&other, "Japan 05"), row, "in its place");
    assert!(other.contains("✓ Japan 05") && !other.contains("Japan 02"));
}

#[test]
fn the_introduction_fits_small_windows() {
    let now = Instant::now();
    let mut state = first_start();
    state.on_index(sample_index());
    // The desktop app's smallest: the genres in one column, scrolled to the cursor, and
    // the way on in sight.
    for _ in 0..15 {
        screen(&mut state, 40, 12);
        state.on_key(key(KeyCode::Down), now);
    }
    let small = screen(&mut state, 40, 12);
    println!("{small}");
    assert!(small.contains("▌ · 80s") && !small.contains("· Pop") && small.contains("⏎ next"));
    click(&mut state, find(&small, "Reggae & Ska"), now);
    let ticked = screen(&mut state, 40, 12);
    assert_eq!(find(&ticked, "✓ Reggae & Ska").1, find(&small, "Reggae & Ska").1, "it stays under the pointer");
    // Smaller still: whatever fits, and no crash.
    for (width, height) in [(1, 1), (20, 5), (40, 12), (60, 16)] {
        for step in [Step::Tastes, Step::Local, Step::Country, Step::Stations, Step::Keys] {
            if let Some(Popup::Intro(intro)) = &mut state.popup {
                intro.step = step;
            }
            render(&mut state, width, height);
        }
    }
}

#[test]
fn highlights_search_matches() {
    let mut state = browsing();
    let now = Instant::now();
    state.on_key(key(KeyCode::Char('/')), now);
    "tkjz".chars().for_each(|c| _ = state.on_key(key(KeyCode::Char(c)), now));
    state.on_tick(now + crate::search::state::LOCAL_SEARCH_DELAY);
    let buffer = render(&mut state, 130, 16);
    let (x, y) = find(&text_of(&buffer), "Tokyo Jazz");
    let matched = state.look.theme.matched;
    assert_eq!(buffer[(x, y)].fg, matched, "T matches");
    assert_ne!(buffer[(x + 1, y)].fg, matched, "o doesn't");
    assert_eq!(buffer[(x + 2, y)].fg, matched, "k matches");
}

#[test]
fn equalizer_help_and_themes() {
    let mut state = browsing();
    playing(&mut state);
    let settings = Settings {
        theme: Some("classic".into()),
        intro: Some(String::new()), // seen in this build: a test's
        ..Settings::default()
    };
    state.apply_settings(&settings, Palette::builtin(), Depth::TrueColor);
    render(&mut state, 130, 44); // learns how many bars fit
    let bars = state.player.eq_bars;
    assert!(bars >= 12 && state.hits.equalizer.height == EQ_ROWS, "{:?}", state.hits.equalizer);
    let levels: Vec<f32> = (0..bars).map(|i| i as f32 / bars as f32).collect();
    state.player.meter.feed(Some(&levels), 0.03);
    let buffer = render(&mut state, 130, 44);
    let text = text_of(&buffer);
    println!("{text}");
    let eq = state.hits.equalizer;
    let bottom: Vec<&str> = (eq.left()..eq.right()).map(|x| buffer[(x, eq.bottom() - 1)].symbol()).collect();
    assert!(bottom.iter().all(|symbol| *symbol != " "), "side by side, across the whole width: {bottom:?}");
    assert!(bottom.ends_with(&["█"; 8]), "tall bars: {bottom:?}");
    assert_eq!(usize::from(eq.width), bars, "a column each");
    assert_eq!(buffer[(0, 0)].bg, Color::Rgb(16, 16, 24), "the classic theme paints its page");
    // Led: bars two columns wide, in lit segments.
    state.player.eq_style = equalizer::Style::Led;
    for width in 130..136 {
        let buffer = render(&mut state, width, 40);
        let eq = state.hits.equalizer;
        assert!(eq.positions().all(|at| buffer[at].symbol() == "▆"), "lit or dim, every cell, {width} wide");
    }
    state.player.eq_style = equalizer::Style::Bar;

    state.on_key(key(KeyCode::Char('?')), Instant::now());
    let text = screen(&mut state, 130, 24);
    println!("{text}");
    assert!(text.contains("termamp · keys"));
    assert!(text.contains("theme: Classic") && text.contains("equalizer: thin"));

    // 256-colour terminals get only indexed colours.
    state.apply_settings(&Settings::default(), Palette::builtin(), Depth::Ansi256);
    let buffer = render(&mut state, 130, 24);
    assert!(
        buffer.content().iter().all(|cell| !matches!(cell.fg, Color::Rgb(..)) && !matches!(cell.bg, Color::Rgb(..)))
    );
}

#[test]
fn clicks_select_play_and_star() {
    let mut state = browsing();
    let now = Instant::now();
    let text = screen(&mut state, 130, 30);

    let tokyo = find(&text, "Tokyo Jazz");
    assert!(play_command(&click(&mut state, tokyo, now)).is_none(), "first click selects");
    assert_eq!(state.selected_station().unwrap().name, "Tokyo Jazz");
    let later = now + Duration::from_secs(2);
    assert_eq!(play_command(&click(&mut state, tokyo, later)), Some("Tokyo Jazz"), "clicking it again plays");

    let star = (tokyo.0 - 2, tokyo.1);
    let text = screen(&mut state, 130, 30);
    assert_eq!(click(&mut state, star, later), vec![Command::SaveFavorites]);
    assert!(state.is_favorite("Tokyo Jazz"));
    assert!(screen(&mut state, 130, 30).contains("★ ▶ Tokyo Jazz") || text.contains("Tokyo"));

    // Clicking Countries in the Library opens it in the next column.
    let countries = find(&screen(&mut state, 130, 30), "Countries");
    click(&mut state, countries, later);
    assert_eq!(names(&state.lists.columns[1]), ["France", "Germany", "Japan"]);

    // The scroll wheel moves through the column under the pointer.
    let scroll = MouseEvent {
        kind: MouseEventKind::ScrollUp,
        column: countries.0,
        row: countries.1,
        modifiers: KeyModifiers::NONE,
    };
    state.on_mouse(scroll, later);
    assert_eq!(state.lists.columns[0].selected(), Some(0), "Genres, above Countries");
}

#[test]
fn the_player_bar_sets_the_volume() {
    let mut state = browsing();
    let now = Instant::now();
    let text = screen(&mut state, 200, 16); // room for the whole line: twenty steps
    let (x, y) = find(&text, "vol ");
    let commands = click(&mut state, (x + 4 + 1, y), now); // the second step of twenty
    assert_eq!(commands, vec![Command::SetVolume(0.1), Command::SaveSettings]);
    let wheel = MouseEvent { kind: MouseEventKind::ScrollUp, column: x, row: y, modifiers: KeyModifiers::NONE };
    state.on_mouse(wheel, now);
    assert!((state.player.volume - 0.15).abs() < 1e-6, "the wheel on the player bar is volume");
}

#[test]
fn the_panel_buttons_act_on_the_station_playing() {
    let mut state = browsing();
    let now = Instant::now();
    assert!(!screen(&mut state, 130, 30).contains("Pause"), "nothing playing: no buttons");
    state.on_key(key(KeyCode::Enter), now); // Berlin Jazz
    state.on_key(key(KeyCode::Down), now); // the cursor moves on: the buttons don't follow it
    let text = screen(&mut state, 130, 30);
    let star = |state: &State| {
        state
            .hits
            .buttons
            .iter()
            .find(|(_, action)| matches!(action, Action::ToggleFavoritePlaying))
            .map(|&(area, _)| area)
            .unwrap()
    };
    let at = star(&state);
    click(&mut state, (at.x, at.y), now); // the star after the name
    assert!(state.is_favorite("Berlin Jazz") && !state.is_favorite("Kamakura Wave"));
    state.on_pointer((0, 0).into()); // under the pointer, it lights up
    let buffer = render(&mut state, 130, 30);
    let at = star(&state);
    assert_eq!(buffer[(at.x, at.y)].symbol(), "★", "in the playlist");
    assert_eq!(buffer[(at.x, at.y)].fg, state.look.theme.star, "in the star colour");
    assert_eq!(click(&mut state, find(&text, "❚❚ Pause"), now), vec![Command::Stop]);
    let text = screen(&mut state, 130, 30);
    assert!(text.contains("▶ Play"));
    assert_eq!(play_command(&click(&mut state, find(&text, "▶ Play"), now)), Some("Berlin Jazz"));

    // Next and previous: through the playlist.
    state.on_key(key(KeyCode::Char('f')), now); // Kamakura Wave, under the cursor
    let text = screen(&mut state, 130, 30);
    assert_eq!(play_command(&click(&mut state, find(&text, "››"), now)), Some("Kamakura Wave"));
    let text = screen(&mut state, 130, 30);
    assert_eq!(play_command(&click(&mut state, find(&text, "‹‹"), now)), Some("Berlin Jazz"));
}

#[test]
fn a_falling_bar_leaves_an_afterglow() {
    let mut state = browsing();
    playing(&mut state);
    // Phosphor: an equalizer in shades of one colour, so brightness tells the glow.
    let theme = Some("Phosphor".into());
    let settings = Settings { theme, intro: Some(String::new()), ..Settings::default() };
    state.apply_settings(&settings, Palette::builtin(), Depth::TrueColor);
    render(&mut state, 130, 44);
    let bars = state.player.eq_bars;
    state.player.meter.feed(Some(&vec![1.0; bars]), 0.03);
    for _ in 0..8 {
        state.player.meter.feed(Some(&vec![0.0; bars]), 0.04); // silence: the bars fall halfway
    }
    let buffer = render(&mut state, 130, 44);
    let eq = state.hits.equalizer;
    let (bar, glow) = (&buffer[(eq.x, eq.bottom() - 2)], &buffer[(eq.x, eq.bottom() - 3)]);
    let brightness = |color: Color| match color {
        Color::Rgb(r, g, b) => u32::from(r) + u32::from(g) + u32::from(b),
        _ => 0,
    };
    assert_eq!(bar.symbol(), "█");
    assert!(glow.symbol() != " " && brightness(glow.fg) < brightness(bar.fg) * 2 / 3, "{bar:?} {glow:?}");
    for _ in 0..50 {
        state.player.meter.feed(Some(&vec![0.5; bars]), 0.04); // the peak mark falls too
    }
    let buffer = render(&mut state, 130, 44);
    assert_eq!(buffer[(eq.x, eq.bottom() - 3)].symbol(), " ", "the afterglow is gone once the bar stops");
}

#[test]
fn clicking_the_equalizer_goes_through_its_styles() {
    let mut state = browsing();
    playing(&mut state);
    let start = Instant::now();
    let eq = |state: &mut State| {
        render(state, 130, 24);
        let area = state.hits.equalizer;
        assert!(area.width > 0, "on screen: {:?}", state.player.eq_style);
        (area.x, area.y)
    };
    let at = eq(&mut state);
    click(&mut state, at, start);
    assert_eq!(state.player.eq_style, equalizer::Style::Led);
    let at = eq(&mut state);
    click(&mut state, at, start + Duration::from_millis(100));
    assert_eq!(state.player.eq_style, equalizer::Style::Led, "the second click of a double-click counts once");
    // Then the next, as e does: off too, where a click brings it back.
    for (i, style) in [equalizer::Style::Off, equalizer::Style::Bar].into_iter().enumerate() {
        let at = eq(&mut state);
        click(&mut state, at, start + Duration::from_secs(1 + i as u64));
        assert_eq!(state.player.eq_style, style);
    }

    // In a short window: fewer rows, still there.
    state.player.eq_style = equalizer::Style::Led;
    for (width, height) in [(130, 20), (60, 20), (50, 60)] {
        render(&mut state, width, height);
        assert!(state.hits.equalizer.width > 0 && state.hits.equalizer.height > 0, "{width}×{height}");
    }
}

#[test]
fn boxes_stand_on_the_page_in_the_apps_frame() {
    let mut state = browsing();
    state.on_key(key(KeyCode::Right), Instant::now()); // into the Top stations
    let buffer = render(&mut state, 132, 40);
    let text = text_of(&buffer);
    let t = &state.look.theme;
    let (page, panel) = (t.background.unwrap(), t.panel.unwrap());
    assert_ne!(page, panel);
    // The app's frame: the header on its top edge, the hints on its bottom one.
    let (header, hints) = (text.lines().next().unwrap(), text.lines().last().unwrap());
    assert!(header.starts_with("╭─ ◉ ─") && header.ends_with(" 00:00 ─╮"), "{text}");
    assert!(hints.starts_with("╰─ ⏎ play ") && hints.contains(" ? help ──") && hints.ends_with("─╯"), "{text}");
    // Every box on the page, a column of the page from the app's frame, with a thin line
    // on its left that curves into its title: the box you're in, in the focus colour;
    // the others, faint. No line on its other sides, and none under what's in it.
    let cell = |x, y| (buffer[(x, y)].symbol().to_string(), buffer[(x, y)].fg, buffer[(x, y)].bg);
    let (corner, y) = find(&text, "╭ Top stations");
    assert_eq!(cell(corner, y), ("╭".into(), t.border_focus, page), "{text}");
    assert_eq!(cell(corner, y + 1), ("│".into(), t.border_focus, page), "{text}");
    assert_eq!((cell(129, y).0, cell(130, y).0, cell(131, y).0), (" ".into(), " ".into(), "│".into()));
    assert_eq!(find(&text, "╭ Library "), (2, y), "{text}");
    assert_eq!(cell(2, y), ("╭".into(), t.border_faint, page));
    assert_eq!(cell(2, y + 1), ("│".into(), t.border_faint, page));
    assert_eq!(cell(corner - 1, y + 1).0, " ", "{text}");
    assert_eq!((buffer[(1, y + 1)].bg, buffer[(3, y + 1)].bg), (page, panel), "the page, then the box");
    let bottom = 38; // the boxes' last row, over the hints
    assert_eq!(cell(corner, bottom).0, " ", "{text}");
    assert_eq!(buffer[(corner + 1, bottom - 1)].bg, panel, "under its 4 stations");
    // A blank row under the title (a roomy window), then every other row striped, the
    // first plain (here, under the highlight).
    let row = |y| buffer[(corner + 2, y)].bg;
    assert_eq!((row(y + 1), row(y + 3), row(y + 4), row(y + 5)), (panel, t.stripe.unwrap(), panel, t.stripe.unwrap()));
    // A box without a title, like the player: its line only beside what's in it.
    assert_eq!((cell(2, 1).0, cell(2, 2).0), (" ".into(), "│".into()), "{text}");
    assert!(text.contains("╭ Playlist"), "{text}");
    // In the player, a faint line between the greeting and the keys.
    let (_, line) = find(&text, "  ────────────────────");
    assert!(line < 16 && cell(5, line) == ("─".into(), t.border_faint, panel), "{text}");
    // Boxes in the page's colour: the same frames, and no frame around the app.
    let buffer = render(&mut framed_everywhere(state), 132, 40);
    assert_eq!((buffer[(0, y)].symbol(), buffer[(0, 0)].symbol()), ("╭", " "));
}

#[test]
fn a_line_parts_the_librarys_groups() {
    // A small window has no middle row, so Recent is in the Library, after what you browse.
    let mut state = browsing();
    let buffer = render(&mut state, 100, 30);
    let text = text_of(&buffer);
    let (x, tags) = find(&text, "# All tags");
    let (_, recent) = find(&text, "◷ Recent");
    let lined = |y: u16| buffer[(x, y)].modifier.contains(Modifier::UNDERLINED);
    assert!(recent == tags + 1 && lined(tags) && !lined(recent) && !lined(tags - 1), "{text}");
    // A long list scrolls: its scroll bar, half a cell wide and a shade brighter than its
    // faint frame (here Played songs, a box you're not in).
    playing(&mut state);
    for n in 0..30 {
        state.on_engine(Event::Title(format!("Artist - Song {n}")));
    }
    let buffer = render(&mut state, 132, 40);
    let bar = buffer.content.iter().any(|cell| cell.symbol() == "▌" && cell.fg == state.look.theme.scroll);
    assert!(bar, "{}", text_of(&buffer));
}

#[test]
fn the_top_fits_wide_narrow_and_short_windows() {
    let mut state = framed_everywhere(browsing());
    playing(&mut state);
    state.message = None;
    state.look.map_style = MapStyle::Off; // the map has a test of its own
    let row = |text: &str, y: usize| text.lines().nth(y).unwrap_or_default().to_string();
    let blank = |text: &str, y: usize| row(text, y).trim_matches(['│', '┃', ' ']).is_empty();
    // A row of the boxes' blank edges: no line over or under what's in them.
    let unlined = |text: &str, y: usize| row(text, y).trim().is_empty();

    // Wide and tall: under the header, the main row, two fifths of the window; the middle row two fifths, the lists one. In the player, the
    // station's name in big letters at the top, its tags under it and (no globe) where
    // it is; at the bottom the equalizer, the song and its format, then the buttons, how
    // long it has played and the volume.
    let wide = screen(&mut state, 132, 40);
    println!("{wide}");
    assert!(row(&wide, 0).starts_with("   ◉ ") && find(&wide, "termamp") == ((132 - 7) / 2, 0));
    assert!(unlined(&wide, 1) && row(&wide, 2).starts_with("│ ") && unlined(&wide, 15), "15 rows of 40");
    assert!(row(&wide, 16).starts_with("╭ Recent stations · 1") && unlined(&wide, 30), "then 15");
    assert!(row(&wide, 16).contains("╭ Played songs · 1") && row(&wide, 16).contains("╭ More like Berlin Jazz"));
    assert!(row(&wide, 31).starts_with("╭ Library") && unlined(&wide, 38), "then 8");
    assert!(
        row(&wide, 5).starts_with("│  █▀▄ █▀▀ █▀▄") && row(&wide, 5).contains(" ☆ "),
        "the name, with room for another line of it on top, and the star after it"
    );
    assert!(
        row(&wide, 8).starts_with("│  jazz  ") && row(&wide, 8).contains("Germany    │"),
        "the tags under the name"
    );
    let player_blank = |y| row(&wide, y).chars().take(66).all(|ch| ch == '│' || ch == ' ');
    assert!((9..=10).all(player_blank) && row(&wide, 11).starts_with("│  ▁▁▁▁▁▁▁▁▁▁"), "the equalizer, 3 rows");
    assert!(player_blank(12), "room above the song");
    assert!(row(&wide, 13).starts_with("│  ♪ Clinic - Energies") && row(&wide, 13).contains("MP3 · 90 kbps    │"));
    assert!(
        row(&wide, 0).starts_with("   ◉ 00:00")
            && row(&wide, 14).starts_with("│  ▐ ❚❚ Pause ▌  ‹‹  ››  ")
            && row(&wide, 14).contains("vol ━━━━━━━━──────  60%    │"),
        "the time by termamp's name; the buttons and the volume on one row, at the bottom"
    );
    // Beside the player, the search over the playlist.
    assert!(row(&wide, 2).contains("    │  / search ") && row(&wide, 4).contains("╭ Playlist"));
    // Every box has a line on its left, curving into its title: the box you're in, in
    // the focus colour.
    assert!(row(&wide, 31).contains("  ╭ Top stations · 4") && !row(&wide, 38).contains('╯'), "{wide}");
    let buffer = render(&mut state, 132, 40);
    let edge = &buffer[(44, 31)];
    assert_eq!((edge.symbol(), edge.fg), ("╭", state.look.theme.border_focus));
    // Where you came from: a dim bar on the Library's row that opened the stations. A box
    // you haven't been in has none.
    let bar = &buffer[(1, 35)];
    assert_eq!((bar.symbol(), bar.fg), ("▌", state.look.theme.dim), "{wide}");
    assert!(row(&wide, 35).starts_with("│▌ ▲ Top stations") && row(&wide, 18).starts_with("│  ☆ ▶ Berlin Jazz"));
    // Typing a search: its box is the one you're in.
    state.on_key(key(KeyCode::Char('/')), Instant::now());
    let buffer = render(&mut state, 132, 40);
    let typing = text_of(&buffer);
    let colour = |(x, y): (u16, u16)| buffer[(x, y)].fg;
    let (search, top) = (find(&typing, "│  / "), find(&typing, "╭ Top stations"));
    assert_eq!(search.1, 2, "{typing}");
    let t = &state.look.theme;
    assert_eq!((colour(search), colour(top)), (t.border_focus, t.border_faint), "{typing}");
    state.on_key(key(KeyCode::Esc), Instant::now());

    // Led: as many rows, across the player, which stays the same height. In a taller
    // window, all four.
    state.player.eq_style = equalizer::Style::Led;
    let led = screen(&mut state, 132, 40);
    assert!(state.hits.equalizer.height == EQ_ROWS - 1 && row(&led, 31).starts_with("╭ Library"));
    let led = screen(&mut state, 132, 44);
    println!("{led}");
    assert_eq!(state.hits.equalizer.height, EQ_ROWS);
    assert!(state.hits.equalizer.width > 55 && row(&led, 35).starts_with("╭ Library"));

    // Off: a note where it was, and the whole place lights up and turns it back on.
    let on = state.hits.equalizer;
    state.player.eq_style = equalizer::Style::Off;
    let off = screen(&mut state, 132, 44);
    assert!(off.contains("equalizer off · e or click to show"));
    assert_eq!(state.hits.equalizer, on, "nothing moved");
    let corner = (on.right() - 1, on.bottom() - 1);
    state.on_pointer(corner.into());
    assert_eq!(state.hover(), Some(crate::state::Hover::Faint(on)));
    click(&mut state, corner, Instant::now());
    assert_eq!(state.player.eq_style, equalizer::Style::Bar);

    // Tall and narrow: 2/2/1 too. The player two fifths, padded, the volume on a row of
    // its own; the search and the playlist two fifths; the lists one.
    let narrow = screen(&mut state, 50, 60);
    println!("{narrow}");
    assert!(
        blank(&narrow, 2) && unlined(&narrow, 23) && row(&narrow, 25).contains("/ search"),
        "the player, then the search's box"
    );
    assert!(row(&narrow, 27).contains("Playlist") && narrow.contains("Press f on a station"), "{narrow}");
    assert!(unlined(&narrow, 46) && row(&narrow, 47).contains("Top stations"), "{narrow}");
    for needle in ["00:00", "DE", "♪ Clinic - Energies", "MP3 · 90 kbps", "❚❚ Pause", "vol ━"] {
        assert!(narrow.contains(needle), "{needle}");
    }
    let star = state.hits.buttons.iter().any(|(_, action)| matches!(action, Action::ToggleFavoritePlaying));
    assert!(star, "the star, to click");

    // Short: the player keeps its song and buttons, the lists their rows.
    let short = screen(&mut state, 60, 30);
    assert!(short.contains("♪ Clinic") && short.contains("❚❚ Pause"));
    assert!(find(&short, "Top stations · 4").1 <= 21, "the lists keep their rows: {short}");
    // Very short: only the player and the playlist, which gets the keys.
    let tiny = screen(&mut state, 60, 29);
    assert!(tiny.contains("♪ Clinic") && tiny.contains("❚❚ Pause") && tiny.contains("╭ Playlist"), "{tiny}");
    assert!(!tiny.contains("Top stations") && state.pane() == Pane::Box(MINE), "{tiny}");

    // Short and wide: no middle row, and the main row and the lists share the window
    // evenly.
    let low = screen(&mut state, 132, 30);
    assert!(unlined(&low, 14) && row(&low, 15).contains("Library"), "{low}");
    assert!(!low.contains("Played"), "{low}");
    // Very short and wide: the player and the playlist take it all, side by side.
    state.look.map_style = MapStyle::Globe;
    let tiny = screen(&mut state, 132, 29);
    assert!(unlined(&tiny, 27) && row(&tiny, 26).starts_with("│"), "{tiny}");
    assert!(tiny.contains("╭ Playlist") && !tiny.contains("╭ Library") && state.hits.map.is_empty(), "{tiny}");
    // Empty, the playlist doesn't send you to the Library that isn't there; taller, it does.
    assert!(state.lists.boxes[MINE].empty.contains("make the window taller"), "{}", state.lists.boxes[MINE].empty);
    render(&mut state, 132, 40);
    assert!(state.lists.boxes[MINE].empty.contains("browse the Library"), "{}", state.lists.boxes[MINE].empty);
    render(&mut state, 132, 29);
    // The keys stay there: Tab has nowhere else to go, and a's Library isn't on screen.
    state.on_key(key(KeyCode::Tab), Instant::now());
    state.on_key(key(KeyCode::Char('a')), Instant::now());
    assert_eq!(state.pane(), Pane::Box(MINE));
    assert_eq!(state.message.as_ref().map(|(text, _)| text.as_str()), Some("That box shows in a bigger window."));
}

#[test]
fn the_hints_end_in_help_however_narrow() {
    let mut state = browsing();
    playing(&mut state);
    state.on_key(key(KeyCode::Char('y')), Instant::now()); // The playlist: the most keys
    state.message = None;
    for width in [40, 60, 132] {
        let text = screen(&mut state, width, 30);
        let hints = text.lines().last().unwrap();
        assert!(hints.contains("⏎ play") && hints.contains("? help"), "{hints}");
    }
}

#[test]
fn bitrates_line_up_on_the_right() {
    let with = |codec: &str, bitrate: u32| Station { codec: codec.into(), bitrate, ..station("x") };
    let cells: Vec<String> = [with("MP3", 64), with("MP3", 128), with("AAC+", 128), with("FLAC", 1411), with("OGG", 0)]
        .iter()
        .map(format_cell)
        .collect();
    assert_eq!(cells, ["MP3   64", "MP3  128", "AAC+ 128", "FLAC 1411", "OGG"]);
}

#[test]
fn clicking_the_playing_song_looks_it_up() {
    let mut state = browsing();
    playing(&mut state);
    let text = text_of(&render(&mut state, 132, 40));
    let (x, y) = find(&text, "♪ Clinic - Energies");
    click(&mut state, (x + 5, y), Instant::now());
    assert!(matches!(&state.popup, Some(Popup::SongMenu(title)) if title == "Clinic - Energies"));
}

#[test]
fn the_lists_follow_the_six_column_grid() {
    let mut state = framed_everywhere(browsing());
    let now = Instant::now();
    // Where each box starts: its top corner.
    let corners = |text: &str| -> Vec<usize> {
        let border = text.lines().find(|line| line.contains("╭ Library")).unwrap_or_default();
        border.chars().enumerate().filter(|(_, ch)| *ch == '╭').map(|(x, _)| x).collect()
    };
    // The Library two sixths (and never too narrow for its labels), the rest four.
    assert_eq!(corners(&screen(&mut state, 132, 40)), [0, 44]);
    let narrow_library = screen(&mut state, 100, 40);
    assert_eq!(corners(&narrow_library)[1], 33, "two sixths of 100");
    assert!(narrow_library.contains("▲ Top stations") && narrow_library.contains("⚑ Countries"));
    // Genres, then a genre: two sixths each, and the rest.
    for code in [KeyCode::Char('a'), KeyCode::Up, KeyCode::Up, KeyCode::Char('l'), KeyCode::Down] {
        state.on_key(key(code), now);
    }
    assert_eq!(corners(&screen(&mut state, 132, 40)), [0, 44, 88]);
}

#[test]
fn shows_a_path_to_columns_out_of_view() {
    let mut state = browsing();
    let now = Instant::now();
    let (left, right) = (KeyCode::Char('h'), KeyCode::Char('l'));
    for code in [left, KeyCode::Up, KeyCode::Up, right, KeyCode::Down, right, right] {
        state.on_key(key(code), now); // Library › Genres › Jazz › all its stations
    }
    let text = screen(&mut state, 80, 30);
    println!("{text}");
    assert!(text.contains("‹ Genres › Jazz by"), "Library and Genres are out of view");
}

#[test]
fn the_globe_turns_to_the_station() {
    let mut state = framed_everywhere(loaded());
    use termamp_core::weather::{Place, Weather};

    use termamp_app::places::weather_key;
    let at = |name: &str, lat: f64, lon: f64, code: &str, country: &str| Station {
        stationuuid: name.into(),
        name: name.into(),
        countrycode: code.into(),
        country: country.into(),
        geo_lat: Some(lat),
        geo_long: Some(lon),
        ..Default::default()
    };
    state.on_index(Index::build(
        vec![at("Tokyo FM", 35.68, 139.76, "JP", "Japan"), at("Lima Radio", -12.05, -77.04, "PE", "Peru")],
        Genres::builtin(),
        0,
    ));
    state.now_unix = 1_764_849_600; // 12:00 UTC
    state.local_offset = 3600;
    let now = Instant::now();
    state.on_key(key(KeyCode::Enter), now); // play the first, as the index sorts them

    // Wide: a globe in a box of its own on the right, the station a dot.
    let text = screen(&mut state, 132, 44);
    println!("{text}");
    let map = state.hits.map;
    assert_eq!((map.width, map.height), (14, 7), "square, in braille cells, room either side");
    let boxed = 132 - (132 + 3) / 6; // the globe's box: the last sixth
    assert!((map.x + map.width / 2).abs_diff(boxed + (132 - boxed) / 2) <= 1, "in the middle of its box");
    let cut = |text: &str, y: u16, x: u16, width: u16| -> String {
        text.lines()
            .nth(usize::from(y))
            .unwrap_or_default()
            .chars()
            .skip(usize::from(x))
            .take(usize::from(width))
            .collect()
    };
    let corner: String = (map.y..map.bottom()).map(|y| cut(&text, y, map.x, map.width)).collect();
    assert!(corner.contains('●') && corner.chars().any(|ch| ('⠁'..='⣿').contains(&ch)), "{corner}");

    // Under it, the town and the country's code, and the time there; at the bottom, under
    // a line, the weather, on two lines, with its picture. The town is looked up
    // from the station's coordinates, once.
    let caption = |text: &str| {
        let line = |y| cut(text, y, boxed, 132 - boxed).trim_matches(['│', ' ']).to_string();
        let rule = (map.bottom()..44).find(|&y| line(y).starts_with("───")).expect("a line between");
        [rule - 2, rule - 1, rule + 1, rule + 2].map(line)
    };
    assert_eq!(caption(&text), ["Japan", "…", "", ""], "the country until the town is known, … for the rest");
    let tokyo = termamp_app::places::town_key(35.68, 139.76);
    let asked =
        |commands: Vec<Command>| commands.iter().any(|command| matches!(command, Command::Run(Job::FindTown { .. })));
    assert!(asked(state.on_tick(now)), "looks the town up");
    assert!(!asked(state.on_tick(now + Duration::from_secs(5))), "once");
    assert!(state.places.on_town(tokyo, Ok(Some("Tokyo".into())), now), "worth keeping");
    let clear = Weather { temperature: 11.0, code: 0, utc_offset: 9 * 3600 };
    state.places.on_weather(weather_key(35.68, 139.76), Ok(clear), now);
    let text = screen(&mut state, 132, 44);
    let night = ["Tokyo, JP", "21:00", "⢠⣾⠁    11°", "⠈⠻⠷⠖   clear"];
    assert_eq!(caption(&text), night);
    assert_eq!(state.hits.map, map, "the globe stays where it was");
    // A town's short name; one that's still too long makes way for the country.
    for (town, name) in [("City of Tokyo", "Tokyo, JP"), ("Higashimurayama-shi Honcho", "Japan")] {
        state.places.on_town(tokyo, Ok(Some(town.into())), now);
        assert_eq!(caption(&screen(&mut state, 132, 44))[0], name);
    }
    state.places.on_town(tokyo, Ok(Some("Tokyo".into())), now);
    state.now_unix -= 9 * 3600; // noon in Tokyo
    assert_eq!(caption(&screen(&mut state, 132, 44)), ["Tokyo, JP", "12:00", "⠐⣠⣭⣄⠂  11°", "⠠⠙⣛⠋⠄  clear"]);
    state.now_unix += 9 * 3600;
    // In °F: w, or a click on the weather, there and back.
    assert_eq!(state.on_key(key(KeyCode::Char('w')), now), vec![Command::SaveSettings]);
    let text = screen(&mut state, 132, 44);
    assert_eq!(caption(&text)[2..], ["⢠⣾⠁    52°", "⠈⠻⠷⠖   clear"]);
    let degrees = find(&text, "52°");
    state.on_pointer(degrees.into());
    assert!(matches!(state.hover(), Some(crate::state::Hover::Faint(area)) if area.height == 2));
    state.pointer = None;
    click(&mut state, degrees, now);
    state.pointer = None;
    assert_eq!(caption(&screen(&mut state, 132, 44)), night);
    // The screen's drawn again when the picture moves, for a while after the station
    // changes; then it rests.
    let ago = |millis| Instant::now().checked_sub(Duration::from_millis(millis)).unwrap();
    let due = |state: &mut State, millis| {
        let weather = state.globe.weather.as_mut().unwrap();
        weather.since = ago(millis);
        weather.picture() != state.hits.weather
    };
    screen(&mut state, 132, 44);
    assert!(!due(&mut state, 100), "the moon");
    assert!(due(&mut state, 1200), "a star by it");
    let long_ago = ago(60_000);
    state.globe.weather.as_mut().unwrap().since = long_ago;
    screen(&mut state, 132, 44);
    assert_eq!(state.globe.weather.as_ref().unwrap().since, long_ago, "the same station: it rests");
    assert!(!due(&mut state, 61_000));
    let tokyo_fm = state.player.now.as_ref().unwrap().station.clone();
    let other = Station { stationuuid: "another".into(), ..(*tokyo_fm).clone() };
    state.player.now.as_mut().unwrap().station = other.into();
    screen(&mut state, 132, 44);
    assert!(state.globe.weather.as_ref().unwrap().since > long_ago, "another, there too: it moves again");
    state.player.now.as_mut().unwrap().station = tokyo_fm;
    screen(&mut state, 132, 44);
    for (temperature, code) in [(12.0, 0), (12.0, 3), (11.0, 0)] {
        state.globe.weather.as_mut().unwrap().since = long_ago;
        let changed = Weather { temperature, code, utc_offset: 9 * 3600 };
        state.places.on_weather(weather_key(35.68, 139.76), Ok(changed), now);
        screen(&mut state, 132, 44);
        assert!(state.globe.weather.as_ref().unwrap().since > long_ago, "{temperature}°, code {code}: it moves again");
    }

    // A station where you are shows where it is too.
    state.places.home = Some(Place {
        name: "Tokyo".into(),
        country: "Japan".into(),
        country_code: "JP".into(),
        latitude: 35.7,
        longitude: 139.7,
    });
    state.local_offset = 9 * 3600;
    assert_eq!(caption(&screen(&mut state, 132, 44)), night);
    state.places.home = None;
    let first = state.globe.turn.unwrap().target();

    // Another station: it turns, and the screen keeps redrawing until it's there.
    state.on_key(key(KeyCode::Down), now);
    state.on_key(key(KeyCode::Enter), now);
    render(&mut state, 132, 44);
    let turn = state.globe.turn.unwrap();
    assert_ne!(turn.target(), first);
    assert!(turn.is_turning(Instant::now()) && state.is_animating());

    // As big as its box allows; m turns it off, and on again.
    render(&mut state, 160, 44);
    let globe = state.hits.map;
    assert!(
        globe.width == 2 * globe.height && globe.height >= MAP_ROWS_MIN,
        "round, as big as its box allows: {globe:?}"
    );
    // In a font with shorter cells it's round too, with fewer columns or more rows.
    state.cell_aspect = 1.6;
    for (width, height) in [(160, 44), (132, 60)] {
        render(&mut state, width, height);
        let map = state.hits.map;
        assert!((f64::from(map.height) * 1.6 - f64::from(map.width)).abs() <= 1.0, "{map:?}");
    }
    state.cell_aspect = 2.0;
    render(&mut state, 132, 30);
    assert!(state.hits.map.height >= MAP_ROWS_MIN, "a short window: {:?}", state.hits.map);
    state.on_key(key(KeyCode::Char('m')), now);
    render(&mut state, 132, 44);
    assert_eq!((state.look.map_style, state.hits.map), (MapStyle::Off, Rect::default()));
    assert_eq!(state.settings().map, MapStyle::Off, "remembered");
    state.on_key(key(KeyCode::Char('m')), now);
    render(&mut state, 132, 44);
    assert_ne!(state.hits.map, Rect::default(), "back on");

    // A narrow window has no room for it: where the station is shows in the player.
    let text = screen(&mut state, 60, 40);
    println!("{text}");
    assert_eq!(state.hits.map, Rect::default());
    assert!(text.contains("Lima Radio") || text.contains("Tokyo FM"), "{text}");
}

#[test]
fn the_globe_in_pixels_where_images_show() {
    use ratatui_image::picker::Picker;

    // Half blocks stand in for the terminal's images: the same way through, but in
    // cells a test can read.
    let mut state = browsing();
    state.pixels = Some(Pixels::Terminal(Picker::halfblocks()));
    // Pixels where there are no dots: braille's 256 letters.
    let dots = |buffer: &Buffer, map: Rect| {
        map.positions().filter(|&at| buffer[at].symbol().chars().all(|c| ('⠀'..='⣿').contains(&c))).count()
    };
    let buffer = render(&mut state, 132, 44);
    let map = state.hits.map;
    assert_eq!(dots(&buffer, map), 0, "in pixels");
    assert!(state.hits.sphere.is_some() && !state.is_animating(), "nothing more to draw");

    // A new theme paints it again, at the next tick.
    state.on_key(key(KeyCode::Char('t')), Instant::now());
    render(&mut state, 132, 44);
    assert_eq!(state.globe.painted.as_ref().unwrap().shows.theme, state.look.theme.name);
    assert_eq!(state.hits.sphere.as_ref().unwrap().theme, state.look.theme.name);
    state.message = None; // "Theme: …", which is drawn again until it goes

    // Under a popup, in dots: a terminal can't cover a part of a picture; nothing moves
    // meanwhile.
    state.popup = Some(Popup::Help);
    let buffer = render(&mut state, 132, 44);
    assert!(dots(&buffer, map) > 0);
    assert!(state.hits.sphere.is_none(), "not in pixels");
    assert!(!state.is_animating(), "nothing to draw");
    state.popup = None;

    // A window of another size: painted that size at once, not in dots first.
    let buffer = render(&mut state, 150, 50);
    assert_ne!(state.hits.map.as_size(), map.as_size());
    assert!(dots(&buffer, state.hits.map) == 0 && !state.is_animating());
}

#[test]
fn the_name_in_pixels_where_images_show() {
    use ratatui_image::picker::Picker;

    let mut state = browsing();
    state.pixels = Some(Pixels::Terminal(Picker::halfblocks()));
    playing(&mut state);
    state.message = None;
    let buffer = render(&mut state, 132, 44);
    let title = state.hits.title;
    assert_eq!(title.height, 6, "the rows kept for the name");
    assert_eq!(state.hits.title_shown.as_ref().map(|shows| shows.name.as_str()), Some("Berlin Jazz"));
    let letters = bigtext::render("Berlin Jazz", 200, 1).unwrap();
    assert!(!text_of(&buffer).contains(letters[0].trim_end()), "not in big letters");
    // What was drawn is what was painted: nothing more to draw for it (the equalizer
    // moves meanwhile, so the screen is drawn anyway).
    let shown =
        |state: &State| state.hits.title_shown.as_ref() == state.player.title.as_ref().map(|painted| &painted.shows);
    assert!(shown(&state));

    // The star is a button, where it's painted: it adds the station to the playlist, and
    // the name is painted again with the star lit.
    let star = state.hits.buttons.iter().find(|(_, action)| matches!(action, Action::ToggleFavoritePlaying)).unwrap().0;
    assert!(title.contains(star.as_position()));
    click(&mut state, (star.x, star.y), Instant::now());
    assert!(state.is_favorite("Berlin Jazz"));
    state.message = None;
    render(&mut state, 132, 44);
    assert!(state.hits.title_shown.as_ref().unwrap().favorite);

    // A window of another size: painted that size at once, not in big letters first.
    render(&mut state, 150, 44);
    assert_ne!(state.hits.title.as_size(), title.as_size());
    assert!(state.hits.title_shown.is_some() && shown(&state));

    // Under a popup, in big letters: a terminal can't cover a part of a picture.
    state.popup = Some(Popup::Help);
    render(&mut state, 132, 44);
    assert!(state.hits.title_shown.is_none());
    state.popup = None;

    // A name the font hasn't the letters of: in big letters, as before, or plain ones.
    let now = state.player.now.as_mut().unwrap();
    let mut station = (*now.station).clone();
    station.name = "Радио Рекорд".into();
    now.station = std::sync::Arc::new(station);
    render(&mut state, 132, 44);
    let text = screen(&mut state, 132, 44);
    assert!(text.contains("Радио Рекорд") && shown(&state), "{text}");
}

#[test]
fn pictures_stay_under_a_popup_in_the_window() {
    let mut state = browsing();
    state.pixels = Some(Pixels::Window { aspect: 2.0 });
    playing(&mut state);
    let marks = |buffer: &Buffer, area: Rect| {
        area.positions().filter(|&at| buffer[at].symbol().starts_with(|c| c >= FIRST_MARK)).count()
    };
    let buffer = render(&mut state, 132, 36); // low, so the help reaches the name
    let (map, title) = (state.hits.map, state.hits.title);
    let (globe, name) = (marks(&buffer, map), marks(&buffer, title));
    assert!(globe == map.area() as usize && name == title.area() as usize);

    // They stay where they are, faded with the rest, and the popup covers a part of them.
    state.popup = Some(Popup::Help);
    let buffer = render(&mut state, 132, 36);
    assert_eq!((state.hits.map, state.hits.title), (map, title));
    assert!(state.hits.sphere.as_ref().unwrap().faded && state.hits.title_shown.as_ref().unwrap().faded);
    let left = marks(&buffer, map) + marks(&buffer, title);
    assert!(left > 0 && left < globe + name, "{left} of {globe} and {name}");

    // And come back whole and bright.
    state.popup = None;
    let buffer = render(&mut state, 132, 36);
    assert_eq!((marks(&buffer, map), marks(&buffer, title)), (globe, name));
    assert!(!state.hits.sphere.as_ref().unwrap().faded && !state.hits.title_shown.as_ref().unwrap().faded);
}

#[test]
fn stars_come_out_at_night_by_the_globe() {
    use ratatui::layout::Position;
    use termamp_core::weather::Place;

    use crate::globe::view::STAR_DOTS;

    // Before anything plays, the globe is on your city: Tokyo, at 21:00 there.
    let mut state = framed_everywhere(browsing());
    state.places.home = Some(Place {
        name: "Tokyo".into(),
        country: "Japan".into(),
        country_code: "JP".into(),
        latitude: 35.7,
        longitude: 139.7,
    });
    state.now_unix = 1_764_849_600; // 12:00 UTC
    let at = |millis| Instant::now().checked_sub(Duration::from_millis(millis)).unwrap();
    state.clock = at(1000); // between twinkles
    // The stars: one braille dot each, in the globe's box, around the globe.
    let stars = |state: &mut State| -> Vec<(u16, u16, Color)> {
        let buffer = render(state, 132, 44);
        let (map, boxed) = (state.hits.map, 132 - (132 + 3) / 6);
        let sky = (0..44).flat_map(|y| (boxed..132).map(move |x| (x, y)));
        sky.filter(|&(x, y)| !map.contains(Position::new(x, y)))
            .filter_map(|(x, y)| {
                let cell = &buffer[(x, y)];
                STAR_DOTS.contains(&cell.symbol().chars().next()?).then_some((x, y, cell.fg))
            })
            .collect()
    };
    let first = stars(&mut state);
    let t = state.look.theme.clone();
    assert!(first.len() >= 4, "{first:?}");
    assert!(first.iter().all(|&(.., fg)| fg == t.border), "faint, as the night's coasts");
    assert_eq!(stars(&mut state), first, "always the same ones");
    assert_eq!(state.twinkle(), None);
    assert!(!state.is_animating(), "nothing to draw meanwhile");

    // Now and then one twinkles, slowly: brighter, brightest, brighter, then at rest.
    // The screen is drawn again only when it changes.
    let lit = |stars: &[(u16, u16, Color)], color| stars.iter().filter(|&&(.., fg)| fg == color).count();
    state.clock = at(9000 - 1500 + 100);
    assert!(state.is_animating(), "time to draw it");
    assert_eq!(lit(&stars(&mut state), t.dim), 1);
    assert!(!state.is_animating(), "drawn");
    state.clock = at(9000 - 1500 + 700);
    assert_eq!(lit(&stars(&mut state), t.text), 1);
    state.clock = at(9000 + 100);
    assert_eq!(stars(&mut state), first, "at rest again");

    // With motion off, they keep still.
    state.look.still = true;
    state.clock = at(9000 - 1500 + 700);
    assert_eq!((state.twinkle(), stars(&mut state)), (None, first));
    state.look.still = false;

    // By day there, none: at 03:00 UTC it's noon in Tokyo.
    state.now_unix = 1_764_817_200;
    assert!(stars(&mut state).is_empty());
}

#[test]
fn shows_the_time_and_weather_here_and_there() {
    use termamp_core::weather::{Place, Weather};

    use termamp_app::places::weather_key;
    let mut state = loaded();
    state.look.map_style = MapStyle::Off; // where the station is goes on the right of the live row
    let at = |name: &str, state_name: &str, coordinates: Option<(f64, f64)>, clicks| Station {
        stationuuid: name.into(),
        name: name.into(),
        countrycode: "JP".into(),
        country: "Japan".into(),
        state: state_name.into(),
        geo_lat: coordinates.map(|c| c.0),
        geo_long: coordinates.map(|c| c.1),
        clickcount: clicks,
        ..Default::default()
    };
    state.on_index(Index::build(
        vec![at("Tokyo FM", "Tokyo", Some((35.68, 139.76)), 2), at("Osaka Radio", "Osaka", None, 1)],
        Genres::builtin(),
        0,
    ));
    state.now_unix = 1_764_849_600; // 12:00 UTC
    state.local_offset = 7200; // Sofia in summer… or Helsinki in winter
    let now = Instant::now();
    state.on_key(key(KeyCode::Enter), now); // play Tokyo FM

    let text = screen(&mut state, 100, 30);
    assert!(text.contains("Tokyo, JP · …"), "the region, until the town is found; while it's fetched");

    let clear = Weather { temperature: 11.0, code: 0, utc_offset: 9 * 3600 };
    state.places.on_weather(weather_key(35.68, 139.76), Ok(clear), now);
    let text = screen(&mut state, 100, 30);
    println!("{text}");
    assert!(text.contains("Tokyo, JP · 21:00 · 11° clear"), "the station's time and weather");
    let narrow = screen(&mut state, 34, 30); // 30 for the boxes, in the app's frame
    println!("{narrow}");
    assert!(
        narrow.contains("Tokyo, JP · 21:00 · 11°") && !narrow.contains("clear"),
        "short of room: the weather's words go first"
    );
    state.on_key(key(KeyCode::Down), now);
    state.on_key(key(KeyCode::Enter), now); // play Osaka Radio
    assert!(
        screen(&mut state, 100, 30).contains("Osaka, JP · 21:00 · 11° clear"),
        "a guess from the stations around it"
    );

    // The header: the station count, ffmpeg and your clock. The weather is under
    // the globe, not here.
    state.places.home = Some(Place {
        name: "Sofia".into(),
        country: "Bulgaria".into(),
        country_code: "BG".into(),
        latitude: 42.7,
        longitude: 23.3,
    });
    let cloudy = Weather { temperature: 6.4, code: 3, utc_offset: 7200 };
    state.places.on_weather(weather_key(42.7, 23.3), Ok(cloudy), now);
    let text = screen(&mut state, 100, 30);
    let header = text.lines().next().unwrap().trim_end();
    assert!(header.ends_with("2 stations · ffmpeg ✓ · 14:00 ─╮") && !header.contains("cloudy"), "{header}");
    state.player.ffmpeg = Ffmpeg::Downloading(40);
    let header = screen(&mut state, 100, 30).lines().next().unwrap().trim_end().to_string();
    assert!(header.ends_with("ffmpeg ↓ 40% · 14:00 ─╮"), "{header}");
    state.player.ffmpeg = Ffmpeg::Missing("not installed".into());
    let header = screen(&mut state, 100, 30).lines().next().unwrap().trim_end().to_string();
    assert!(header.ends_with("ffmpeg ✗ · 14:00 ─╮"), "{header}");
    let header = screen(&mut state, 24, 30).lines().next().unwrap().trim_end().to_string();
    assert!(
        header.ends_with(" 14:00 ╮") && header.contains("◉") && !header.contains("ffmpeg"),
        "the clock stays: {header}"
    );
}

#[test]
fn welcomes_you_before_anything_plays() {
    let favorites = vec![station("Onda Libera FM"), station("Radio Paradise")];
    let mut state = State::new(0.6, true, favorites, vec![station("Radio Paradise")]);
    state.start();
    state.on_index(sample_index());
    state.now_unix = 1_764_849_600; // 12:00 UTC
    state.local_offset = 7 * 3600;
    state.message = None;
    let now = Instant::now();
    let text = screen(&mut state, 122, 40);
    println!("{text}");
    assert!(text.contains("Good evening   pick a station to start"), "a greeting for the time of day");
    assert!(
        text.contains("★ 1 Onda Libera FM") && text.contains("★ 2 Radio Paradise"),
        "The playlist, beside the player"
    );
    assert!(text.contains("↑↓ ←→ browse · ⏎ play · n p station"), "the keys, a dot between");
    let controls = text.lines().find(|line| line.contains("▶ Play")).unwrap();
    assert!(
        controls.contains("▶ Play  ▌  Radio Paradise") && controls.contains("vol ━"),
        "Play, for the last station: {controls}"
    );

    // The cursor on the station played last; a click on another selects it, a second
    // plays it.
    assert_eq!(state.selected_station().map(|s| s.name.as_str()), Some("Radio Paradise"));
    assert_eq!(play_command(&click(&mut state, find(&text, "1 Onda"), now)), None);
    let later = now + Duration::from_secs(1);
    assert_eq!(play_command(&click(&mut state, find(&text, "1 Onda"), later)), Some("Onda Libera FM"));
    state.player.now = None;
    let text = screen(&mut state, 122, 40);
    assert!(text.contains("▶ Play  ▌  Onda Libera FM"), "now the one played last");
    assert_eq!(play_command(&click(&mut state, find(&text, "▶ Play"), now)), Some("Onda Libera FM"));

    // Without any: how to get some. In a narrow window, as many rows as there are.
    let welcome = |favorites| {
        let mut state = State::new(0.6, true, favorites, vec![station("Radio Paradise")]);
        state.start();
        state.on_index(sample_index());
        state
    };
    assert!(screen(&mut welcome(Vec::new()), 122, 40).contains("Nothing here yet."));
    let many = (1..=6).map(|n| station(&format!("A Long Station Name {n}"))).collect();
    let narrow = screen(&mut welcome(many), 60, 40);
    println!("{narrow}");
    assert!(narrow.contains("1 A Long Station Name 1") && narrow.contains("6 A Long Station Name 6"), "{narrow}");
}

#[test]
fn likes_songs_with_a_click() {
    let mut state = browsing();
    playing(&mut state);
    state.message = None;
    let now = Instant::now();
    let text = screen(&mut state, 130, 40);
    assert_eq!(click(&mut state, find(&text, "♡"), now), vec![Command::SaveLiked]);
    let text = screen(&mut state, 130, 40);
    assert!(text.contains("♪ Clinic - Energies  ♥"), "{text}");
    let top = text.lines().find(|line| line.contains("▲ Top stations")).unwrap();
    let shown = state.index.as_ref().unwrap().count(state.streams());
    assert!(
        top.split("▲ Top stations").nth(1).unwrap().trim_start().starts_with(&format!("{shown} ")),
        "a count, like the others: {top}"
    );

    // Played, ticked "liked only": the heart, the song and where you heard it.
    click(&mut state, find(&text, "liked only"), now);
    assert!(state.lists.boxes[PLAYED].source.is_liked());
    let text = screen(&mut state, 130, 40);
    println!("{text}");
    assert!(text.contains("[x] liked only"), "{text}");
    let (x, y) = find(&text, "♥ Clinic - Energies");
    assert!(text.lines().nth(usize::from(y)).unwrap().contains("Berlin Jazz"), "the station");
    click(&mut state, (x + 4, y), now);
    click(&mut state, (x + 4, y), now);
    assert!(matches!(state.popup, Some(Popup::SongMenu(_))), "a double-click asks where to look it up");
    let menu = screen(&mut state, 130, 40);
    println!("{menu}");
    assert!(menu.contains("Look the song up on") && menu.contains("Clinic - Energies"), "{menu}");
    for service in Service::ALL {
        assert!(menu.contains(&format!("{} {}", service.key(), service.name())), "{menu}");
    }
    let youtube = vec![Command::Run(Job::OpenSong { service: Service::YouTube, query: "Clinic Energies".into() })];
    assert_eq!(click(&mut state, find(&menu, "y YouTube"), now), youtube, "each service can be clicked");
    state.popup = Some(Popup::SongMenu("Clinic - Energies".into()));
    render(&mut state, 130, 40);
    assert_eq!(click(&mut state, (0, 0), now), vec![], "a click anywhere else closes it");
    assert!(state.popup.is_none());
    assert_eq!(click(&mut state, (x, y), now + DOUBLE_CLICK_GAP), vec![Command::SaveLiked], "the heart unlikes it");
    assert!(state.library.liked.is_empty());
}

#[test]
fn the_players_heart_likes_the_song_playing() {
    // The cursor on another song in the songs played: the heart beside the song
    // playing still likes the song playing, as the song beside it opens its menu.
    let mut state = framed_everywhere(browsing());
    playing(&mut state);
    state.on_engine(Event::Title("Air - Alpha Beta Gaga".into()));
    let now = Instant::now();
    render(&mut state, 132, 50);
    state.update(Action::Focus(Pane::Box(PLAYED)));
    state.on_key(key(KeyCode::Down), now);
    assert_eq!(state.lists.boxes[PLAYED].selected(), Some(1), "the cursor on Clinic - Energies");
    let text = screen(&mut state, 132, 50);
    let (x, y) = find(&text, "♪ Air - Alpha Beta Gaga");
    let heart = (x + "♪ Air - Alpha Beta Gaga  ".chars().count() as u16, y);
    assert_eq!(click(&mut state, heart, now), vec![Command::SaveLiked]);
    assert!(state.is_liked("Air - Alpha Beta Gaga") && !state.is_liked("Clinic - Energies"));
    assert!(screen(&mut state, 132, 50).contains("♪ Air - Alpha Beta Gaga  ♥"));
}

#[test]
fn the_mouse_does_everything_the_keys_do() {
    let mut state = browsing();
    let now = Instant::now();
    let later = now + DOUBLE_CLICK_GAP;
    // Into a genre and a country in a narrow window: the Library and Genres slide
    // out of view, and the first column's title is the way back.
    let (left, right) = (KeyCode::Char('h'), KeyCode::Char('l'));
    for code in [left, KeyCode::Up, KeyCode::Up, KeyCode::Up, KeyCode::Up, right, right, right] {
        state.on_key(key(code), now);
    }
    let text = screen(&mut state, 60, 30);
    println!("{text}");
    let deepest = state.focus();
    assert!(deepest >= 3 && !text.contains("╭ Library") && !text.contains("Library ›"), "{text}");
    // A title in the path goes back to that column.
    let hidden = state.view()[1].title.clone();
    let (x, y) = find(&text, &format!("‹ {hidden} › "));
    click(&mut state, (x + 3, y), later);
    assert_eq!(state.focus(), 1, "back to {hidden}");
    // ‹ goes back a column at a time.
    for _ in 1..deepest {
        state.on_key(key(right), now);
    }
    assert_eq!(state.focus(), deepest);
    let mut steps = 0;
    while state.focus() > 0 {
        let text = screen(&mut state, 60, 30);
        let focus = state.focus();
        click(&mut state, find(&text, "‹ "), later);
        assert!(state.focus() < focus, "{text}");
        steps += 1;
    }
    assert!(steps >= 1 && steps <= deepest);
    assert!(screen(&mut state, 60, 30).contains("Library"), "all the way back");

    // The hints at the bottom are buttons: the box's keys, then ? help.
    let text = screen(&mut state, 132, 30);
    let hints = text.lines().last().unwrap().to_string();
    assert!(hints.contains("· ? help ─") && !hints.contains("q quit") && !hints.contains("/ search"), "{hints}");
    click(&mut state, find(&text, "? help"), later);
    assert!(matches!(state.popup, Some(Popup::Help)), "? help");
    state.popup = None;
    // The search's box starts a search.
    click(&mut state, find(&text, "/ search stations"), later);
    assert!(state.search.active, "the search's box");
    state.on_key(key(KeyCode::Char('j')), later);
    state.on_key(key(KeyCode::Char('a')), later);
    let text = screen(&mut state, 132, 30);
    click(&mut state, find(&text, "⏎ done"), later);
    assert!(!state.search.active, "⏎ done");
    let text = screen(&mut state, 132, 30);
    click(&mut state, find(&text, "esc clears"), later);
    assert!(state.search.text.is_empty() && state.search.results.is_none(), "esc clears");
    assert_eq!(state.pane(), Pane::Box(MINE), "The playlist, where the results were");
    // → open in the Library, until a list of stations, which can be sorted.
    state.on_key(key(KeyCode::Char('a')), later);
    let mut text = screen(&mut state, 132, 30);
    for _ in 0..4 {
        if text.lines().last().unwrap().contains("s sort") {
            break;
        }
        let focus = state.focus();
        let (x, _) = find(text.lines().last().unwrap(), "→ open");
        click(&mut state, (x, 29), later);
        assert_eq!(state.focus(), focus + 1, "→ open");
        text = screen(&mut state, 132, 30);
    }
    let sort = state.lists.sort;
    click(&mut state, find(&text, "s sort"), later);
    assert_ne!(state.lists.sort, sort, "s sort");

    // In the help, every key is a button; the ones it shows the setting of keep it open.
    state.popup = Some(Popup::Help);
    let text = screen(&mut state, 132, 40);
    let theme = state.look.theme.name.clone();
    let (x, y) = find(&text, "theme: ");
    click(&mut state, (x, y), later);
    assert!(matches!(state.popup, Some(Popup::Help)) && state.look.theme.name != theme, "t theme, and the help stays");
    let text = screen(&mut state, 132, 40);
    let (x, y) = find(&text, "J K");
    click(&mut state, (x + 2, y), later);
    assert!(state.popup.is_none(), "other keys close it");
    state.popup = Some(Popup::Help);
    render(&mut state, 132, 40);
    click(&mut state, (0, 0), later);
    assert!(state.popup.is_none(), "so does a click anywhere else");
    state.popup = Some(Popup::Help);
    let text = screen(&mut state, 132, 40);
    let star = click(&mut state, find(&text, "star it on GitHub"), later);
    assert_eq!(star, vec![Command::Run(Job::OpenPage("https://github.com/vasilgen/termamp"))]);
    assert!(state.popup.is_none(), "you're in the browser now");

    // The ffmpeg popup's keys too.
    state.on_key(key(KeyCode::Char('/')), later);
    for ch in "ber".chars() {
        state.on_key(key(KeyCode::Char(ch)), later);
    }
    state.on_key(key(KeyCode::Enter), later);
    state.on_key(key(KeyCode::Enter), later);
    state.on_engine(Event::NeedsFfmpeg { format: "HLS".into() });
    state.on_ffmpeg(Ffmpeg::Missing("offline".into()));
    let text = screen(&mut state, 90, 30);
    assert!(text.contains("ffmpeg needed"), "{text}");
    if termamp_audio::download::available() {
        let again = click(&mut state, find(&text, "r try again"), later);
        assert_eq!(again, vec![Command::Run(Job::GetFfmpeg)]);
    } else {
        // No ffmpeg to download for this computer (Windows): where to get it instead.
        assert!(text.contains("Install it from"), "{text}");
    }
    click(&mut state, find(&text, "esc close"), later);
    assert!(state.popup.is_none());
}

#[test]
fn lights_up_what_the_pointer_is_over() {
    let mut state = browsing();
    let text = screen(&mut state, 132, 30);
    let accent = state.look.theme.accent;
    // A key hint at the bottom.
    let help = find(&text, "? help");
    assert!(state.on_pointer(ratatui::layout::Position::new(help.0 + 2, help.1)), "on a hint: draw again");
    let buffer = render(&mut state, 132, 30);
    assert!((help.0..help.0 + 6).all(|x| buffer[(x, help.1)].bg == accent), "the whole hint lights up");
    assert_ne!(buffer[(help.0 + 6, help.1)].bg, accent, "and nothing after it");
    assert!(!state.on_pointer(ratatui::layout::Position::new(help.0 + 3, help.1)), "still on it: nothing to draw");
    // A row of a list, not the selected one.
    let row = find(&text, "Kamakura");
    let (x, y) = (row.0, row.1 + 1);
    assert!(state.on_pointer(ratatui::layout::Position::new(x, y)));
    let buffer = render(&mut state, 132, 30);
    assert_eq!(buffer[(x, y)].bg, state.look.theme.selection_dim, "a faint bar on the row");
    // Nothing clickable: nothing lights up.
    assert!(state.on_pointer(ratatui::layout::Position::new(0, 0)));
    assert_eq!(state.hover(), None);
    // The volume: a faint bar under it. The globe's box: its border.
    playing(&mut state);
    render(&mut state, 132, 40);
    let volume = state.hits.volume;
    state.on_pointer(ratatui::layout::Position::new(volume.x + 1, volume.y));
    let buffer = render(&mut state, 132, 40);
    assert!(
        (volume.x..volume.right()).all(|x| buffer[(x, volume.y)].bg == state.look.theme.selection_dim),
        "a faint bar"
    );
    state.pointer = None;
    // In the help, its keys.
    state.popup = Some(Popup::Help);
    let text = screen(&mut state, 132, 40);
    let theme = find(&text, "theme: ");
    state.on_pointer(ratatui::layout::Position::new(theme.0, theme.1));
    let buffer = render(&mut state, 132, 40);
    assert_eq!(buffer[(theme.0, theme.1)].bg, accent, "the whole line of a key in the help");
}

#[test]
fn the_tags_stay_where_they_are_whatever_the_name() {
    let mut state = browsing();
    state.on_key(key(KeyCode::Enter), Instant::now()); // Berlin Jazz
    let station = state.player.now.as_ref().unwrap().station.clone();
    // The row its tags are on, and the one its name ends on, right over them.
    let mut rows = |name: &str, height: u16| {
        let renamed = Station { name: name.into(), tags: "bebop".into(), ..(*station).clone() };
        state.player.now.as_mut().unwrap().station = renamed.into();
        let text = screen(&mut state, 130, height);
        let left = |y: u16| text.lines().nth(usize::from(y)).unwrap().chars().skip(1).take(60).collect::<String>();
        let tags = (0..height).find(|&y| left(y).contains("bebop")).unwrap();
        (tags, left(tags - 1), left(tags - 4))
    };
    let blocks = |row: &str| row.contains(['▀', '▄', '█']);
    for height in [36, 44, 60] {
        let (tags, last, above) = rows("Jazz", height);
        assert!(blocks(&last) && !blocks(&above), "one line, right over the tags: {height} rows");
        let (two, last, above) = rows("Ambient Sleeping Pill", height);
        assert!(blocks(&last) && blocks(&above), "two lines: {height} rows");
        let (plain, last, _) = rows("Радио Тангра", height);
        assert!(last.contains("Радио Тангра"), "letters the font hasn't: {height} rows");
        assert_eq!((two, plain), (tags, tags), "{height} rows");
    }
}

#[test]
fn keeps_the_songs_played_and_stations_like_the_one_playing() {
    let mut state = framed_everywhere(browsing());
    let now = Instant::now();
    // Each new title goes in the songs played, newest first: not the same one again,
    // or the station's own name.
    state.on_key(key(KeyCode::Enter), now); // Berlin Jazz
    assert_eq!(state.on_engine(Event::Title("Clinic - Energies".into())), vec![Command::SavePlayed]);
    assert_eq!(state.on_engine(Event::Title("Clinic - Energies".into())), vec![], "the same one again");
    assert_eq!(state.on_engine(Event::Title("Berlin Jazz".into())), vec![], "the station's name");
    state.on_engine(Event::Title("Air - Alpha Beta Gaga".into()));
    assert_eq!(names(&state.lists.boxes[PLAYED]), ["Air - Alpha Beta Gaga", "Clinic - Energies"]);
    assert_eq!(names(&state.lists.boxes[SIMILAR]), ["Tokyo Jazz"], "it shares a tag");

    // A tall, wide window: the middle row, under the main one, two fifths of the
    // window, a third of the width each: Recent, Played, More like this.
    let text = screen(&mut state, 132, 50);
    println!("{text}");
    let (played_x, played_y) = find(&text, "╭ Played songs · 2");
    let (similar_x, similar_y) = find(&text, "╭ More like Berlin Jazz · 1");
    assert_eq!(find(&text, "╭ Recent stations · 1"), (0, 20), "{text}");
    assert_eq!((played_x, played_y, similar_x, similar_y), (44, 20, 88, 20), "{text}");
    assert!(
        text.lines().nth(usize::from(played_y) + 2).unwrap().contains("♡ 00:00 Air - Alpha Beta Gaga"),
        "the time it played, under a blank row"
    );

    // Tab goes top to bottom: from the lists round to the playlist, Recent, then the
    // songs played, where L likes the one under the cursor, not the one playing.
    for pane in [Pane::Box(MINE), Pane::Box(RECENT), Pane::Box(PLAYED)] {
        state.on_key(key(KeyCode::Tab), now);
        assert_eq!(state.pane(), pane);
    }
    state.on_key(key(KeyCode::Down), now);
    assert_eq!(state.on_key(key(KeyCode::Char('L')), now), vec![Command::SaveLiked]);
    assert!(state.is_liked("Clinic - Energies") && !state.is_liked("Air - Alpha Beta Gaga"));
    assert!(screen(&mut state, 132, 50).contains("♥ 00:00 Clinic - Energies"));
    // Tab again: the stations like the one playing. Enter plays one, and the box stays,
    // to try another; r brings stations like the one playing.
    state.on_key(key(KeyCode::Tab), now);
    assert_eq!(state.pane(), Pane::Box(SIMILAR));
    assert_eq!(play_command(&state.on_key(key(KeyCode::Enter), now)), Some("Tokyo Jazz"));
    assert_eq!(state.lists.boxes[SIMILAR].title, "More like Berlin Jazz");
    state.on_key(key(KeyCode::Char('r')), now);
    assert_eq!(
        (state.lists.boxes[SIMILAR].title.as_str(), names(&state.lists.boxes[SIMILAR])),
        ("More like Tokyo Jazz", vec!["Berlin Jazz".to_string()])
    );
    state.on_key(key(KeyCode::Esc), now);
    assert!(matches!(state.pane(), Pane::List(_)), "esc: back to the lists");

    // The mouse: the heart unlikes a song, a double-click opens the menu.
    render(&mut state, 132, 50);
    let area = state.hits.columns.iter().find(|(_, pane)| *pane == Pane::Box(PLAYED)).map(|&(area, _)| area).unwrap();
    assert_eq!(click(&mut state, (area.x, area.y + 1), now), vec![Command::SaveLiked]);
    assert!(!state.is_liked("Clinic - Energies") && state.pane() == Pane::Box(PLAYED));
    let later = now + Duration::from_secs(1);
    click(&mut state, (area.x + 10, area.y + 1), later);
    click(&mut state, (area.x + 10, area.y + 1), later);
    assert!(matches!(&state.popup, Some(Popup::SongMenu(title)) if title == "Clinic - Energies"));
    state.popup = None;

    // Short: no middle row, so Tab goes between the playlist and the lists.
    render(&mut state, 132, 30);
    assert!(matches!(state.pane(), Pane::List(_)), "the keys leave a box that's gone");
    state.on_key(key(KeyCode::Tab), now);
    assert_eq!(state.pane(), Pane::Box(MINE));
    state.on_key(key(KeyCode::Tab), now);
    assert!(matches!(state.pane(), Pane::List(_)));
    // Narrow: no middle row either; Recent is in the Library, where `i` goes.
    let narrow = screen(&mut state, 60, 50);
    println!("{narrow}");
    assert!(narrow.contains("╭ Playlist") && !narrow.contains("╭ Played") && !narrow.contains("More like"));
    state.on_key(key(KeyCode::Char('i')), now);
    assert_eq!(state.focused().map(|column| column.source.clone()), Some(Source::Section(Section::Recent)));
    assert!(screen(&mut state, 60, 50).contains("‹ Recent stations · "));
}

#[test]
fn a_song_is_in_played_once() {
    let mut state = browsing();
    let now = Instant::now();
    state.on_key(key(KeyCode::Enter), now); // Berlin Jazz
    state.on_engine(Event::Title("Clinic - Energies".into()));
    state.on_key(key(KeyCode::Down), now);
    state.on_key(key(KeyCode::Enter), now); // Kamakura Wave
    state.on_engine(Event::Title("Air - Alpha Beta Gaga".into()));
    // Quickly back: the station still plays the same song.
    state.on_key(key(KeyCode::Up), now);
    state.on_key(key(KeyCode::Enter), now);
    assert_eq!(state.player.now.as_ref().unwrap().station.name, "Berlin Jazz");
    assert_eq!(state.on_engine(Event::Title("Clinic - Energies".into())), vec![Command::SavePlayed]);
    assert_eq!(
        names(&state.lists.boxes[PLAYED]),
        ["Clinic - Energies", "Air - Alpha Beta Gaga"],
        "it moves up, not in twice"
    );
    // On top already: nothing changes, whatever the station or the case.
    assert_eq!(state.on_engine(Event::Title("CLINIC - ENERGIES".into())), vec![]);
    assert_eq!(state.library.played.len(), 2);
}

#[test]
fn long_text_in_a_list_ends_in_an_ellipsis() {
    let mut state = framed_everywhere(browsing());
    let now = Instant::now();
    state.on_key(key(KeyCode::Enter), now); // Berlin Jazz
    let song = "Sammy Hagar - Your Love Is Driving Me Crazy (Live at the Fillmore, 1982)";
    state.on_engine(Event::Title(song.into()));
    let text = screen(&mut state, 132, 40);
    println!("{text}");
    let row = text.lines().find(|line| line.contains("Sammy Hagar")).unwrap();
    assert!(!row.contains("Fillmore, 1982)"), "too long for the Played box: {row}");
    let shown = row.split("Sammy Hagar").nth(1).unwrap();
    assert!(shown.split('│').next().unwrap().trim_end().ends_with('…'), "cut with a sign: {row}");
    // The station it played on, in its own column, cut the same way.
    assert!(row.contains("Berlin Jazz"), "{row}");
}

#[test]
fn a_tag_under_the_name_lists_its_stations() {
    let mut state = browsing();
    let now = Instant::now();
    state.on_key(key(KeyCode::Enter), now); // Berlin Jazz, tagged jazz
    render(&mut state, 130, 40);
    let tag = state
        .hits
        .buttons
        .iter()
        .find(|(_, action)| matches!(action, Action::SearchTag(0)))
        .map(|&(area, _)| area)
        .unwrap();
    assert_eq!(tag.width, 4, "just the word");
    click(&mut state, (tag.x + 1, tag.y), now);
    let text = screen(&mut state, 130, 40);
    println!("{text}");
    assert_eq!(state.search.text, "#jazz", "as if you'd searched it");
    assert_eq!(names(state.column(Pane::Box(MINE)).unwrap()), ["Berlin Jazz", "Tokyo Jazz"], "in the playlist's box");
    state.on_key(key(KeyCode::Esc), now);
    assert!(state.search.results.is_none() && state.search.text.is_empty(), "esc goes back");
}

#[test]
fn a_very_narrow_window_gives_the_volume_a_row() {
    let mut state = framed_everywhere(browsing());
    state.on_key(key(KeyCode::Enter), Instant::now());
    let text = screen(&mut state, 48, 40);
    println!("{text}");
    let (_, buttons) = find(&text, "‹‹");
    let (_, row) = find(&text, "vol ");
    assert!(
        row > buttons && !text.lines().nth(usize::from(buttons)).unwrap().contains("vol"),
        "under the buttons, not beside them"
    );
    let inner = 48 - 1 - 2 * panel_padding(48);
    assert_eq!(state.hits.volume.width + VOLUME_LABEL, inner, "the player's whole width");
    // Any wider, half of a wide window too: beside the buttons.
    for width in [60, 100, 132] {
        let text = screen(&mut state, width, 40);
        assert!(text.lines().any(|line| line.contains("‹‹") && line.contains("vol ")), "{text}");
    }
}

#[test]
fn help_fits_narrow_windows() {
    let mut state = browsing();
    state.on_key(key(KeyCode::Char('?')), Instant::now());
    let text = screen(&mut state, 60, 51);
    println!("{text}");
    assert!(find(&text, "Browse").1 > find(&text, "Mouse").1, "one column");
    assert!(text.contains("open-meteo.com") && !text.contains("Help termamp"));
    let tall = screen(&mut state, 60, 55);
    assert!(tall.contains("Mouse") && tall.contains("*         star it on GitHub"), "{tall}");
    // Short too: the mouse notes make way, then the credits; every key stays.
    let short = screen(&mut state, 60, 40);
    println!("{short}");
    assert!(!short.contains("Mouse") && short.contains("theme: ") && short.contains("q         quit"), "{short}");
    assert!(short.contains("esc close"));
    // In two columns, a terminal of 80 by 30 holds all of it.
    let wide = screen(&mut state, 80, 30);
    for part in ["!         report a problem", "*         star it on GitHub", "OpenStreetMap contributors", "esc close"]
    {
        assert!(wide.contains(part), "{part} in {wide}");
    }
    let report = click(&mut state, find(&wide, "report a problem"), Instant::now());
    assert!(matches!(report[..], [Command::Run(Job::OpenPage(_))]), "a click does what the key does: {report:?}");
}

#[test]
fn draws_the_ffmpeg_popup() {
    let mut state = loaded();
    state.player.ffmpeg = Ffmpeg::Missing("not installed".into());
    state.on_key(key(KeyCode::Down), Instant::now());
    state.on_key(key(KeyCode::Enter), Instant::now());
    state.on_engine(Event::NeedsFfmpeg { format: "HLS".into() });
    state.on_ffmpeg(Ffmpeg::Downloading(40));
    let text = screen(&mut state, 90, 16);
    println!("{text}");
    assert!(text.contains("ffmpeg needed"));
    assert!(text.contains("b streams HLS"));
    assert!(text.contains("Downloading it: 40%"));
    assert!(!text.contains("try again"), "nothing to try yet");
}

/// The code drawn on screen, read back square by square as a phone would: in the
/// theme's colours, two rows of the code to a line, with a light margin.
fn read_qr(buffer: &Buffer, (dark, light): (Color, Color)) -> Vec<Vec<bool>> {
    let area = buffer.area;
    let ours = |color: Color| color == dark || color == light;
    let cells: Vec<(u16, u16)> = (area.top()..area.bottom())
        .flat_map(|y| (area.left()..area.right()).map(move |x| (x, y)))
        .filter(|&(x, y)| buffer[(x, y)].symbol() == "▀" && ours(buffer[(x, y)].fg) && ours(buffer[(x, y)].bg))
        .collect();
    let Some(&(left, top)) = cells.first() else { return Vec::new() };
    let size = cells.iter().filter(|&&(_, y)| y == top).count();
    assert_eq!(cells.len(), size * size.div_ceil(2), "a square code and its margin");
    (2..size - 2)
        .map(|y| {
            (2..size - 2)
                .map(|x| {
                    let cell = &buffer[(left + x as u16, top + (y / 2) as u16)];
                    (if y % 2 == 0 { cell.fg } else { cell.bg }) == dark
                })
                .collect()
        })
        .collect()
}

/// What a link's QR code should look like, square by square.
fn qr_of(link: &str) -> Vec<Vec<bool>> {
    let code = qrcode::QrCode::with_error_correction_level(link, qrcode::EcLevel::L).unwrap();
    (0..code.width()).map(|y| (0..code.width()).map(|x| code[(x, y)] == qrcode::Color::Dark).collect()).collect()
}

#[test]
fn picks_stations_from_the_playlist_for_a_qr_code() {
    let now = Instant::now();
    let id = |n: usize| format!("d1a54d2e-623e-4970-ab11-{n:012}");
    let link = |numbers: &[usize]| {
        let ids: Vec<String> = numbers.iter().map(|&n| id(n)).collect();
        termamp_app::share::session_link("classic", ids.iter().map(String::as_str)) // the theme you start with
    };

    // An empty playlist: nothing to share.
    let mut state = browsing();
    state.on_key(key(KeyCode::Char('c')), now);
    assert!(state.popup.is_none());
    assert!(state.message.as_ref().is_some_and(|(message, _)| message.contains("playlist is empty")));

    // The playlist: the first five ticked, the code says them, in your order.
    let favorites = (1..=12).map(|n| Station {
        stationuuid: id(n),
        url_resolved: if n == 3 { "http://plain.example/live".into() } else { "https://safe.example/live".into() },
        ..station(&format!("Favorite {n}"))
    });
    let mut state = State::new(0.6, true, favorites.collect(), Vec::new());
    state.start();
    let text = screen(&mut state, 132, 44);
    click(&mut state, find(&text, "c share"), now); // the playlist's hint, as if pressed
    assert!(matches!(state.popup, Some(Popup::Qr(_))), "{text}");
    let colours = state.look.theme.qr_colours();
    let buffer = render(&mut state, 132, 44);
    let text = text_of(&buffer);
    println!("{text}");
    assert!(text.contains("Listen on your phone") && text.contains("Tick up to 5 · 5 ticked"), "{text}");
    assert!(
        text.contains("Scan it with your phone's camera.") && text.contains(&link(&[1, 2, 3, 4, 5])[..80]),
        "{text}"
    );
    assert_eq!(read_qr(&buffer, colours), qr_of(&link(&[1, 2, 3, 4, 5])));
    assert!(text.contains("▌ ✓ ▶ Favorite 1") && text.contains("  · ▶ Favorite 6"), "the cursor, ticks, marks");
    assert!(text.contains("✓ ↗ Favorite 3") && text.contains("↗ plain http: may open in a new tab"), "{text}");
    let (code_left, _) = find(&text, "▀");
    let (list_left, list_top) = find(&text, "▶ Favorite 1");
    assert!(list_left > code_left + 40, "the playlist beside the code");

    // A sixth is refused; space unticks the one under the cursor, and the code follows.
    state.on_key(key(KeyCode::End), now);
    state.on_key(key(KeyCode::Char(' ')), now);
    let text = screen(&mut state, 132, 44);
    assert!(text.contains("5 at most: untick one first.") && text.contains("5 ticked"), "{text}");
    state.on_key(key(KeyCode::Home), now);
    state.on_key(key(KeyCode::Char(' ')), now);
    let buffer = render(&mut state, 132, 44);
    assert!(text_of(&buffer).contains("4 ticked"));
    assert_eq!(read_qr(&buffer, colours), qr_of(&link(&[2, 3, 4, 5])));
    assert_eq!(find(&text_of(&buffer), "▶ Favorite 1"), (list_left, list_top), "the picker keeps its place");

    // A click ticks; the keys at the bottom can be clicked too.
    click(&mut state, find(&text_of(&buffer), "Favorite 12"), now);
    let buffer = render(&mut state, 132, 44);
    assert_eq!(read_qr(&buffer, colours), qr_of(&link(&[2, 3, 4, 5, 12])), "{}", text_of(&buffer));
    click(&mut state, find(&text_of(&buffer), "Favorite 2"), now);
    click(&mut state, find(&text_of(&buffer), "Favorite 3"), now);
    click(&mut state, find(&text_of(&buffer), "Favorite 4"), now);
    click(&mut state, find(&text_of(&buffer), "Favorite 5"), now);
    click(&mut state, find(&text_of(&buffer), "Favorite 12"), now);
    let text = screen(&mut state, 132, 44);
    assert!(text.contains("Tick a station to share it.") && !text.contains("▀"), "none ticked: no code\n{text}");

    // Narrow: the playlist under the code, scrolled to the cursor (on the last click).
    state.on_key(key(KeyCode::Char(' ')), now);
    let text = screen(&mut state, 70, 44);
    println!("{text}");
    assert!(find(&text, "Tick up to 5 · 1 ticked").1 > find(&text, "▀").1, "{text}");
    assert!(text.contains("▌ ✓ ▶ Favorite 12") && !text.contains("▶ Favorite 2"), "{text}");
    state.on_key(key(KeyCode::Home), now);
    let text = screen(&mut state, 70, 44);
    assert!(text.contains("▌ · ▶ Favorite 1") && !text.contains("Favorite 12"), "{text}");

    // Too small for the code: the list still works, and a note says why.
    let text = screen(&mut state, 60, 16);
    println!("{text}");
    assert!(text.contains("Make the window bigger") && text.contains("▌ · ▶ Favorite 1"), "{text}");

    // Esc closes it, and so does a click outside the stations and the keys.
    state.on_key(key(KeyCode::Esc), now);
    assert!(state.popup.is_none());
    state.on_key(key(KeyCode::Char('c')), now);
    screen(&mut state, 132, 44);
    click(&mut state, (1, 1), now);
    assert!(state.popup.is_none());

    // The theme goes along, so the phone's player wears the same colours.
    state.on_key(key(KeyCode::Char('t')), now);
    state.on_key(key(KeyCode::Char('c')), now);
    let text = screen(&mut state, 132, 44);
    let theme = state.look.theme.base();
    assert_ne!(theme, "phosphor");
    assert!(text.contains(&format!("https://termamp.com/session#{theme}.")), "{text}");
}

#[test]
fn popups_fit_the_smallest_windows() {
    for code in ['c', '?', 'o'] {
        let mut state = loaded();
        state.toggle_favorite(std::sync::Arc::new(station("a")));
        playing(&mut state);
        state.on_key(key(KeyCode::Char(code)), Instant::now());
        assert!(state.modal(), "{code}");
        for (width, height) in (1..12).flat_map(|width| [1, 5, 34].map(|height| (width, height))) {
            render(&mut state, width, height); // it doesn't crash
        }
    }
}

#[test]
fn a_long_search_shows_its_end_as_you_type() {
    let mut state = loaded();
    state.search.active = true;
    state.search.text = "the longest search anyone ever typed, with 日本語 in it, and its end".into();
    for (width, height) in [(213, 66), (120, 40), (40, 24), (40, 12)] {
        let text = screen(&mut state, width, height);
        assert!(text.contains("and its end▏"), "{width}x{height}:\n{text}");
    }
}

#[test]
fn a_station_that_wont_play_turns_the_dot_red() {
    let mut state = browsing();
    playing(&mut state);
    let dot = |state: &mut State| {
        let buffer = render(state, 110, 40);
        let at = find(&text_of(&buffer), "◉");
        buffer[at].fg
    };
    let playing = dot(&mut state);
    state.on_engine(Event::Failed("http status: 404".into()));
    let error = state.look.theme.error;
    assert!(dot(&mut state) == error && playing != error);
}

#[test]
fn a_search_says_when_there_are_more_than_it_shows() {
    let mut state = loaded();
    let many = (0..700).map(|i| Station { clickcount: i, ..station(&format!("Radio {i}")) }).collect();
    state.on_index(Index::build(many, Genres::builtin(), 0));
    state.search.text = "radio".into();
    state.search();
    let text = screen(&mut state, 130, 40);
    assert!(text.contains("500+ found") && text.contains("“radio” · 500+"), "{text}");
    state.search.text = "zzzz".into();
    state.search();
    let text = screen(&mut state, 130, 40);
    assert!(text.contains("0 found") && text.contains("letters, or a tag: #jazz."), "{text}");
    state.search.text = "#zzzz".into();
    state.search();
    assert!(state.search.results.as_ref().unwrap().empty.contains("Without the #"), "a tag: its name instead");
}

#[test]
fn the_help_has_the_windows_own_keys() {
    let mut state = browsing();
    state.on_key(key(KeyCode::Char('?')), Instant::now());
    assert!(!screen(&mut state, 130, 40).contains("text size"), "a terminal's text is its own");
    state.pixels = Some(Pixels::Window { aspect: 2.0 });
    let text = screen(&mut state, 130, 40);
    assert!(text.contains(" + −") && text.contains("text size, 0: default"), "{text}");
}

#[test]
fn the_searchs_hint_is_never_cut() {
    let mut state = browsing();
    for width in 34..160 {
        let text = screen(&mut state, width, 40);
        assert!(text.contains("#tag for tags") || !text.contains("#tag for"), "{width}: {text}");
    }
}

#[test]
fn the_helps_columns_stay_apart() {
    let mut state = browsing();
    state.on_key(key(KeyCode::Char('?')), Instant::now());
    let text = screen(&mut state, 80, 40);
    let line = text.lines().find(|line| line.contains("a tag under the name")).unwrap();
    println!("{text}");
    for (left, right) in
        [("open in Spotify, YouTube…", "best stream only: off"), ("click a key, here or at the bottom", "│")]
    {
        assert!(text.lines().any(|line| line.contains(left)), "{left} is whole");
        assert!(text.contains(right), "{right} is whole");
    }
    assert!(line.contains("its stations  "), "two columns of space at the least: {line}");
}
