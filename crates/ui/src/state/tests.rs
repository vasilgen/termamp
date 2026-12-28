use std::sync::Arc;

use ratatui::crossterm::event::{KeyEvent, KeyModifiers};
use termamp_app::places::{WEATHER_FOR, WEATHER_RETRY};
use termamp_audio::Event;
use termamp_core::genres::Genres;
use termamp_core::index::Location;
use termamp_core::weather::{Place, Units, Weather};

use super::*;
use termamp_app::jobs::Service;

use crate::lists::browse::{Column, Entries, Sort};
use crate::player::equalizer;
use crate::search::state::{LOCAL_SEARCH_DELAY, ONLINE_SEARCH_DELAY};
use crate::settings::Settings;
use crate::theme::{Depth, Palette};

pub fn key(code: KeyCode) -> KeyEvent {
    KeyEvent::new(code, KeyModifiers::NONE)
}

pub fn station(name: &str) -> Station {
    Station { stationuuid: name.into(), name: name.into(), codec: "MP3".into(), ..Default::default() }
}

pub fn place(name: &str, cc: &str, tags: &str, clicks: i64) -> Station {
    Station {
        countrycode: cc.into(),
        country: match cc {
            "JP" => "Japan".into(),
            "DE" => "Germany".into(),
            _ => "France".into(),
        },
        tags: tags.into(),
        clickcount: clicks,
        bitrate: clicks as u32,
        ..station(name)
    }
}

pub fn sample_index() -> Index {
    Index::build(
        vec![
            place("Berlin Jazz", "DE", "jazz", 90),
            place("Kamakura Wave", "JP", "ambient", 70),
            place("Tokyo Jazz", "JP", "jazz", 50),
            place("Paris Pop", "FR", "pop", 30),
        ],
        Genres::builtin(),
        0,
    )
}

/// Started with no favorites and no saved station list; the online top list has arrived.
pub fn loaded() -> State {
    let mut state = State::new(0.6, true, Vec::new(), Vec::new());
    state.start();
    let Command::Run(Job::Search { generation, .. }) = state.on_index_progress(0).remove(0) else { panic!() };
    on_top_stations(&mut state);
    state.on_results(generation, Ok(vec![station("a"), station("b"), station("c")]));
    state
}

/// The tests browse Top stations; the Library opens on Genres.
pub fn on_top_stations(state: &mut State) {
    state.select(0, Section::ALL.iter().position(|&section| section == Section::Top).unwrap());
}

pub fn names(column: &Column) -> Vec<String> {
    match &column.entries {
        Entries::Stations(stations) => stations.iter().map(|s| s.name.clone()).collect(),
        Entries::Menu(items) => items.iter().map(|i| i.label.clone()).collect(),
        Entries::Songs(songs) => songs.iter().map(|s| s.title.clone()).collect(),
    }
}

pub fn play_command(commands: &[Command]) -> Option<&str> {
    commands.iter().find_map(|command| match command {
        Command::Play(station) => Some(station.name.as_str()),
        _ => None,
    })
}

/// What the screen tells the state after drawing: which boxes are on it.
fn all_boxes_shown(state: &mut State) {
    state.hits.columns = [MINE, PLAYED, SIMILAR].map(|i| (Default::default(), Pane::Box(i))).to_vec();
}

#[test]
fn n_and_p_go_through_my_stations_from_anywhere() {
    let mut state = loaded();
    state.on_index(sample_index());
    all_boxes_shown(&mut state);
    let now = Instant::now();
    assert!(state.on_key(key(KeyCode::Char('n')), now).is_empty(), "none of yours yet");
    assert!(state.message.as_ref().unwrap().0.contains("with f"));
    let top: Vec<String> = names(state.focused().unwrap());
    state.on_key(key(KeyCode::Char('f')), now); // the first two of Top stations
    state.on_key(key(KeyCode::Down), now);
    state.on_key(key(KeyCode::Char('f')), now);
    state.on_key(key(KeyCode::Down), now);
    let play = |state: &mut State, ch| play_command(&state.on_key(key(KeyCode::Char(ch)), now)).map(str::to_string);
    assert_eq!(play_command(&state.on_key(key(KeyCode::Enter), now)), Some(top[2].as_str()), "not one of yours");
    assert_eq!(play(&mut state, 'p'), Some(top[1].clone()), "from one that isn't: p plays the last");
    assert_eq!(play(&mut state, 'n'), Some(top[0].clone()), "round from the end to the start");
    assert_eq!(play(&mut state, 'n'), Some(top[1].clone()));
    assert_eq!(state.selected_station().map(|s| s.name.clone()), Some(top[2].clone()), "the lists' cursor stays");
    assert_eq!(play_command(&state.on_key(key(KeyCode::Enter), now)), Some(top[2].as_str()));
    assert_eq!(play(&mut state, 'n'), Some(top[0].clone()), "from one that isn't: n plays the first");

    // The playlist's cursor follows.
    state.on_key(key(KeyCode::Char('y')), now);
    assert_eq!(state.pane(), Pane::Box(MINE));
    assert_eq!(play(&mut state, 'n'), Some(top[1].clone()));
    assert_eq!(state.selected_station().map(|s| s.name.clone()), Some(top[1].clone()), "the cursor follows");
    assert_eq!(play(&mut state, '1'), Some(top[0].clone()));
    assert_eq!(state.selected_station().map(|s| s.name.clone()), Some(top[0].clone()), "and for 1–9");

    // In the playlist, ← and → do the same; elsewhere they move between columns.
    let arrow = |state: &mut State, code| play_command(&state.on_key(key(code), now)).map(str::to_string);
    assert_eq!(arrow(&mut state, KeyCode::Right), Some(top[1].clone()));
    assert_eq!(arrow(&mut state, KeyCode::Left), Some(top[0].clone()));
    state.on_key(key(KeyCode::Char('a')), now);
    assert_eq!(arrow(&mut state, KeyCode::Right), None, "a column, not a station");
}

