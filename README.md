# termamp

Internet radio in your terminal. About 60,000 stations from [radio-browser.info](https://www.radio-browser.info), browsed by genre and country, with a Winamp-style player, a live equalizer and a globe that turns to each station. In Rust, with [ratatui](https://ratatui.rs).

> **Early version.** It runs on macOS, built from source. Builds for Linux and Windows, and a desktop app for people who don't use a terminal, are on the way.

**Made with Claude.** termamp is built with heavy assistance from Claude, Anthropic's AI. Claude writes most of the code and the docs; the maintainer decides what to build, then reviews, tests and commits it.

## Features

- **Your stations first:** add any station to My stations with `f`. `n` and `p` go through them from anywhere, like a radio's tuning buttons (in My stations, `←` `→` too), and `1`–`9` play your first nine. termamp opens on them, beside the player.
- **Browse by genre and country** in Finder-style columns, in either order, with complete lists and counts.
- **Instant search** by name, typos forgiven, or `#jazz` for a tag. The results show in My stations' box until you clear the search.
- **One entry per station,** with its best stream.
- **Now playing, Winamp-style:** the name in big letters (three styles), the artist and song, a live equalizer (three styles), how long it has played, and a globe with the station's town, local time and weather.
- **Recent stations, played songs, more like this,** side by side under the player.
- **Played songs:** every song you've heard, newest first, or tick "liked only". Like one with ♡, and look it up in Spotify, YouTube or Apple Music.
- **Take it with you:** press `c` for a QR code. Scan it with your phone's camera and the station plays on your phone, at [termamp.com](https://termamp.com), with play, pause, previous and next. In My stations, `c` takes all of them. No account and nothing stored: the stations travel inside the link.
- **More like this:** stations that share the playing station's genres and tags. The list stays while you try them; `r` brings a new one.
- **The mouse for everything:** whatever can be clicked lights up under the pointer.
- **Themes:** Phosphor, Amber, Classic, Paper, Catppuccin and Gruvbox, or your own.
- **Fits any window:** wide, narrow or short; smaller windows show fewer boxes.
- **A short introduction** on the first start (and after each update), with the few keys you need.
- **Plays nearly everything:** MP3 and AAC in pure Rust; AAC+, HLS, Opus and the rest through ffmpeg. If ffmpeg isn't installed, termamp downloads a checked copy the first time a station needs it.

## Install

From a clone of this repository, with Rust 1.88 or newer:

```sh
cargo install --path crates/ui     # installs the `termamp` command
cargo radio                        # or build and run it without installing
```

On Linux, building needs ALSA's development files (`libasound2-dev` on Debian and Ubuntu).

Options:

- `--no-mouse` leaves the mouse to the terminal, to select and copy text.
- `--colors 256` or `--colors truecolor` overrides the colour detection.
- `TERMAMP_HOME=/some/folder` keeps all files in that folder.

## Keys

| Key                   | Action                                   |
| --------------------- | ---------------------------------------- |
| ↑ ↓ or j k            | Move                                     |
| Enter                 | Play the station, or open the entry      |
| ← → or h l, Backspace | Columns: forward, back                   |
| n p                   | Next or previous of My stations (in My stations, ← → too) |
| Space                 | Pause or play                            |
| /                     | Search; `#jazz` searches tags            |
| f                     | Add to or remove from My stations        |
| 1 – 9                 | Play one of your first nine              |
| a y i d r             | To the Library, My stations, Recent, Played, More like this (the underlined letters) |
| L, o                  | Like the song; look it up                |
| v                     | Played: only the songs you liked, or all |
| c                     | QR code: the station (in My stations, all of them) on your phone |
| Tab                   | From box to box, top to bottom           |
| s, b                  | Sort; only the best stream of each station |
| + −                   | Volume                                   |
| e, T, t               | Equalizer, name style, theme             |
| m                     | Globe on or off                          |
| ?                     | All the keys                             |
| q                     | Quit                                     |

Every key hint on screen is also a button.

## Your files

My stations (`favorites.json`), Recent, Played, Liked songs and settings are plain JSON files in `~/Library/Application Support/termamp/` on macOS and `~/.local/share/termamp/` on Linux. The station list is cached in `~/Library/Caches/termamp/` or `~/.cache/termamp/`.

- **`config.toml`**, written with comments on the first start: your city, °C or °F, a 24- or 12-hour clock, and whether to fetch the weather.
- **Your own themes:** a `.toml` file in the `themes` folder, starting from a built-in theme and changing any colours you list:

  ```toml
  name = "Midnight"
  base = "phosphor"
  accent = "#7aa2f7"
  background = "#1a1b26"          # or "terminal" for the terminal's own
  equalizer = ["#3b4261", "#7aa2f7", "#bb9af7"]
  ```

  The other colours are `text`, `dim`, `border`, `border_focus`, `selection`, `selection_dim`, `star`, `matched`, `warn`, `error`, `on_accent` and `peak`. The built-in themes are files like this too, in [`crates/ui/assets/themes`](crates/ui/assets/themes); [`phosphor.toml`](crates/ui/assets/themes/phosphor.toml) says what each colour is for.
- **Your own genres:** a `genres.toml` replaces the [built-in list](crates/core/src/genres.toml).

## How it works

- **`crates/core`:** the radio-browser client and a local copy of the whole station directory (about 38 MB, downloaded in the background on the first start and refreshed weekly), so every list is complete and search is instant. Also genres, song titles, weather and towns.
- **`crates/audio`:** plays a stream with symphonia or ffmpeg, through rodio, and feeds the equalizer.
- **`crates/app`:** everything but the screen: your stations and songs, settings, the weather and towns, and the work done in the background.
- **`crates/ui`:** the terminal app: what's on screen, and how keys and clicks change it.
- **`web/`:** the website, [termamp.com](https://termamp.com): the home page, and the player phones open from the QR codes. Static files, published on GitHub Pages.

Threads and channels, no async. `cargo test --workspace` runs the tests. New to the code? [DOCS.md](DOCS.md) explains how it fits together, from the start.

## Limitations

- Only about a third of stations have coordinates. The others are placed in their region or country, so the town and local time can be off.
- HLS stations show no song title.
- To select text with the mouse, hold Option (macOS) or Shift (most Linux terminals), or start with `--no-mouse`.
- It looks best in Ghostty, iTerm2, WezTerm, kitty or Windows Terminal. Terminal.app gets 256 colours.
- No recording, on purpose.

## Credits

Station data: [radio-browser.info](https://www.radio-browser.info).
Weather: [Open-Meteo](https://open-meteo.com) (CC BY 4.0).
Towns: © [OpenStreetMap](https://www.openstreetmap.org/copyright) contributors (ODbL), through Nominatim.
Coastlines: copied from [ratatui](https://ratatui.rs)'s world map (MIT), which takes them from [gnuplotting.org](http://www.gnuplotting.org/plotting-the-world-revisited).

## Licence

MIT: see [LICENSE](LICENSE).
