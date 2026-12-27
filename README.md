# termamp

Radio from everywhere: a free, open source app for Mac, Windows and Linux, drawn in text and pixels. On a Mac and on Windows it has a window of its own, and on all three it runs in a terminal.

![A tour of termamp: playing two stations, liking a song, searching for grunge, and changing the theme](web/media/tour.gif)

More pictures, and six stations to try in your browser: [termamp.com](https://termamp.com). New to it? [How to use termamp](https://termamp.com/how-to/), step by step.

## Install

> The downloads come with the first release, soon. Until then, install it with Rust: the last command here.

**In its own window:** [download it for Mac](https://github.com/vasilgen/termamp/releases/latest/download/termamp-macos.dmg) or [for Windows](https://github.com/vasilgen/termamp/releases/latest/download/termamp-windows-setup.exe). Neither is signed with a paid certificate, so the first time, your system stops it. On a Mac, go to System Settings, then Privacy & Security, and press Open Anyway. On Windows, press More info, then Run anyway.

**In a terminal,** one line installs the `termamp` command. On a Mac with [Homebrew](https://brew.sh):

```sh
brew install vasilgen/tap/termamp
```

On Linux, or a Mac without Homebrew (it goes in `~/.local/bin`):

```sh
curl -fsSL https://termamp.com/install.sh | sh
```

On Windows, in PowerShell:

```powershell
irm https://termamp.com/install.ps1 | iex
```

On Windows, with [Scoop](https://scoop.sh):

```powershell
scoop install https://github.com/vasilgen/termamp/releases/latest/download/termamp.json
```

On any of them, with [Rust](https://rustup.rs) 1.88 or newer (on Linux, it needs ALSA's development files: `libasound2-dev` on Debian and Ubuntu):

```sh
cargo install --git https://github.com/vasilgen/termamp termamp
```

To update, use `brew upgrade termamp` or `scoop update termamp`, or run the same line again.

## What it does

<img src="web/media/globe.gif" width="220" align="right" alt="The globe turning from Seattle to other stations, with each place's name, time and weather">

- **Your playlist first.** `f` adds a station. `n` and `p` go through them from anywhere, like a radio's tuning buttons, and `1` to `9` play the first nine.
- **Browse or search.** Genres and countries in columns, in either order, or a search by name, typos forgiven. `#jazz` searches tags.
- **A globe** that turns to each station, with its town, time and weather. The bright side is where it's day.
- **Every song you've heard,** newest first. `L` likes one, `o` looks it up on Spotify, Apple Music, YouTube, Bandcamp or SoundCloud.
- **More like this:** stations that share the playing one's genres and tags.
- **Your stations on your phone.** `c` shows a QR code, and up to five stations play in the phone's browser.
- **The mouse for everything.** Whatever you can click lights up under the pointer.
- **A friendly start.** Tick the music you like, and get up to ten stations to begin with: good ones chosen by hand, a different mix for everyone, and local radio if you want it.
- **Nearly every format.** MP3 and AAC by itself, the rest with ffmpeg. If you don't have ffmpeg, termamp downloads it when a station needs it (not on Windows yet).

![Browsing: Alternative, then Australia, then a station in Melbourne](web/media/browse.gif)

Six themes, and your own if you write one. `t` goes to the next:

![The six themes: Classic, Amber, Phosphor, Catppuccin, Gruvbox and Paper](web/media/themes-all.webp)

## Keys

| Key                   | Action                                   |
| --------------------- | ---------------------------------------- |
| ↑ ↓ or j k            | Move                                     |
| Enter                 | Play the station, or open the entry      |
| ← → or h l, Backspace | Columns: forward, back                   |
| n p                   | Next or previous of the playlist (in the playlist, ← → too) |
| Space                 | Pause or play (before anything has played: the station you played last) |
| /                     | Search; `#jazz` searches tags            |
| f, u                  | Add to or remove from the playlist; undo a removal |
| J K                   | Move a station down or up the playlist   |
| 1 – 9                 | Play one of your first nine              |
| a y i d r             | To the Library, Playlist, Recent, Played songs, More like this (the underlined letters) |
| L, o                  | Like the song; look it up                |
| v                     | Played songs: only the songs you liked, or all |
| c                     | QR code: up to five stations of the playlist, on your phone |
| Tab                   | From box to box, top to bottom           |
| s, b                  | Sort; only the best stream of each station |
| + −                   | Volume                                   |
| e, t                  | Equalizer, theme                         |
| m                     | Globe on or off                          |
| w                     | Weather in °C or °F                      |
| x                     | Motion off or on: the globe, the title and the weather's pictures keep still, and there are no effects |
| Cmd + −, Cmd 0        | Larger or smaller text, and as it was at first: in the desktop app (Ctrl on Windows) |
| ?                     | All the keys; there, `!` reports a problem, and `0` resets the settings and shows the introduction again |
| q                     | Quit                                     |

The line at the bottom shows the keys of the box you're in, then `? help` for the rest. Every key hint on screen is also a button.

In a terminal, `termamp` takes a few options:

- `--no-mouse` leaves the mouse to the terminal, to select and copy text.
- `--no-pixels` draws the globe in dots, even where the terminal shows images.
- `--colors 256` or `--colors truecolor` overrides the colour detection.
- `TERMAMP_HOME=/some/folder` (a setting of the terminal's) keeps all files in that folder.

## Your files

The playlist (`favorites.json`), Recent, Played songs, Liked songs and settings are plain JSON files in `~/Library/Application Support/termamp/` on macOS, `~/.local/share/termamp/` on Linux and `%APPDATA%\termamp\` on Windows. The station list is cached in `~/Library/Caches/termamp/`, `~/.cache/termamp/` or `%LOCALAPPDATA%\termamp\`.

- **`config.toml`**, written with comments on the first start: your city, °C or °F, a 24- or 12-hour clock, whether to fetch the weather, and whether to play the station you played last as soon as termamp starts (`autoplay = true`).
- **Your own themes:** a `.toml` file in the `themes` folder, starting from a built-in theme and changing any colours you list:

  ```toml
  name = "Midnight"
  base = "phosphor"
  accent = "#7aa2f7"
  background = "#1a1b26"          # or "terminal" for the terminal's own
  equalizer = ["#3b4261", "#7aa2f7", "#bb9af7"]
  ```

  The other colours are `panel` (inside the boxes), `text`, `dim`, `border`, `border_focus`, `selection`, `selection_dim`, `star`, `matched`, `warn`, `error`, `on_accent` and `peak`. The built-in themes are files like this too, in [`crates/ui/assets/themes`](crates/ui/assets/themes); [`phosphor.toml`](crates/ui/assets/themes/phosphor.toml) says what each colour is for.
- **Your own genres:** a `genres.toml` replaces the [built-in list](crates/core/src/genres.toml).

## Privacy

Your stations, songs and settings stay in the files above, on your computer. termamp connects only to:

- **radio-browser.info,** for the station list, and to count a play when you start a station (its usage policy asks apps to do this; it feeds the "most played" lists).
- **The stations themselves,** to play them.
- **Open-Meteo and OpenStreetMap,** for the weather and the town under the globe, and to find your city (from your time zone's name) for local radio. `weather = false` in `config.toml` turns both off.
- **ffmpeg's download,** once, if a station needs ffmpeg and it isn't installed.

Looking a song up opens the service you pick in your browser (or the Spotify app, if you have it). The QR code's link holds the stations' IDs and your theme's name. The phone's page looks the stations up on radio-browser.info and loads their logos from the stations' own sites.

## How it works

termamp is written in Rust, with [ratatui](https://ratatui.rs).

- **`crates/core`:** the radio-browser client and a local copy of the whole station directory (about 38 MB, downloaded in the background on the first start and refreshed weekly), so every list is complete and search is instant. Also genres, song titles, weather and towns.
- **`crates/audio`:** plays a stream with symphonia or ffmpeg, through rodio, and feeds the equalizer.
- **`crates/app`:** everything but the screen: your stations and songs, settings, the weather and towns, and the work done in the background.
- **`crates/ui`:** the terminal app: what's on screen, and how keys and clicks change it.
- **`crates/desktop`:** the same app in a window of its own: the window, and drawing the screen's cells in it.
- **`web/`:** the website, [termamp.com](https://termamp.com): the home page, how to use termamp, and the player phones open from the QR codes. Static files, published on GitHub Pages.

From a clone of this repository:

```sh
cargo radio               # build and run the terminal app
cargo desktop             # the same in a window of its own (needs Rust 1.89)
scripts/app.sh            # on a Mac, make target/termamp.app, to open like any app
cargo test --workspace    # run the tests
```

[DOCS.md](DOCS.md) explains the code from the start.

## Contributing

Like termamp? Star it here.

Something doesn't work? Press `?` and then `!` in termamp, or [report it on GitHub](https://github.com/vasilgen/termamp/issues/new?template=problem.yml), which needs an account there. The link in the app also fills in termamp's version and your system, nothing else.

[Ideas](https://github.com/vasilgen/termamp/issues/new) are welcome too, and pull requests, small and focused. Before sending one, run:

```sh
cargo fmt
cargo clippy --workspace --all-targets
cargo test --workspace
```

Two rules keep the code small: `core`, `audio` and `app` never import anything about the screen (that's the job of `ui` and `desktop`), and a new dependency needs a good reason.

## Limitations

- Only about a third of stations have coordinates. The others are placed in their region or country, so the town and local time can be off.
- HLS stations show no song title.
- On Windows, termamp can't download ffmpeg yet: stations that need it (AAC+, HLS, Ogg) play once you install it, with `winget install ffmpeg` or `scoop install ffmpeg`.
- To select text with the mouse, hold Option (macOS) or Shift (most Linux terminals), or start with `--no-mouse`.
- Keep one termamp open at a time, the desktop app or the terminal app: two would save their playlists over each other's.
- The desktop app is used on macOS only so far. In its window, typing Chinese, Japanese or Korean in the search doesn't work yet.
- In a terminal, it looks best in Ghostty, iTerm2, WezTerm, kitty or Windows Terminal. Terminal.app gets 256 colours.

## Credits

Station data: [radio-browser.info](https://www.radio-browser.info).
Weather: [Open-Meteo](https://open-meteo.com) (CC BY 4.0).
Towns: © [OpenStreetMap](https://www.openstreetmap.org/copyright) contributors (ODbL), through Nominatim.
Coastlines: copied from [ratatui](https://ratatui.rs)'s world map (MIT), which takes them from [gnuplotting.org](http://www.gnuplotting.org/plotting-the-world-revisited).
Land, for the globe in pixels: made with [Natural Earth](https://www.naturalearthdata.com) (public domain).
The station's name in pixels: [Jersey 15](https://github.com/scfried/soft-type-jersey) by Sarah Cadigan-Fried, under the [SIL Open Font License](crates/ui/assets/title-font-OFL.txt).
The desktop app's text: [JetBrains Mono](https://github.com/JetBrains/JetBrainsMono), under the [SIL Open Font License](crates/desktop/assets/JetBrainsMono-OFL.txt); its stars, hearts and notes: from [JuliaMono](https://github.com/cormullion/juliamono) by cormullion, under [the same licence](crates/desktop/assets/symbols-OFL.txt).

## Licence

MIT: see [LICENSE](LICENSE). termamp is built with the work of others: their licences are in [THIRD-PARTY-LICENSES.txt](THIRD-PARTY-LICENSES.txt), which comes with every download.