#[test]
fn letters_give_the_boxes_the_keys() {
    let mut state = State::new(0.6, true, vec![station("x"), station("y")], Vec::new());
    state.start();
    all_boxes_shown(&mut state);
    let now = Instant::now();
    for (letter, source) in [
        ('a', Source::Library),
        ('d', Source::Played),
        ('r', Source::Similar),
        ('y', Source::Section(Section::Favorites)),
    ] {
        assert_eq!(source.key(), Some(letter), "the letter underlined in its title");
        state.on_key(key(KeyCode::Char(letter)), now);
        assert_eq!(state.focused().unwrap().source, source, "{letter}");
    }
    assert_eq!(state.selected_station().unwrap().name, "x", "The playlist, as on start");

    // A search's results show in the playlist's box, which has the keys; esc clears it,
    // and the playlist is back.
    state.on_index(sample_index());
    state.on_key(key(KeyCode::Char('/')), now);
    "jazz".chars().for_each(|ch| _ = state.on_key(key(KeyCode::Char(ch)), now));
    state.on_key(key(KeyCode::Enter), now);
    assert_eq!(state.pane(), Pane::Box(MINE));
    assert_eq!(names(state.focused().unwrap()), ["Berlin Jazz", "Tokyo Jazz"]);
    state.on_key(key(KeyCode::Char('a')), now);
    assert_eq!(state.focused().unwrap().source, Source::Library, "the lists stay as they were");
    state.on_key(key(KeyCode::Esc), now);
    assert!(state.search.results.is_none() && state.search.text.is_empty());
    assert_eq!(names(state.column(Pane::Box(MINE)).unwrap()), ["x", "y"]);
}

#[test]
fn more_like_this_stays_while_you_try_its_stations() {
    let mut state = State::new(0.6, true, Vec::new(), Vec::new());
    state.start();
    on_top_stations(&mut state);
    state.on_index(sample_index());
    all_boxes_shown(&mut state);
    let now = Instant::now();
    assert_eq!(play_command(&state.on_key(key(KeyCode::Enter), now)), Some("Berlin Jazz"), "the first of Top stations");
    let like_berlin = state.lists.boxes[SIMILAR].title.clone();
    assert_eq!(names(&state.lists.boxes[SIMILAR])[0], "Tokyo Jazz");
    state.on_key(key(KeyCode::Char('r')), now);
    assert_eq!(play_command(&state.on_key(key(KeyCode::Enter), now)), Some("Tokyo Jazz"));
    assert_eq!(state.lists.boxes[SIMILAR].title, like_berlin, "it stays while you're in it");
    state.on_key(key(KeyCode::Char('r')), now);
    assert_eq!(state.lists.boxes[SIMILAR].title, "More like Tokyo Jazz", "r again: like the one playing");
    assert_eq!(state.pane(), Pane::Box(SIMILAR));

    // Played from anywhere else, it follows.
    state.on_key(key(KeyCode::Char('a')), now);
    state.on_key(key(KeyCode::Right), now);
    state.on_key(key(KeyCode::Down), now);
    assert_eq!(play_command(&state.on_key(key(KeyCode::Enter), now)), Some("Kamakura Wave"));
    assert_eq!(state.lists.boxes[SIMILAR].title, "More like Kamakura Wave");
}

#[test]
fn plays_the_selected_station() {
    let mut state = loaded();
    let now = Instant::now();
    state.on_key(key(KeyCode::Down), now);
    assert_eq!(play_command(&state.on_key(key(KeyCode::Enter), now)), Some("b"));
    assert_eq!(state.on_key(key(KeyCode::Char(' ')), now), vec![Command::Stop]);
    assert_eq!(play_command(&state.on_key(key(KeyCode::Char(' ')), now)), Some("b"));
    assert_eq!(state.library.recent.len(), 1, "played twice, listed once");
}

#[test]
fn starts_on_my_stations_when_there_are_some() {
    let mut state = State::new(0.6, true, vec![station("fav")], Vec::new());
    state.start();
    assert_eq!(state.pane(), Pane::Box(MINE));
    assert_eq!(state.selected_station().unwrap().name, "fav");
    assert_eq!(state.lists.columns[1].source, Source::Section(Section::Genres), "the lists below: Genres");
    let mut state = State::new(0.6, true, vec![station("fav")], vec![station("played")]);
    state.start();
    assert_eq!(state.lists.columns[1].source, Source::Section(Section::Genres), "Recent has a box of its own");
    assert_eq!(state.lists.boxes[RECENT].len(), 1);
}

