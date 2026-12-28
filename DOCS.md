# How termamp works

A guide to the code for people new to it, or new to Rust. It explains how the parts fit together, what each one does, and where to look when you want to change something.

For what the app does and how to use it, see the [README](README.md).

## The big picture

termamp is an internet radio player that runs in a terminal, or as a desktop app in a window of its own. Everything happens on your computer; it gets what it needs from a few free web services:

- **[radio-browser.info](https://www.radio-browser.info):** the list of stations, and their stream addresses.
- **The stations themselves:** the audio, which termamp downloads and plays as it arrives.
- **[Open-Meteo](https://open-meteo.com):** the weather where you are and where the station is.
- **[Nominatim](https://nominatim.org)** (OpenStreetMap): the name of the town at a station's coordinates.

When it starts, termamp loads a copy of the whole station list that it saved before (or downloads one, about 38 MB, in the background). Browsing and searching then use that copy, which is why every list is complete and search is instant. Only while the first download runs do Top stations and searches come from radio-browser directly, so there's something to play.

## The stack

| What | Used for |
| --- | --- |
| [Rust](https://www.rust-lang.org) 1.88 or newer (1.89 for the desktop app), edition 2024 | The language. |
| [ratatui](https://ratatui.rs) with crossterm | Drawing the screen in the terminal, and reading keys and the mouse. |
| [symphonia](https://github.com/pdeljanov/Symphonia) | Decoding MP3, AAC, Ogg Vorbis and FLAC in pure Rust. |
| [ffmpeg](https://ffmpeg.org), as a separate program | Decoding the rest: AAC+, HLS, Opus. Downloaded if you don't have it. |
| [rodio](https://github.com/RustAudio/rodio) | Sending sound to the speakers. |
| [rustfft](https://github.com/ejmahler/RustFFT) | Turning sound into the equalizer's bars. |
| [ureq](https://github.com/algesten/ureq) | Web requests, as plain blocking calls. |
| [serde](https://serde.rs), serde_json, toml, csv | Reading and writing JSON, TOML and CSV. |
| [nucleo-matcher](https://github.com/helix-editor/nucleo) | Fuzzy search by name, forgiving typos. |
| [jiff](https://github.com/BurntSushi/jiff) | Your time zone and local time. |
| [qrcode](https://github.com/kennytm/qrcode-rust) | The QR code that takes stations to your phone (`c`), drawn as text. |
| [ratatui-image](https://github.com/ratatui/ratatui-image), with [image](https://github.com/image-rs/image) | Pictures in the terminal, for the globe and the station's name in pixels: it asks the terminal what it can show, and sends a picture its way (kitty's, iTerm2's or sixel). `image` holds the pixels. |
| [winit](https://github.com/rust-windowing/winit) | The desktop app's window: opening it, and its keys and mouse, on every system. |
| [softbuffer](https://github.com/rust-windowing/softbuffer) | Showing pixels in that window. |
| [cosmic-text](https://github.com/pop-os/cosmic-text) | Drawing letters in it, and finding a font on the computer for the ones the app's font hasn't. |
| [dirs](https://github.com/dirs-dev/dirs-rs) | Where each system keeps app data and caches. |
| [open](https://github.com/Byron/open-rs), with percent-encoding | Opening a song's search in your browser, and writing its title so it's safe in a link. |
| base64 | The stations' IDs in the QR code's link. |
| unicode-width, unicode-truncate | How many columns a text takes (`日` takes two), and cutting it to fit. |
| anyhow | Errors with a readable message. |

Anything slow (a download, a web request, playing a stream) runs on a thread of its own and sends its answer back through a channel.

## The crates

A Rust project can be split into *crates*: libraries and programs that depend on each other. termamp is a *workspace* of five crates, in `crates/`. Each one only uses the ones above it in this list:

```
core    stations, the station list, weather and towns     (uses none of the others)
audio   playing a stream                                   (uses core)
app     your library, settings, places, background jobs   (uses core and audio)
ui      the terminal app: the screen, keys and the mouse   (uses all three)
desktop the same app in a window of its own                (uses all four)
```

The first three know nothing about the screen: they never use ratatui. That keeps them simple to test, and lets other programs use them as they are.

### `crates/core`: stations and the web

- `station.rs`: a `Station`, as radio-browser describes it (name, country, tags, stream address, codec and so on). Short names for countries, such as "UK", are a data file, `assets/countries.txt`. Some tags say nothing about what a station plays: `hls`, `128 kbps`, `88.1 fm`, `radio`. `describing_tags` leaves them out, for the tags under the name and for More like this; the search and All tags still have them.
- `api.rs`: talks to radio-browser: search, download the whole list, and report a play (radio-browser asks apps to, for its popularity list).
- `index.rs`: the local copy of every station. It builds lookups for browsing by country and genre, ranks and filters stations, recommends some to a new user, and searches by name. It's saved to disk so the next start is fast.
- `genres.rs` and `genres.toml`: the genre list. radio-browser's tags are free text, so one genre (say *Jazz*) covers several tags (`jazz`, `smooth jazz`, `bebop`…).
- `stream.rs`, `media.rs`, `http.rs`: opening a station's stream, following playlist files (`.pls`, `.m3u`), and the settings every web request shares.
- `icy.rs`: reads the song title that many stations send inside the audio stream.
- `weather.rs`, `town.rs`: the weather and local time, and town names.
- `files.rs`: writes files safely: to a temporary file first, then renamed, so a crash never leaves half a file.

### `crates/audio`: turning a stream into sound

- `engine.rs`: the `Engine` plays one station at a time on a background thread. It reports what happens as `Event`s: connecting, playing, a new song title, buffering, failed. The app reads them with `engine.poll()`. When a station that was playing drops, it connects again, up to three times: after 1, 2 and 4 seconds.
- `native.rs`: decoding with symphonia.
- `adts.rs`: makes AAC streams readable for symphonia. It starts at the first whole piece of sound (we join a live stream anywhere), and renames the older kind of AAC, MPEG-2, which symphonia doesn't look for although it can play it.
- `ffmpeg.rs`: decoding with an `ffmpeg` process, for the formats symphonia can't handle.
- `download.rs`: downloads ffmpeg for people who don't have it, and checks the file before using it. Macs and Linux get it as a zip, Windows as the program itself, from another place: the file says where from, and why.
- `output.rs`: the speakers.
- `spectrum.rs`: a copy of the sound as it reaches the speakers, and the math (an FFT) that turns it into equalizer bars.

### `crates/app`: everything but the screen

- `files.rs`: where your files are (`Paths`), and reading and writing them: the playlist, Recent, liked songs, the songs played, settings, and caches.
- `library.rs`: your `Library`: the playlist in your order, the stations played lately, liked songs and the songs you've heard. It keeps the lists right (no duplicates, limits, undo) but doesn't save them itself.
- `places.rs`: `Places`: where you are, the weather there and where the station is, and the station's town. It decides what to fetch and when (weather stays fresh for 15 minutes; OpenStreetMap gets at most one request a second), and keeps the answers. The towns of the stations a new user is offered come with the app (`assets/towns.json`), so those aren't looked up.
- `jobs.rs`: `Jobs` runs slow work on threads: searches, downloading the station list and ffmpeg, the weather, towns, opening a song on Spotify or YouTube. `Job` is the work to do; `Done` is what comes back.
- `config.rs`: `config.toml`, the settings you write by hand (your city, units, 12- or 24-hour clock, the weather, `autoplay`).
- `share.rs`: the links that take stations to your phone (see [The website and the phone page](#the-website-and-the-phone-page)).

### `crates/ui`: the terminal app

This crate builds the `termamp` command. It follows the Elm architecture (see [The Elm architecture](#the-elm-architecture)): the state is in parts, and each part of the screen has a folder with its state, what changes it, and its drawing.

It's a library as well as a program: `lib.rs` lists its files, and what the desktop app may use of them (`App`, the pictures, the themes).

- `main.rs`: reads the command-line options, opens the audio output and the terminal, asks the terminal whether it shows images, and starts the `App`.
- `app.rs`: `App`, which runs everything (see [The main loop](#the-main-loop)).
- `action.rs`: `Action`, everything a key or click can ask the app to do.
- `state.rs`: `State`, everything the app knows, in parts (the player, the lists, the search, the globe, the look, the popup), and the `Command`s it returns. Its `update` does each `Action`. Here too: the clock's tick (`on_tick`), what a background job brought back (`on_done`), the station list as it loads, and `Hits`, what drawing noted, which `on_drawn` keeps.
- `keys.rs` and `mouse.rs`: which `Action` each key and click sends. While a popup is open (`State::modal`), keys and clicks go to it.
- `view.rs`: the screen. The layout (which box goes where), the header (a dot that pulses while the radio plays and turns red when a station won't, how long the station has played or what's happening, and termamp's name in the middle), the keys at the bottom (the box you're in's, then `? help`, which always shows), and the light under the mouse pointer. `view/top.rs` lays out the top of the screen (the player, the search over the playlist, the globe) and draws the player's box: it reads what the player's components need from `State` and hands it to them, row by row.
- `shared.rs`: what drawing components share. `Ui`: the screen, the theme and the list of what can be clicked; its `button` draws a button and notes its `Action`. The boxes' frames (`framed`, `sides`), the key hints (`key_hints`), lists that scroll (`window`, `draw_scroll_thumb`), and text that has to fit (`truncate` cuts it with "…", `marquee` scrolls a long song title).
- `pixels.rs`: pictures: the globe and the station's name are pixel art in blocks of 4 × 8 a cell (`picture`). `State::pixels` says where they're shown (`Pixels`), if they can be. A terminal that shows images gets them the size of their cells, sent its way. The desktop app's window draws them itself (`App::pictures`): their cells hold a character that stands for the picture, a new one each time it's painted, so ratatui sees that those cells changed. When the window changes size, drawing finds that the pictures no longer fit their rows, has them painted in the new size (`resize_pictures`) and draws the screen once more, so they never show as letters and dots in between. `cell_aspect` works out how tall a cell of the font is for its width (about twice, but fonts differ), so the globe is round in any font.
- `look.rs`: `Look`: the theme, the globe on or off, °C or °F, and motion on or off. The keys that change the look (`t`, `e`, `m`, `w`, `x`), and the settings kept between runs (`settings.rs` is their file). With motion off (`Look::still`), nothing moves but the equalizer: the globe jumps instead of turning, the header's dot stays lit, a long song title is cut with "…", the weather's pictures rest, and there are no effects. What moves checks it.
- `effects.rs`: what moves for a moment, 150 to 400 ms, when something happens: the columns slide, a new song's title types itself in, and another station's name comes in through static, on its letters only (some of their dots dim, some out). Popups are just there. And the app opens and closes like an old television: a few lines about it, then the screen opens from a line in the middle (a second in all; any key skips it); on `q` the sound stops and the screen collapses, then `Command::Quit` goes out. How it works:
  - The tick starts and ends them (`move_effects`): it compares what's on screen (the station, the song, the first column in view) with the tick before, so the code that plays a station doesn't know about effects. `Effects` keeps which effect began when; `progress` says how far one has come, from 0 to 1.
  - Drawing draws the screen as it will be, then takes it back to where the effect is. The columns and the whole screen use one function, `redraw`: it draws an area again, each cell copied from another place (a row lower, a column to the right), or blank. What can be clicked is noted where it will end up.
  - While the whole screen moves, the globe and the name are in dots and letters, not pictures (`State::pictures`): a picture can't be cut up cell by cell. So also in a terminal under a popup, which would have to cover a part of one. The desktop app's window can: there they stay, faded with the rest (painted again in the faded colours). The static on the name in pixels is painted in the picture.
- `theme.rs`: colours and themes, and matching colours for terminals that only have 256. The built-in themes are TOML files in `crates/ui/assets/themes/`, read by the same code as your own: a theme's colours are laid over its base theme's, then checked.
- `player/`: the player.
  - `state.rs`: `Player`, its part of the state: what's playing (`NowPlaying`, and how it's going, `Playback`), the volume, the equalizer's style and its moving bars, and whether ffmpeg is there. Its methods change only those.
  - `playback.rs`: where the player and the rest meet: `n` and `p` (and the player's buttons, and ← → in the playlist) go through the playlist wherever you are, like a radio's tuning buttons; a station that starts goes first in Recent; what the engine says.
  - `view.rs`: the player's components, and which rows the player has (`player_rows`). Each gets only what it needs: `song` gets the song playing, ffmpeg's state and whether the song is liked; `play_buttons` whether the station is playing and whether there's a last station.
  - `bigtext.rs`: the station's name in big letters: a small pixel font, drawn in blocks (`▀ ▄ █`). A long name goes on two lines (`fit`, which the name in pixels uses too). The letters are a data file, `assets/letters.txt`. A `★` goes at their top right.
  - `title.rs`: the station's name in pixels, where the terminal shows images: the pixel font Jersey 15 (`assets/title.txt`, made from the font at its pixel size, under the OFL: `assets/title-font-OFL.txt`), in the station's own case, a pixel of it to a block of the globe's grid, with a star at its top right, an outline until the station is in the playlist. `Title` is what it shows; the tick paints it again only when that changes. Where the font hasn't the name's letters, and in a terminal under a popup, the big letters.
  - `equalizer.rs`: the equalizer's styles (thin bars, LED segments, off) and how its bars rise and fall, with the faint afterglow a falling bar leaves. When their number changes with the window's size, the bars it has stretch over the new width.
- `lists/`: the lists: the Finder columns (the Library, then what each opens) and the boxes beside and under them.
  - `browse.rs`: what each list holds (the playlist, a genre, a country, search results) and how it's sorted.
  - `state.rs`: `Lists`: the columns and the boxes, which one has the keys, and the sort. Moving around them. While you search, the playlist's box shows the results instead (`column()` hands out the results for that box). Recent has a box of its own; when it isn't on screen (a narrow or short window), it goes back in the Library.
  - `library.rs`: the playlist and the liked songs, as you see them: adding, removing, undo, reordering, sorting and liking. Liked songs are the Played songs box with "liked only" ticked (`v`). (The code and the file `favorites.json` call the playlist "favorites", its old name.)
  - `view.rs`: the columns and the boxes. A box's title underlines the letter that jumps to it (Libr**a**ry, Pla**y**list, Recent stat**i**ons, Playe**d**, Mo**r**e like this). The rows get `Marks`: what they show of the rest of the app (★ for yours, ▶ for the one playing, ♥ for a liked song, and the time a song played).
- `search/`: `Search` (`state.rs`): what's typed, when the search goes out, and the results; before the station list is there, it searches online. The search box is in `view.rs`.
- `globe/`: the globe by the player.
  - `mod.rs`: projecting places onto it, turning it smoothly, and where it's day or night. The coastlines are a data file, `assets/coastline.txt`.
  - `sphere.rs`: the globe in pixels, where the terminal shows images, as pixel art to keep the TUI feel: square blocks, four to a cell's width, in flat colours from the theme (the sea, the land, the night side darker), an outline, day and night dithered where the sun sets, the station and your city as round dots. The land is a picture of the world, one bit a place (`assets/land.pbm`, from Natural Earth). `Sphere` is what it shows; the tick paints it again only when that changes, and drawing only places the picture. Where the terminal can't show images, and in one that can under a popup, the globe is in braille dots.
  - `state.rs`: `Globe`: where it faces and the weather's picture, which the clock's tick moves (not drawing). `Spot`: where the station playing is, with the time and the weather there, and whether it's night, which the globe's and the player's components get. `twinkle`: which star twinkles now, from the clock: one every nine seconds, for a second and a half.
  - `view.rs`: the globe's box: at the bottom, where the station is and the time there, and under a faint line the weather; the globe in the middle of what's left. At night there, stars around it: a braille dot in some of the empty cells, always the same ones (a number made from each cell's place picks them).
  - `weather.rs`: the weather's little pictures under the globe, in braille dots. A picture moves for a few seconds when a station starts or the weather changes, then rests; the screen is drawn again only when its next frame is due.
- `popups/`: one popup at a time (`Popup`, in `mod.rs`); a new one replaces the old one. A file for each, with what opens it, its keys and what they do, and its drawing: `intro.rs`, `help.rs`, `song_menu.rs`, `qr.rs` (the QR picker for your phone) and `ffmpeg.rs`. Behind a popup the screen is drawn in faded colours (`Theme::faded`): a terminal can't make things see-through, so the colours go most of the way to the background's. The introduction has four steps: what you like, local radio if you want some, up to ten stations to begin the playlist with, and how the app works. The city for local radio comes from your computer's time zone, looked up online, so it can be missing or wrong: the second step also offers the whole country, any other country (you type a part of its name), and no local radio. `Index::recommend` picks the stations: some of each genre you ticked and of the local ones, in turn, with a local one second. It says which of these each station is for (`Suggestion`), so `s` swaps the one under the cursor for another of its kind: a local one for a local one. In a genre, the stations chosen by hand come first: about 400 good ones from around the world, in a data file, `crates/core/assets/first-stations.txt`. Their order is mixed by the moment the station list was downloaded, so each new user gets different ones, but going back a step doesn't change them. After them come the genre's most played, where a station with many tags counts for less, because it isn't really about any of them. With nothing ticked, you get any of the chosen ones. In local radio, the stations near your city come first (within 50 km, or in a region named after it, as most stations have no coordinates), then the rest of the country. In both, the chosen ones for the genres you ticked come before the others. Only stations that play without ffmpeg, so the first one plays right away. With a playlist already, only the last step opens, once in each build: `app::build_stamp` names the build by when the program file was written, and the `intro` setting keeps the one whose introduction you closed. `0` in the help starts over (`State::start_over`): the settings go back to what they were at first, and all four steps open. The playlist, the songs and the volume stay.

### `crates/desktop`: the desktop app

This crate builds `termamp-desktop`: termamp in a window of its own, for people who never use a terminal. The screen, the keys and the state are all `crates/ui`'s. This crate only plays the terminal's part: it gives the app its keys and mouse, and shows the cells it draws. It has two files:

- `main.rs`: the window, with winit. It turns the window's keys, clicks and size into the same events a terminal sends, and calls `App`'s methods, 30 times a second (see [The main loop](#the-main-loop)). When the window is covered, nothing is drawn. If there are no speakers, the window says so. Cmd (Ctrl on Windows) with + or − changes the text's size, as in a browser: the window stays as big, so there are more or fewer cells. The sizes of the window and the text are kept in `window.json`, beside the settings, for the next time. However you close it (the red button, Cmd+W, Cmd+Q), the screen turns off first, as with `q`. For Cmd+Q that takes a change to the Mac's menu (`set_up_mac`): its Quit item ends a program at once, so termamp makes it a click on the red button.
- `canvas.rs`: `Canvas` draws the cells. To ratatui it's a *backend*, as a terminal is: ratatui compares each screen with the last one and hands over the cells that changed.
  - Lines, blocks and braille dots are drawn as shapes, to the edges of their cells, so frames have no gaps.
  - Letters come from the font in the app, JetBrains Mono (`assets/`, under the OFL; the "NL" files, without the joined letters for code). It has Latin, Greek and Cyrillic. Other scripts and emoji come from the computer's own fonts. Each letter is drawn once and kept.
  - Nine of the app's symbols, such as ★ and ♥, aren't in JetBrains Mono. They come from another font, JuliaMono (OFL too), so they look the same on every computer. `assets/symbols.ttf` holds only those nine (2 KB), and `scripts/symbols.py` makes it. For a new symbol, add it to `SYMBOLS` and run the script.
  - The globe and the station's name are placed last (`place`).
- `rtl.rs`: Arabic, Hebrew and other scripts written from right to left. The app puts letters in cells from left to right, one a cell, so these would read backwards, and Arabic's letters wouldn't join. Before the screen is drawn, `join` makes each stretch of them one cell, as wide as all of its cells, and cosmic-text puts its letters in order and joins them. A number after it, its brackets and the "…" of a name cut short go with it. Two spaces, a `·` or Latin letters end it, so columns stay columns and each tag stays its own button.

It has no options, and it shares its files with the terminal app: the playlist, the settings and the rest.

The icon is `assets/icon.png`, which `scripts/icon.py` draws: the app's globe in pixels, half in the night, with a station on it. On Windows and Linux the window gets it from the program. The program file on Windows has an icon too, `assets/icon.ico` (the same script makes it): `build.rs`, which Cargo runs before it builds the crate, puts it in, with the name and the version. A Mac wants an *app bundle*: a folder named `Termamp.app`, which Finder shows as one program, with the program, its icon and a file that says its name (`Info.plist`). `scripts/app.sh` makes it, as `target/Termamp.app`. Run with `cargo desktop`, it's the bare program, so the Dock shows a plain icon and the name `termamp-desktop`. The system's lists of apps (Applications, the Dock, the Start menu) say "Termamp", as other apps start with a capital letter too; everywhere else it's "termamp".

## The Elm architecture

The interface follows the Elm architecture, the pattern Redux comes from. It's a circle:

```
    STATE ───────→ VIEW ───────→ ACTION ──────→ UPDATE ─────→ COMMANDS
 what the app    draws the     you press a    changes the   play a stream,
    knows         screen       key or click      state       save a file…
      ↑                                            │
      └────────────────────────────────────────────┘
```

| Word        | In Redux        | In termamp                                                                                              |
| ----------- | --------------- | ------------------------------------------------------------------------------------------------------- |
| **State**   | the store       | `State`: everything the app knows, in parts: `player`, `lists`, `search`, `globe`, `look`, `popup`.     |
| **Action**  | an action       | `Action`: something you want, by name (`Next`, `ToggleGlobe`). Keys and clicks send them.               |
| **update**  | the reducer     | `State::update`: where an action changes the state.                                                     |
| **Command** | a thunk         | `Command`: work outside the state, which `App` does: play a stream, save a file, fetch the weather.     |
| **view**    | your components | `view::draw`: draws the state, and never changes it.                                                    |

To find out what a key does, find its action in `keys.rs`. To find out what an action does, find it in `update`.

The rules:

1. **All the state is in `State`.** Components keep nothing.
2. **It changes in `update`,** and when there's news from outside (`on_engine`, `on_done`, `on_tick`).
3. **Work outside the state is a `Command`.** `State` never plays, saves or fetches anything itself, so a test can press keys and check the commands that come out.
4. **Keys and clicks only send actions.**
5. **A component gets only what it needs,** rather than all of `State`.

**Components** are small drawing functions, like React's. `play_buttons(ui, row, playing, last)` gets `ui`, where to draw, and the two things it depends on. `ui.button(area, " ›› ", Action::Next)` draws a button and notes its action, so a click there sends `Next`.

**Drawing only reads.** It returns what it noted (`Hits`: where things are to click, how far each list scrolled to keep its cursor in sight, how many equalizer bars fit), and `State::on_drawn` keeps it. Before drawing, `State::fit` fits the state to the window: the keys stay off boxes the window has no room for.

**A part's folder** holds its part of the state with the methods that change only it (`Player`, `Search`, `Globe`), the code that joins it to the other parts (as `impl State`, like `player/playback.rs`), and its components (`view.rs`).

**To add something,** a mute key say: name it in `action.rs` (`Mute`); `cargo check` then shows the `match` in `update` that must handle it; say what it does (`Player::toggle_mute` in `player/state.rs`); connect it in `update` and in `keys.rs`; and test it (`assert_eq!(state.update(Action::Mute), [Command::SetVolume(0.0)])`). To make it clickable too: `ui.button(area, "mute", Action::Mute)` in a component.

`ELM-ARCHITECTURE.md` is the plan the interface was rewritten from, with longer examples and comparisons with React.

## How a key press becomes sound

The main thing to know: **`State` decides what to do, and `App` does it.** `State` takes something that happened (a key, a click, an event from the engine) and returns a list of `Command`s. `App` carries them out.

Say you press Enter on a station:

1. `App` reads the key from the terminal and calls `state.on_key(key, now)`. `keys.rs` turns Enter into `Action::PlaySelected`.
2. `State::update` works out what that means here: play the selected station. It updates itself (the player now shows that station, connecting), and puts the station first in Recent. It returns `[Command::Play(station), Command::SaveRecent]`.
3. `App` carries out each command: `engine.play(&station)` starts the stream on the audio thread, and `files::save_stations` writes Recent to disk.
4. A moment later the engine reports `Event::Playing`. `App` passes it to `state.on_engine(event)`, which marks the station as playing.
5. `App` redraws: `view::draw` turns the `State` into what you see.

Background work goes the same way. When `State` needs the weather, it returns `Command::Run(Job::FetchWeather { … })`. `App` hands the job to `Jobs`, which runs it on a thread. When the answer comes back as a `Done`, `App` gives it to `State::on_done`. That updates the state (here, `state.places`) and returns any follow-up work as more `Command`s.

This makes `State` easy to test: a test presses keys and checks the commands that come out. Most of the tests work like that.

## The main loop

`App` in `crates/ui/src/app.rs` has four methods that do all the work:

- `handle(event)`: a key, a click or a resize, passed to `State`.
- `update()`: what the audio engine reported, what the background jobs brought back, `State`'s timers (`on_tick`: effects to start and end, a search to start after you stop typing, weather to refresh, a message to clear), and the latest sound for the equalizer.
- `needs_draw()`: true if anything changed, or something moves (the equalizer, the globe turning, a star twinkling, an effect).
- `draw(frame)`: draws the screen.

The desktop app calls the same four, and `App::pictures` after `draw` (see [`crates/desktop`](#cratesdesktop-the-desktop-app)). `App::run` is the terminal's loop. About 30 times a second, it waits up to 33 milliseconds for an event and calls `handle`, then `update`, then `draw` if `needs_draw`. `handle` and `update` return true when it's time to quit.

## Drawing the screen

ratatui redraws the whole screen each frame, from scratch, as text cells with colours. termamp's `view::draw` works out the layout from the window's size, then draws each part. A wide window has three rows under the header. The main row, two fifths of the height: the player (three sixths), the search over the playlist (two) and the globe (one). The middle row, two fifths: Recent stations, Played songs and More like this, a third each. A window under 30 rows has only the player and the playlist, which then has the keys (the `lists` flag in `Top`, and `on_screen` in `Lists`). Then the Library's columns, a fifth. The whole app sits in a frame of its own, with the header on its top edge and the key hints on its bottom edge. Inside it, the boxes are a darker colour than the page around them (the theme's `panel`), two columns in from its sides. Each box has a thin line on its left only (`framed` in `shared.rs`). In a box with a title, it curves into the title (`╭ Playlist`); in one without (the player, the search, the globe), it runs only beside what's inside. The frame's other cells are left blank, so what's inside sits where it would in a full frame. The line is faint (the border colour, halfway to the page's) on the boxes you're not in, and in the focus colour on the one you're in. Inside, a box has a column more room on its right than on its left, after the line (`sides`). A list has a blank row under its title in a window of 32 rows or more. The two differ by at least 3:1, so you can see where the keys go by brightness, not only by hue (a test checks this for every built-in theme). Inside the boxes, shades and dots stand in for more lines: every other row of a list is a shade off the box's colour (the theme's `stripe`, worked out from its box and text colours), the key hints have a dim `·` between them, the player has one faint line between the station and the sound when it has a spare row, the globe's box one over the weather, and when Recent is in the Library (a small window), a faint underline parts it from what you browse. A list's scroll bar is a half-cell-wide bar (`▌`) on the box's right edge: in the focus colour in the box you're in, and in the others a shade brighter than their faint frame (the border colour a quarter of the way to the page's). In a theme whose boxes are the page's colour, the app has no frame of its own. The player always keeps room for a station's name in big letters and its tags, even before anything plays, so the equalizer, the song and the buttons don't move when a station starts. A narrow one stacks the player, the search and the playlist, and the columns, in the same 2/2/1; a short one shows fewer boxes.

Drawing also notes where the clickable things ended up (`Hits`: buttons, list rows, keys in the hint line), and `State` keeps that. When you click, `State` looks the position up in `Hits` to know what you clicked.

## The website and the phone page

Press `c` and termamp shows a QR code beside your playlist. The first five stations are ticked; tick and untick with space or a click, up to five, and the code changes at once. Scanning it opens a small player on the phone that looks like termamp, in your theme's colours: the station's logo (or its initials) and name, play and pause, and the stations under it, all on one screen. On a phone they're one column; on a computer, a grid of six boxes, the player first. The title in the player's top border says what's happening, with termamp's spinner while it connects. A line shows under the button only when something's wrong.

The code is drawn in the theme's colours: the box colour and the text colour, the darker one for the dark squares. If they're less than 7:1 apart (a contrast a phone's camera reads at a glance), or a theme of yours uses the terminal's own colours, it's black on white. A station marked ↗ streams over plain http only (see below).

Here's how it works:

1. **The link carries the stations.** `share.rs` writes your theme's name and a dot after a `#` (none for Classic, the default), then each station's radio-browser ID (16 bytes) one after the other, in base64url: `https://termamp.com/session#amber.0aVNLmI-SXCrETX3tWxeww`. That's 22 characters a station. A theme of your own sends the built-in theme it starts from.
2. **The server never sees them.** Browsers keep the part after `#` to themselves. So termamp.com only hands out one fixed file, `web/session/index.html`, the same for everyone.
3. **The page does the rest, on the phone.** Its script reads the theme and the IDs after the `#` (the first five), looks the stations up on radio-browser.info (which allows web pages to ask), and plays them with the browser's own audio player. The logos come from the stations' own sites, over https only.

Some limits come with the browser:

- A secure (https) page can't play a plain `http://` stream (marked ↗). The page tries the stream over https and, if that fails, offers to open it in a new tab, which takes a tap: browsers open tabs only when you tap. (https often fails because the station's certificate is made out to another name: the stream works over https only at that other address, which the directory doesn't list.)
- The lock screen gets play and pause only. The page tells it live radio can't skip, but an iPhone may still show ±10 s buttons: that's up to iOS.
- HLS streams play only where the browser supports HLS (Safari does).
- The link holds the stations as they were when you scanned it. Add a station later, and scan again.

The whole website is the `web/` folder:

- `index.html`: the home page, termamp.com: what the app is, videos of it, and the downloads.
- `install.sh` and `install.ps1`: the scripts that install the terminal app (see [Installers](#installers)).
- `home.js`: what moves and plays on the home page, and the headings, videos and top line of the how-to. It draws the app's globe (the same sums as `sphere.rs`, in JavaScript) and turns it to one of six stations, which play right there in the browser. It changes the page's theme, plays the videos while they're on the screen, and puts the visitor's own system first in the downloads. A heading comes in through static the first time you see it, like a station's name in the app (`tune`). On a wide screen each section fills the window, scrolling settles on one (scroll snapping, in `style.css`), and the line at the top marks which one you're at. For people who ask their system for less motion, none of this moves. The page reads fine without it.
- `how-to/index.html`: how to use termamp, step by step, termamp.com/how-to. It uses the home page's stylesheet and script. When a key or a step of the introduction changes, change it here too.
- `session/index.html`: the phone player, termamp.com/session. HTML with its script inside.
- `style.css`: the look of all three pages: first what they share (termamp's six themes in the app's order, Classic, the default, first), then the home page's part, with the how-to's in it, then the player's. A test in `theme.rs` checks that the themes' colours match the theme files.
- `fonts/`: the home page's fonts, cut down to the letters it uses: Jersey 15, the pixel font of a station's name in the app, for the headings, and JetBrains Mono, the desktop app's font, for the text. A page that uses another letter needs them made again. Both are under the OFL, whose text is beside them.
- `favicon.svg`: the icon in the browser tab. `apple-touch-icon.png`: the one on an iPhone's home screen, from `scripts/icon.py`.
- `media/`: for the site, two videos of the app (MP4), a still picture of each (WebP) to show while it loads, the top of the app in each theme (`theme-*.webp`), the how-to's videos, each with its picture (`how-*`), and the picture people see when they share the link (`share.png`). For the README, GIFs and a picture of the six themes. `scripts/videos.sh` makes all but `share.png`.

On every push to `main` that changes `web/`, GitHub Actions publishes the folder as it is on GitHub Pages (`.github/workflows/pages.yml`).

The download buttons point at the newest release on GitHub, so they work once there is one.

"Report a problem", in the footer, the README and the app's help, opens a form on GitHub. What it asks is in `.github/ISSUE_TEMPLATE/problem.yml`. The app adds its version and your system to the link (`REPORT` in `help.rs`), and GitHub fills them in.

To try the site on your computer, serve the folder with `python3 -m http.server -d web` and open `http://localhost:8000`. For the player, open `http://localhost:8000/session#` followed by the part after `#` of a link termamp shows.

## Your files

`Paths::locate()` in `crates/app/src/files.rs` decides where files go:

- **Data** (the playlist, Recent, liked songs, settings, `config.toml`, your themes): `~/Library/Application Support/termamp/` on macOS, `~/.local/share/termamp/` on Linux.
- **Caches** (the station list, your city's coordinates, town names): `~/Library/Caches/termamp/` or `~/.cache/termamp/`.
- `TERMAMP_HOME=/some/folder` puts everything in one folder, handy for testing.

The files are JSON, readable and editable. If the playlist or another of your lists is damaged, it's set aside (renamed) rather than overwritten, so nothing is lost. Damaged settings or caches just start over.

## Running, testing and checking

```sh
cargo radio                          # build and run it (an alias for cargo run --release -p termamp)
cargo desktop                        # the same for the desktop app (-p termamp-desktop)
cargo test --workspace               # run every test
cargo clippy --workspace --all-targets
cargo fmt                            # format the code
cargo deny check                     # the crates we use: security notices and licences
cargo machete                        # crates we list but don't use
scripts/app.sh                       # make Termamp.app, the desktop app for a Mac
scripts/app.sh dmg                   # make the disk image people download (see Installers)
scripts/package.sh                   # pack the terminal app as people download it
scripts/licences.py                  # write THIRD-PARTY-LICENSES.txt again, when the crates change
scripts/loc.sh                       # lines of code in each crate
scripts/videos.sh                    # record the videos of the site and the README (mute the computer first)
```

`cargo deny` and `cargo machete` are extra tools: `cargo install cargo-deny cargo-machete`. What `cargo deny` allows is in `deny.toml`. The rules clippy checks on top of its usual ones are in the main `Cargo.toml`, under `[workspace.lints]`. `unsafe` code (which the compiler can't check) isn't allowed there, except in one small function of the desktop app, for a setting of macOS. On every push, GitHub runs all of this but `cargo machete` (`.github/workflows/ci.yml`).

There are two builds for real use. `cargo radio` makes the release build, which is quick to rebuild. `scripts/package.sh` makes the one people download (`--profile dist`): 7 MB instead of 10, but slower to build. The desktop app, built like that, is 10 MB.

The videos are made by `crates/desktop/examples/record/`, a small program that isn't in the app. It runs the real app with no window, presses keys and moves a pointer as it's told, and hands each frame to ffmpeg. `scripts/videos.sh` says what happens in each video.

On Linux, install the ALSA headers first (`sudo apt install libasound2-dev` on Debian and Ubuntu).

Tests live at the bottom of the file they test, in a `#[cfg(test)] mod tests` block, or in a `tests.rs` file beside it when there are many (`state/tests.rs`, `view/tests.rs`, `effects/tests.rs`). The screen tests draw into ratatui's `TestBackend`, a pretend terminal, and check the text that comes out.

## Installers

People who never use a terminal get the desktop app as a file to download and open:

- **On a Mac, a disk image** (`dist/termamp-macos.dmg`). It opens as a small window with two icons, `Termamp.app` and Applications, to drag one onto the other. `scripts/app.sh dmg` makes it. It builds the app twice, for Apple's chips and for Intel's, and joins the two in one program, so there's one download for every Mac. How the window looks is in a hidden file, `assets/dmg.DS_Store`, which `scripts/dmg.py` makes.
- **On Windows, a setup program** (`dist\termamp-windows-setup.exe`). It puts Termamp in the Start menu, and in the list of apps that Settings can remove. `scripts/windows.iss` describes it, and Inno Setup, a free tool, makes it from that. Everything the app needs is in its one file: `.cargo/config.toml` asks for that, or a new computer could miss a file of Visual C++'s.

Neither is signed with a paid certificate, so macOS and Windows each warn about it once.

People who like the terminal get the `termamp` command with one line. `scripts/package.sh` builds and packs the program for one system, with its *SHA-256* beside it: a number worked out from the file, which shows whether a download arrived whole. Then there are four ways to it:

- **`web/install.sh`,** for Linux and Macs, downloads the newest one, checks it and puts it in `~/.local/bin`.
- **`web/install.ps1`** does the same in PowerShell on Windows, and adds its folder to the PATH, the list of folders where a terminal looks for programs.
- **Homebrew** reads a *formula*, a small file that says where the program is. Ours is in another repository, `vasilgen/homebrew-tap`.
- **Scoop,** for Windows, reads a file like it, `termamp.json`, from the newest release.

`scripts/formula.sh` writes the last two files, with the version and the SHA-256s in them.

Every download also holds two texts: `LICENSE`, termamp's own licence, and `THIRD-PARTY-LICENSES.txt`, with the licences of the crates and the fonts in it, whose authors ask for that. (In the Mac app they're inside it, in `Contents/Resources`.) `scripts/licences.py` writes the second one: it asks cargo which crates are in the programs, and copies the licence files they come with. Run it after you add, remove or update a crate, or change the README's credits. If you forget, GitHub's checks fail and say so. It also stops at a crate that comes without a licence, and says what to do.

GitHub makes all of them (`.github/workflows/release.yml`) when a *version tag* is pushed: a name for a commit, such as `v0.1.1`, the same as the version in `Cargo.toml`. It installs each one on a new machine, in every way above, and checks that the app starts. Then it puts them in a draft of a release, which nobody sees until you publish it. To make them without a release: Actions > Release > Run workflow, on GitHub. That works for any branch, so a change can be tried before it's on `main`, where a push also publishes the site. Name the branch `try-` and something, and the tests run on it as well. GitHub is sometimes short of Macs: a job that gets none in 15 minutes is cancelled. That's no fault of the code: press "Re-run failed jobs", which keeps the finished ones.

After you publish a release, run `scripts/tap.sh`: it takes the new formula to the Homebrew tap. The other ways find the new release by themselves.

## Where to start

- **Change what a key does:** `keys.rs`, or a popup's file in `popups/` for its keys.
- **Change how something looks:** the matching component, in the `view.rs` of its folder (`player/`, `lists/`, `globe/`, `search/`), or in its popup's file; where the boxes go is in `view.rs` and `view/top.rs`; the colours are in `theme.rs`.
- **Change the stations a new user is offered:** a line for each in `crates/core/assets/first-stations.txt`: the genre, the station's id in the directory, and its name. Take one that plays without ffmpeg. Then run `scripts/towns.py`, which finds the new ones' towns.
- **Add a theme:** a TOML file. Copy one from `crates/ui/assets/themes/` (`phosphor.toml` says what each colour is for). To build it in, add it to `BUILT_IN` in `theme.rs`, in the order `t` goes through them (the light one last). Classic is the one you start with (`default_index`); a theme file without a `base` starts from Phosphor, whose file sets every colour.
- **Change what gets saved:** `crates/app/src/files.rs`.
- **Change how the desktop app draws text, lines or pictures:** `crates/desktop/src/canvas.rs`. What's on the screen is `crates/ui`'s, for both apps.
- **Change how a station plays:** `crates/audio/src/engine.rs`.
- **Change what's in a list:** `crates/ui/src/lists/browse.rs`, and the station list in `crates/core/src/index.rs`.

A few rules keep the code small. `scripts/loc.sh` counts it, crate by crate. Prefer deleting code to adding it. Don't add a layer, trait or dependency without a real need.
