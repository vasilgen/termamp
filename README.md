# termamp

Internet radio in your terminal. About 60,000 stations from [radio-browser.info](https://www.radio-browser.info), browsed by genre and country, with a Winamp-style player, a live equalizer and a globe that turns to each station. In Rust, with [ratatui](https://ratatui.rs).

> **Early version.** For now you build it from source. It's used daily on macOS, and its tests run on Linux and Windows too. Ready-made downloads are on the way.

Free and open source, under the MIT licence.

## Features

- **Your playlist first:** add any station to the playlist with `f`. `n` and `p` go through it from anywhere, like a radio's tuning buttons (in the playlist, `←` `→` too), and `1`–`9` play its first nine. termamp opens on it, beside the player, on the station you played last: Space plays it.
- **Browse by genre and country** in Finder-style columns, in either order, with complete lists and counts.
- **Instant search** by name, typos forgiven, or `#jazz` for a tag. The results show in the playlist's box until you clear the search.
- **One entry per station,** with its best stream.
- **Now playing, Winamp-style:** the name in big letters, the artist and song, a live equalizer (thin bars or LED), how long it has played, and a globe with the station's town, local time and weather. Where the terminal shows images (kitty, Ghostty, WezTerm, iTerm2, Windows Terminal), the globe and the name are pixel art; elsewhere, braille dots and block letters.
- **Recent stations, played songs, more like this,** side by side under the player.
- **Played songs:** every song you've heard, newest first, or tick "liked only". Like one with ♡, and look it up on Spotify, Apple Music, YouTube, YouTube Music, Bandcamp or SoundCloud.
- **Take it with you:** press `c` for a QR code of your playlist's first five stations, and tick the ones you want instead. Scan it with your phone's camera and they play on your phone, at [termamp.com](https://termamp.com), in your theme's colours.
- **More like this:** stations that share the playing station's genres and tags. The list stays while you try them; `r` brings a new one.
- **The mouse for everything:** whatever can be clicked lights up under the pointer.
- **Themes:** Classic (the default), Amber, Phosphor, Catppuccin, Gruvbox and Paper (light), or your own.
- **Fits any window:** wide, narrow or short; smaller windows show fewer boxes, and a very short one (under 30 rows) just the player and your stations.
- **A friendly start:** tick what you like, add local radio if you want it (from near your city, or any country), get up to ten stations to begin your playlist with (`s` swaps one for another like it), and see the few keys you need (those again after each update).
- **Plays nearly everything:** MP3 and AAC in pure Rust; AAC+, HLS, Opus and the rest through ffmpeg. If ffmpeg isn't installed, termamp downloads a checked copy the first time a station needs it.

## Install

With [Rust](https://rustup.rs) 1.88 or newer:

```sh
cargo install --git https://github.com/vasilgen/termamp termamp
```

That installs the `termamp` command. Or, from a clone of this repository:

```sh
cargo install --path crates/ui     # installs the `termamp` command
cargo radio                        # or build and run it without installing
cargo desktop                      # termamp in a window of its own (needs Rust 1.89)
scripts/app.sh                     # on a Mac, make target/termamp.app to open like any app
```

On Linux, building needs ALSA's development files (`libasound2-dev` on Debian and Ubuntu).

Options:

- `--no-mouse` leaves the mouse to the terminal, to select and copy text.
- `--no-pixels` draws the globe in dots, even where the terminal shows images.
- `--colors 256` or `--colors truecolor` overrides the colour detection.
- `TERMAMP_HOME=/some/folder` keeps all files in that folder.

## Keys

| Key                   | Action                                   |
| --------------------- | ---------------------------------------- |
| ↑ ↓ or j k            | Move                                     |
| Enter                 | Play the station, or open the entry      |
| ← → or h l, Backspace | Columns: forward, back                   |
| n p                   | Next or previous of the playlist (in the playlist, ← → too) |
| Space                 | Pause or play (before anything has played: the station you played last) |
| /                     | Search; `#jazz` searches tags            |
| f                     | Add to or remove from the playlist        |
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
| ?                     | All the keys                             |
| q                     | Quit                                     |

The line at the bottom shows the keys of the box you're in, then `? help` for the rest. Every key hint on screen is also a button.

## Your files

The playlist (`favorites.json`), Recent, Played songs, Liked songs and settings are plain JSON files in `~/Library/Application Support/termamp/` on macOS and `~/.local/share/termamp/` on Linux. The station list is cached in `~/Library/Caches/termamp/` or `~/.cache/termamp/`.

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

- **`crates/core`:** the radio-browser client and a local copy of the whole station directory (about 38 MB, downloaded in the background on the first start and refreshed weekly), so every list is complete and search is instant. Also genres, song titles, weather and towns.
- **`crates/audio`:** plays a stream with symphonia or ffmpeg, through rodio, and feeds the equalizer.
- **`crates/app`:** everything but the screen: your stations and songs, settings, the weather and towns, and the work done in the background.
- **`crates/ui`:** the terminal app: what's on screen, and how keys and clicks change it.
- **`crates/desktop`:** the same app in a window of its own: the window, and drawing the screen's cells in it.
- **`web/`:** the website, [termamp.com](https://termamp.com): the home page, and the player phones open from the QR codes. Static files, published on GitHub Pages.

`cargo test --workspace` runs the tests. [DOCS.md](DOCS.md) explains the code from the start.

## Contributing

Bug reports and ideas are welcome: open an issue, and say which terminal and system you use. Pull requests too, small and focused. Before sending one, run:

```sh
cargo fmt
cargo clippy --workspace --all-targets
cargo test --workspace
```

Two rules keep the code small: `core`, `audio` and `app` never import anything about the screen (that's the job of `ui` and `desktop`), and a new dependency needs a good reason.

## Limitations

- Only about a third of stations have coordinates. The others are placed in their region or country, so the town and local time can be off.
- HLS stations show no song title.
- On Windows, termamp can't download ffmpeg yet: stations that need it (AAC+, HLS, Ogg) play once you [install it](https://ffmpeg.org/download.html).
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

MIT: see [LICENSE](LICENSE).