#[test]
fn right_goes_into_the_first_genre_after_the_start() {
    // With the keys on Genres (no stations of your own), and coming from the Library.
    for keys in [&[][..], &[KeyCode::Char('a'), KeyCode::Right]] {
        let mut state = State::new(0.6, true, Vec::new(), Vec::new());
        state.start();
        state.on_index(sample_index());
        let now = Instant::now();
        assert_eq!(state.view().len(), 2, "the Library and Genres, side by side");
        keys.iter().for_each(|&code| _ = state.on_key(key(code), now));
        assert_eq!(state.focused().unwrap().source, Source::Section(Section::Genres));
        let first = state.focused().unwrap().selected_item().unwrap().opens.clone();
        state.on_key(key(KeyCode::Right), now);
        assert_eq!(state.focused().unwrap().source, first, "→ goes into the first genre");
    }
}

#[test]
fn asks_for_top_stations_only_without_a_saved_list() {
    let asks = |commands: Vec<Command>| commands.iter().any(|c| matches!(c, Command::Run(Job::Search { .. })));
    let mut state = State::new(0.6, true, Vec::new(), Vec::new());
    assert!(!asks(state.start()), "the saved list is still to load");
    assert!(!asks(state.on_done(Done::Index(Box::new(sample_index())))), "it has them");
    assert!(!asks(state.on_done(Done::IndexProgress(0))), "nor while a week-old one is renewed");

    let mut state = State::new(0.6, true, Vec::new(), Vec::new());
    state.start();
    assert!(asks(state.on_done(Done::IndexProgress(0))), "no saved list: something to play meanwhile");
    assert!(!asks(state.on_done(Done::IndexProgress(20_000))), "once");
}

#[test]
fn adds_removes_and_restores_favorites() {
    let mut state = loaded();
    let now = Instant::now();
    assert_eq!(state.on_key(key(KeyCode::Char('f')), now), vec![Command::SaveFavorites]);
    assert!(state.is_favorite("a"));
    assert_eq!(names(&state.lists.boxes[MINE]), ["a"], "The playlist's box follows");

    state.on_key(key(KeyCode::Char('f')), now);
    assert!(!state.is_favorite("a"));
    state.on_key(key(KeyCode::Char('u')), now);
    assert!(state.is_favorite("a"), "undo brings it back");

    assert_eq!(play_command(&state.on_key(key(KeyCode::Char('1')), now)), Some("a"), "1 plays favorite #1");
    assert!(play_command(&state.on_key(key(KeyCode::Char('2')), now)).is_none());
}

#[test]
fn reorders_favorites() {
    let mut state = State::new(0.6, true, vec![station("x"), station("y"), station("z")], Vec::new());
    state.start();
    let now = Instant::now();
    assert_eq!(state.on_key(key(KeyCode::Char('J')), now), vec![Command::SaveFavorites]);
    assert_eq!(names(&state.lists.boxes[MINE]), ["y", "x", "z"]);
    assert_eq!(state.selected_station().unwrap().name, "x", "the cursor moves with it");
    state.on_key(KeyEvent::new(KeyCode::Down, KeyModifiers::SHIFT), now);
    assert_eq!(names(&state.lists.boxes[MINE]), ["y", "z", "x"]);
    state.on_key(key(KeyCode::Char('J')), now);
    assert_eq!(names(&state.lists.boxes[MINE]), ["y", "z", "x"], "already last");
}

#[test]
fn browses_countries_then_genres() {
    let mut state = loaded();
    state.on_index(sample_index());
    let now = Instant::now();
    state.on_key(key(KeyCode::Char('a')), now); // into Library, on Top stations
    state.on_key(key(KeyCode::Up), now); // Countries, just above Top stations
    assert_eq!(names(&state.lists.columns[1]), ["France", "Germany", "Japan"]);
    state.on_key(key(KeyCode::Enter), now);
    state.on_key(key(KeyCode::End), now); // Japan
    assert_eq!(names(&state.lists.columns[2]), ["All stations", "Jazz", "Ambient & Chill"]);
    state.on_key(key(KeyCode::Char('l')), now);
    state.on_key(key(KeyCode::Down), now); // Jazz
    assert_eq!(state.lists.columns[3].title, "Jazz · Japan");
    assert_eq!(names(&state.lists.columns[3]), ["Tokyo Jazz"]);
    state.on_key(key(KeyCode::Char('l')), now);
    assert_eq!(play_command(&state.on_key(key(KeyCode::Enter), now)), Some("Tokyo Jazz"));

    // Moving up a column replaces what's to its right.
    state.on_key(key(KeyCode::Char('h')), now);
    state.on_key(key(KeyCode::Char('h')), now);
    state.on_key(key(KeyCode::Up), now); // Germany
    assert_eq!(state.lists.columns.len(), 3);
    assert_eq!(names(&state.lists.columns[2]), ["All stations", "Jazz"]);

    // Genres → Jazz → the countries that have jazz → their stations.
    state.on_key(key(KeyCode::Char('h')), now);
    state.on_key(key(KeyCode::Up), now); // Genres, just above Countries
    state.on_key(key(KeyCode::Char('l')), now);
    assert_eq!(names(&state.lists.columns[1]), ["Pop", "Jazz", "Ambient & Chill"]);
    state.on_key(key(KeyCode::Down), now); // Jazz
    assert_eq!(state.lists.columns[2].title, "Jazz by country");
    assert_eq!(names(&state.lists.columns[2]), ["All countries", "Germany", "Japan"]);
    state.on_key(key(KeyCode::Char('l')), now);
    assert_eq!(names(&state.lists.columns[3]), ["Berlin Jazz", "Tokyo Jazz"]);
}

#[test]
fn sorts_station_lists() {
    let mut state = loaded();
    state.on_index(sample_index());
    let now = Instant::now();
    assert_eq!(names(&state.lists.columns[1])[0], "Berlin Jazz");
    state.on_key(key(KeyCode::Char('s')), now);
    assert_eq!(names(&state.lists.columns[1]), ["Berlin Jazz", "Kamakura Wave", "Paris Pop", "Tokyo Jazz"]);
    state.on_key(key(KeyCode::Char('s')), now);
    assert_eq!(state.lists.sort, Sort::Quality);
}

#[test]
fn shows_the_best_stream_of_each_station() {
    let mut state = loaded();
    let stream =
        |name: &str, codec: &str, bitrate| Station { codec: codec.into(), bitrate, ..place(name, "DE", "jazz", 10) };
    state.on_index(Index::build(
        vec![
            stream("Jazz (128k MP3)", "MP3", 128),
            stream("Jazz (64k AAC)", "AAC", 64),
            stream("Jazz (FLAC)", "OGG", 0),
        ],
        Genres::builtin(),
        0,
    ));
    let now = Instant::now();
    state.on_key(key(KeyCode::Char('s')), now); // by name: streams together, best first
    assert_eq!(names(&state.lists.columns[1]), ["Jazz (FLAC)", "Jazz (128k MP3)", "Jazz (64k AAC)"]);
    assert_eq!(state.station_count(), Some(1), "one station, with three streams");
    assert_eq!(state.on_key(key(KeyCode::Char('b')), now), vec![Command::SaveSettings]);
    assert_eq!(names(&state.lists.columns[1]), ["Jazz (FLAC)"]);
    assert_eq!(state.station_count(), Some(1), "the same, whatever the lists show");
    assert!(state.message.as_ref().unwrap().0.contains("2 extra streams hidden"));
    assert!(state.settings().best_streams);

    state.on_ffmpeg(Ffmpeg::Missing("not installed".into())); // the best one that plays without it
    assert_eq!(names(&state.lists.columns[1]), ["Jazz (128k MP3)"]);
}

#[test]
fn searches_online_after_a_pause() {
    let mut state = loaded();
    let now = Instant::now();
    state.on_key(key(KeyCode::Char('/')), now);
    for c in "jazz".chars() {
        assert!(state.on_key(key(KeyCode::Char(c)), now).is_empty());
    }
    assert!(state.on_tick(now).is_empty(), "waits for the pause");
    let commands = state.on_tick(now + ONLINE_SEARCH_DELAY);
    assert_eq!(commands, vec![Command::Run(Job::Search { query: "jazz".into(), generation: 2 })]);
    assert!(state.search.loading);
}

#[test]
fn searches_the_station_list_once_it_is_ready() {
    let mut state = loaded();
    state.on_index(sample_index());
    let now = Instant::now();
    state.on_key(key(KeyCode::Char('/')), now);
    "tkjz".chars().for_each(|c| _ = state.on_key(key(KeyCode::Char(c)), now));
    assert!(state.on_tick(now + LOCAL_SEARCH_DELAY).is_empty(), "no online search");
    assert_eq!(names(state.search.results.as_ref().unwrap()), ["Tokyo Jazz"]);
    state.on_key(key(KeyCode::Enter), now); // leave the box
    state.on_key(key(KeyCode::Esc), now); // clear the search
    assert!(state.search.results.is_none());
    assert_eq!(state.view().len(), 2, "back to the columns");
}

#[test]
fn ignores_stale_results() {
    let mut state = loaded();
    let now = Instant::now();
    state.on_key(key(KeyCode::Char('/')), now);
    "ab".chars().for_each(|c| _ = state.on_key(key(KeyCode::Char(c)), now));
    state.on_tick(now + ONLINE_SEARCH_DELAY); // generation 2
    state.on_key(key(KeyCode::Char('c')), now);
    state.on_tick(now + ONLINE_SEARCH_DELAY * 2); // generation 3
    state.on_results(2, Ok(vec![station("old")]));
    assert!(state.search.results.as_ref().unwrap().is_empty(), "old result dropped");
    state.on_results(3, Ok(vec![station("new")]));
    assert_eq!(names(state.search.results.as_ref().unwrap()), ["new"]);
}

#[test]
fn gets_ffmpeg_and_plays_once_it_is_there() {
    let mut state = loaded();
    state.player.ffmpeg = Ffmpeg::Missing("offline".into()); // an earlier download failed
    let now = Instant::now();
    state.on_key(key(KeyCode::Enter), now);
    let needs = state.on_engine(Event::NeedsFfmpeg { format: "HLS".into() });
    assert!(state.popup.is_some());
    if !termamp_audio::download::available() {
        // No ffmpeg to download for this computer: the popup says where to get it.
        assert!(needs.is_empty());
        assert_eq!(state.player.ffmpeg, Ffmpeg::Missing("offline".into()));
        return;
    }
    assert_eq!(needs, vec![Command::Run(Job::GetFfmpeg)]);
    assert_eq!(state.player.ffmpeg, Ffmpeg::Downloading(0));
    assert!(state.on_ffmpeg(Ffmpeg::Downloading(40)).is_empty());
    assert!(state.on_ffmpeg(Ffmpeg::Missing("offline".into())).is_empty());
    assert!(state.popup.is_some(), "still waiting");
    assert_eq!(state.on_key(key(KeyCode::Char('r')), now), vec![Command::Run(Job::GetFfmpeg)], "try again");
    assert!(state.on_key(key(KeyCode::Char('r')), now).is_empty(), "already on its way");
    assert_eq!(play_command(&state.on_ffmpeg(Ffmpeg::Ready)), Some("a"));
    assert!(state.popup.is_none());
}

#[test]
fn ffmpeg_replaces_the_current_popup() {
    let mut state = loaded();
    state.player.ffmpeg = Ffmpeg::Missing("not installed".into());
    let now = Instant::now();
    state.on_key(key(KeyCode::Enter), now);
    state.on_key(key(KeyCode::Char('?')), now);
    state.on_engine(Event::NeedsFfmpeg { format: "HLS".into() });
    assert!(matches!(state.popup, Some(Popup::Ffmpeg(_))));
    state.on_key(key(KeyCode::Esc), now);
    assert!(state.popup.is_none(), "help doesn't wait underneath");
}

#[test]
fn plays_a_muffled_station_again_once_ffmpeg_is_there() {
    let mut state = loaded();
    state.player.ffmpeg = Ffmpeg::Missing("not installed".into());
    let now = Instant::now();
    state.on_key(key(KeyCode::Enter), now);
    state.on_engine(Event::Playing { decoder: termamp_audio::engine::DecoderKind::Native, format: "AAC".into() });
    let muffled = state.on_engine(Event::Muffled);
    if !termamp_audio::download::available() {
        // No ffmpeg to download for this computer (Windows): it only says why.
        assert!(muffled.is_empty());
        assert!(state.message.as_ref().unwrap().0.contains("muffled without ffmpeg"));
        return;
    }
    assert_eq!(muffled, vec![Command::Run(Job::GetFfmpeg)]);
    assert!(state.message.as_ref().unwrap().0.contains("until ffmpeg has downloaded"));
    assert_eq!(play_command(&state.on_ffmpeg(Ffmpeg::Ready)), Some("a"));
    assert!(!state.player.now.as_ref().unwrap().muffled);
}

#[test]
fn remembers_theme_equalizer_and_volume() {
    let mut state = loaded();
    let now = Instant::now();
    let settings = Settings {
        theme: Some("paper".into()),
        equalizer: equalizer::Style::Led,
        volume: Some(0.3),
        intro: Some(String::new()), // seen in this build: a test's
        ..Settings::default()
    };
    state.apply_settings(&settings, Palette::builtin(), Depth::TrueColor);
    assert_eq!(state.look.theme.name, "Paper", "names match whatever the case");
    assert_eq!(state.player.eq_style, equalizer::Style::Led);

    assert_eq!(state.on_key(key(KeyCode::Char('t')), now), vec![Command::SaveSettings]);
    assert_eq!(state.look.theme.name, "Classic", "after the last theme comes the first");
    state.on_key(key(KeyCode::Char('e')), now);
    let saved = state.settings();
    assert_eq!(
        (saved.theme.as_deref(), saved.equalizer, saved.volume),
        (Some("Classic"), equalizer::Style::Off, Some(0.3))
    );

    let unknown = Settings { theme: Some("gone".into()), ..Settings::default() };
    state.apply_settings(&unknown, Palette::builtin(), Depth::TrueColor);
    assert_eq!(state.look.theme.name, "Classic", "a theme that's gone falls back to the default");
}

#[test]
fn named_actions_update_the_state() {
    let mut state = State::new(0.6, true, vec![station("x"), station("y")], Vec::new());
    state.start();
    assert_eq!(play_command(&state.update(Action::Next)), Some("x"));
    assert_eq!(play_command(&state.on_key(key(KeyCode::Char('n')), Instant::now())), Some("y"));
    assert_eq!(play_command(&state.update(Action::Previous)), Some("x"));
    assert_eq!(state.update(Action::OpenHelp), vec![]);
    assert!(matches!(state.popup, Some(Popup::Help)));
    assert_eq!(state.update(Action::ClosePopup), vec![]);
    assert!(state.popup.is_none());
}

#[test]
fn background_results_return_commands_for_the_app() {
    let mut state = loaded();
    let path = PathBuf::from("/tmp/ffmpeg");
    assert_eq!(state.on_done(Done::Ffmpeg(Ok(path.clone()))), vec![Command::SetFfmpeg(path)]);
}

#[test]
fn help_opens_and_closes() {
    let mut state = loaded();
    let now = Instant::now();
    state.on_key(key(KeyCode::Char('?')), now);
    assert!(matches!(state.popup, Some(Popup::Help)));
    assert!(state.on_key(key(KeyCode::Char('q')), now).is_empty(), "q closes help instead of quitting");
    assert!(state.popup.is_none());

    // ! and * open a page, but only in the help: a slip of the finger opens no browser.
    assert!(state.on_key(key(KeyCode::Char('*')), now).is_empty());
    state.on_key(key(KeyCode::Char('?')), now);
    let star = state.on_key(key(KeyCode::Char('*')), now);
    assert_eq!(star, vec![Command::Run(Job::OpenPage("https://github.com/vasilgen/termamp"))]);
    assert_eq!(state.message.as_ref().unwrap().0, "Opening github.com/vasilgen/termamp in your browser…");
    assert!(state.popup.is_none());
    // The form for a problem has the version and the system filled in.
    state.on_key(key(KeyCode::Char('?')), now);
    let report = state.on_key(key(KeyCode::Char('!')), now);
    let [Command::Run(Job::OpenPage(page))] = report[..] else { panic!("{report:?}") };
    let version = env!("CARGO_PKG_VERSION");
    assert!(
        page.contains(&format!("template=problem.yml&version={version}&system={}", std::env::consts::OS)),
        "{page}"
    );
    assert_eq!(state.message.as_ref().unwrap().0, "Opening github.com/vasilgen/termamp/issues/new in your browser…");
}

#[test]
fn the_equalizer_runs_only_while_needed() {
    let mut state = loaded();
    state.on_index(sample_index()); // no spinner
    let now = Instant::now();
    assert!(!state.player.wants_spectrum(), "nothing playing");
    state.on_key(key(KeyCode::Enter), now);
    assert!(state.player.wants_spectrum());
    state.player.meter.feed(Some(&[0.8, 0.4]), 0.03);
    state.on_key(key(KeyCode::Char(' ')), now); // stop
    assert!(state.player.wants_spectrum(), "the bars still have to fall");
    for _ in 0..60 {
        state.player.meter.feed(None, 0.05);
    }
    assert!(!state.player.wants_spectrum());
    state.message = None;
    assert!(!state.is_animating(), "nothing moves: no redrawing");
    state.on_key(key(KeyCode::Enter), now);
    state.on_key(key(KeyCode::Char('e')), now); // led
    state.player.meter.feed(Some(&[0.8, 0.4]), 0.03);
    state.on_key(key(KeyCode::Char('e')), now); // off
    assert!(!state.player.wants_spectrum());
    state.on_key(key(KeyCode::Char(' ')), now);
    state.message = None;
    assert!(!state.is_animating(), "nor with its bars left up");
}

#[test]
fn fetches_weather_for_you_and_the_station() {
    let mut state = State::new(0.6, true, Vec::new(), Vec::new());
    state.apply_config(Config::default(), Some("Sofia".into()));
    let start = Instant::now();
    assert!(state.start().contains(&Command::Run(Job::Locate("Sofia".into()))), "your city from the time zone");
    on_top_stations(&mut state);
    state.places.on_located(
        Ok(Some(Place {
            name: "Sofia".into(),
            country: "Bulgaria".into(),
            country_code: "BG".into(),
            latitude: 42.7,
            longitude: 23.3,
        })),
        start,
    );
    let home = Command::Run(Job::FetchWeather { key: (427, 233), latitude: 42.7, longitude: 23.3 });
    assert_eq!(state.on_tick(start), vec![home.clone()]);
    assert!(state.on_tick(start).is_empty(), "already on its way");
    let sunny = Weather { temperature: 6.0, code: 0, utc_offset: 7200 };
    state.places.on_weather((427, 233), Ok(sunny.clone()), start);
    assert_eq!(state.places.weather_at(42.7, 23.3), Some(&sunny));

    // The station playing gets its weather; the one under the cursor doesn't.
    let tokyo = Station { geo_lat: Some(35.68), geo_long: Some(139.76), ..station("Tokyo FM") };
    state.on_results(state.search.generation, Ok(vec![tokyo]));
    assert!(state.on_tick(start).is_empty(), "only selected");
    state.on_key(key(KeyCode::Enter), start);
    let weather = Command::Run(Job::FetchWeather { key: (357, 1398), latitude: 35.68, longitude: 139.76 });
    let town = Command::Run(Job::FindTown { key: (3568, 13976), latitude: 35.68, longitude: 139.76 });
    assert_eq!(state.on_tick(start), vec![weather, town], "and its town");

    // Offline: keep the last weather and try again after a while.
    let much_later = start + WEATHER_FOR;
    assert!(state.on_tick(much_later).contains(&home), "15 minutes on: refresh");
    state.places.on_weather((427, 233), Err("offline".into()), much_later);
    assert_eq!(state.places.weather_at(42.7, 23.3), Some(&sunny), "still shows the last weather");
    assert!(state.on_tick(much_later + Duration::from_secs(60)).iter().all(|c| *c != home));
    assert!(state.on_tick(much_later + WEATHER_RETRY).contains(&home));

    // °C or °F: the config's, until you choose in the app.
    assert_eq!(state.units(), Units::Celsius);
    state.config.units = Units::Fahrenheit;
    assert_eq!((state.units(), state.settings().units), (Units::Fahrenheit, None));
    assert_eq!(state.on_key(key(KeyCode::Char('w')), start), vec![Command::SaveSettings]);
    assert_eq!((state.units(), state.settings().units), (Units::Celsius, Some(Units::Celsius)));

    let off = Config { weather: false, ..Config::default() };
    let mut quiet = State::new(0.6, true, Vec::new(), Vec::new());
    quiet.apply_config(off, Some("Sofia".into()));
    assert!(!quiet.start().iter().any(|c| matches!(c, Command::Run(Job::Locate(_)))), "weather = false: no requests");
    let munich = Location { latitude: 48.14, longitude: 11.58, exact: true };
    for (state, town) in [(&mut state, Some("Munich".to_string())), (&mut quiet, None)] {
        state.places.on_town((4814, 1158), Ok(Some("Munich".into())), start);
        assert_eq!(state.places.town_at(munich), town, "weather = false: no town names either");
    }
}

#[test]
fn volume_moves_in_steps_and_stays_in_range() {
    let mut state = loaded();
    let now = Instant::now();
    for _ in 0..20 {
        state.on_key(key(KeyCode::Char('+')), now);
    }
    assert_eq!(state.player.volume, 1.0);
    state.on_key(key(KeyCode::Char('-')), now);
    assert!((state.player.volume - 0.95).abs() < 1e-6);
}

#[test]
fn makes_errors_and_numbers_readable() {
    assert_eq!(friendly_error("could not connect to http://x: http status: 503"), "Unavailable (HTTP 503).");
    assert_eq!(
        friendly_error("could not reach radio-browser.info: io: failed to lookup address information"),
        "Can't reach the internet. Are you online?"
    );
    assert_eq!(friendly_error("no audio in the stream\nmore"), "no audio in the stream.", "one sentence");
    assert_eq!(thousands(66956), "66,956");
    assert_eq!(thousands(999), "999");
    assert_eq!(thousands(1_000_000), "1,000,000");
}

#[test]
fn likes_songs_and_looks_them_up() {
    let mut state = loaded();
    let now = Instant::now();
    assert!(state.on_key(key(KeyCode::Char('L')), now).is_empty(), "nothing playing");
    state.on_key(key(KeyCode::Enter), now);
    state.on_engine(Event::Playing { decoder: termamp_audio::engine::DecoderKind::Native, format: "MP3".into() });
    assert!(state.on_key(key(KeyCode::Char('L')), now).is_empty(), "no title");
    assert!(state.message.as_ref().unwrap().0.contains("doesn't say what's playing"));

    state.on_engine(Event::Title("Air - La femme d'argent".into()));
    state.now_unix = 1_764_849_600;
    assert_eq!(state.on_key(key(KeyCode::Char('L')), now), vec![Command::SaveLiked]);
    let song = &state.library.liked[0];
    assert_eq!((song.title.as_str(), song.station.as_str(), song.at), ("Air - La femme d'argent", "a", 1_764_849_600));
    assert!(state.is_liked("air - la femme d'argent"));
    assert_eq!(names(&state.lists.boxes[PLAYED]), ["Air - La femme d'argent"], "in the songs played");

    // o asks where to look it up; each service's key looks it up there, without the
    // dash; other keys wait; esc closes the menu.
    let air = |service| vec![Command::Run(Job::OpenSong { service, query: "Air La femme d'argent".into() })];
    assert_eq!(state.on_key(key(KeyCode::Char('o')), now), vec![]);
    assert!(matches!(&state.popup, Some(Popup::SongMenu(title)) if title == "Air - La femme d'argent"));
    assert_eq!(state.on_key(key(KeyCode::Char('j')), now), vec![], "not a service");
    assert_eq!(state.on_key(key(KeyCode::Char('y')), now), air(Service::YouTube));
    assert!(state.popup.is_none(), "it closes");
    state.on_key(key(KeyCode::Char('o')), now);
    assert_eq!(state.on_key(key(KeyCode::Char('a')), now), air(Service::AppleMusic));
    state.on_key(key(KeyCode::Char('o')), now);
    assert_eq!(state.on_key(key(KeyCode::Esc), now), vec![]);
    assert!(state.popup.is_none());

    // L again unlikes it; u brings it back.
    assert_eq!(state.on_key(key(KeyCode::Char('L')), now), vec![Command::SaveLiked]);
    assert!(state.library.liked.is_empty());
    assert_eq!(state.on_key(key(KeyCode::Char('u')), now), vec![Command::SaveLiked]);
    assert_eq!(state.library.liked.len(), 1);

    // Played, ticked "liked only" (v): Enter looks the one under the cursor up, L
    // unlikes it.
    state.on_engine(Event::Title("Massive Attack - Teardrop".into()));
    state.on_key(key(KeyCode::Char('L')), now);
    state.hits.columns = vec![(Default::default(), Pane::Box(PLAYED))];
    state.on_key(key(KeyCode::Char('v')), now);
    assert!(state.focused().unwrap().source.is_liked());
    assert_eq!(
        names(state.focused().unwrap()),
        ["Massive Attack - Teardrop", "Air - La femme d'argent"],
        "newest first"
    );
    state.on_key(key(KeyCode::Down), now);
    state.on_key(key(KeyCode::Enter), now);
    assert_eq!(
        state.on_key(key(KeyCode::Char('s')), now),
        vec![Command::Run(Job::OpenSong { service: Service::Spotify, query: "Air La femme d'argent".into() })]
    );
    state.on_key(key(KeyCode::Char('L')), now);
    assert_eq!(names(state.focused().unwrap()), ["Massive Attack - Teardrop"], "the selected one, not the one playing");
}

#[test]
fn space_plays_the_last_station_before_anything_has() {
    let mut state = State::new(0.6, true, Vec::new(), vec![station("last"), station("before")]);
    state.start();
    state.lists.columns.truncate(1); // nothing selected that plays
    state.lists.focus = 0;
    state.lists.columns[0].table.select(None);
    assert_eq!(play_command(&state.on_key(key(KeyCode::Char(' ')), Instant::now())), Some("last"));
}

#[test]
fn opens_on_the_station_played_last() {
    let playlist = vec![station("a"), station("b"), station("c")];
    // Played last, and in the playlist: the cursor is on it, and space plays it.
    let mut state = State::new(0.6, true, playlist.clone(), vec![station("b"), station("a")]);
    assert_eq!(play_command(&state.start()), None, "nothing plays by itself");
    assert_eq!(state.selected_station().map(|s| s.name.as_str()), Some("b"));
    assert_eq!(play_command(&state.on_key(key(KeyCode::Char(' ')), Instant::now())), Some("b"));
    // Not in the playlist: the cursor on its first row, and space still plays the one the
    // Play button names.
    let mut state = State::new(0.6, true, playlist.clone(), vec![station("elsewhere")]);
    state.start();
    assert_eq!(state.selected_station().map(|s| s.name.as_str()), Some("a"));
    assert_eq!(play_command(&state.on_key(key(KeyCode::Char(' ')), Instant::now())), Some("elsewhere"));
    // With autoplay in the config, it plays as termamp starts.
    let mut state = State::new(0.6, true, playlist, vec![station("c")]);
    state.config.autoplay = true;
    assert_eq!(play_command(&state.start()), Some("c"));
}

#[test]
fn a_number_leaves_the_search_results_alone() {
    let mut state = loaded();
    state.on_index(sample_index());
    for name in ["x", "y", "z"] {
        state.toggle_favorite(Arc::new(station(name)));
    }
    state.search_tag("jazz");
    let commands = state.on_key(key(KeyCode::Char('2')), Instant::now());
    assert_eq!(play_command(&commands), Some("y"));
    assert_eq!(state.lists.boxes[MINE].selected(), Some(1), "the playlist's cursor follows");
    assert_eq!(state.focused().unwrap().selected(), Some(0), "the results' stays");
}

#[test]
fn a_search_online_shows_only_its_own_results() {
    let mut state = loaded();
    let search = |state: &mut State, text: &str| {
        state.search.text = text.into();
        let Command::Run(Job::Search { generation, .. }) = state.search().remove(0) else { panic!() };
        generation
    };
    let jazz = search(&mut state, "jazz");
    state.on_results(jazz, Ok(vec![station("Jazz FM")]));
    let rock = search(&mut state, "rock");
    state.on_index_progress(500); // the lists are built again
    assert!(state.focused().unwrap().is_empty(), "not the last search's");
    state.on_results(rock, Err("io: timed out".into()));
    assert_eq!(state.focused().unwrap().empty, "Couldn't load stations. No answer.", "no longer Searching…");
    assert!(!state.search().is_empty(), "the same search asks again");
}

#[test]
fn a_fresh_station_list_leaves_the_cursor_where_it_is() {
    let mut state = loaded();
    state.on_index(sample_index());
    state.search_tag("jazz");
    state.on_key(key(KeyCode::Down), Instant::now());
    state.focus_pane(Pane::List(0));
    state.on_index(sample_index()); // the weekly one
    assert_eq!(state.search.results.as_ref().unwrap().selected(), Some(1));
    assert_eq!(state.pane(), Pane::List(0), "the keys stay too");

    let mut state = loaded();
    state.search.text = "jazz".into();
    state.search(); // online, on its way
    state.on_index(sample_index());
    assert_eq!(state.selected_station().unwrap().name, "Berlin Jazz", "the list answers instead");
    assert!(!state.search.loading);
}

#[test]
fn ctrl_and_a_letter_isnt_the_letter() {
    let mut state = loaded();
    let now = Instant::now();
    state.on_key(KeyEvent::new(KeyCode::Char('/'), KeyModifiers::CONTROL), now);
    assert!(!state.search.active);
    state.on_key(key(KeyCode::Char('/')), now);
    let alt_gr = KeyModifiers::CONTROL | KeyModifiers::ALT; // as Windows says it
    state.on_key(KeyEvent::new(KeyCode::Char('#'), alt_gr), now);
    assert_eq!(state.search.text, "#", "typed with AltGr");
}
