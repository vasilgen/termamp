# termamp

Internet radio in your terminal. About 60,000 stations from [radio-browser.info](https://www.radio-browser.info), browsed by genre and country, with a Winamp-style player, a live equalizer and a globe that turns to each station. In Rust, with [ratatui](https://ratatui.rs).

> **Early version.** It runs on macOS, built from source. Builds for Linux and Windows, and a desktop app for people who don't use a terminal, are on the way. Until the rename lands, the program still calls itself term.fm and the command is `termfm`.

**Made with Claude.** termamp is built with heavy assistance from Claude, Anthropic's AI. Claude writes most of the code and the docs; the maintainer decides what to build, then reviews, tests and commits it.

```
 ◉ term.fm                                                                 66,956 stations · ffmpeg ✓ · 14:32
╭───────────────────────────────────────────────────────────────────────╮╭───────────────────────────────────╮
│   ▄▀▄ █▄ █ █▀▄ ▄▀▄    █   ▀█▀ █▀▄ █▀▀ █▀▄ ▄▀▄    █▀▀ █▄ ▄█  ★         ││                                   │
│   █ █ █ ▀█ █ █ █▀█    █    █  █▀▄ █▀  █▀▄ █▀█    █▀  █ ▀ █            ││            ⣀⣠⢤⣴⡶⣤⣤⢤⣀⡀             │
│    ▀  ▀  ▀ ▀▀  ▀ ▀    ▀▀▀ ▀▀▀ ▀▀  ▀▀▀ ▀ ▀ ▀ ▀    ▀   ▀   ▀            ││          ⣠⠞⡡⣴⣿⣿⣄⢀⢽⣇⠈⠉⠳⣄           │
│   italiana · pop · dance · hits                                       ││         ⣠⣀⣤⣠⢠⠄⣀⠋⣫⣼⠟⠂⠓⠠⠈⢧          │
│                                                                       ││        ⢸⡟⠁⠙⠁⡐⠉⣹⣼⣿⡆⠉⢀⡀ ⢈⢨⡇         │
│   ▶ LIVE  12:08                                                       ││        ⠸⡇⠑⢄⠠⠂⢀⢼●•⣤⣾⡞⢟⢀⣤⣼⠃         │
│                                                                       ││        ⢸⢣ ⢀⠃⢠⠼⠉⠉⠻⠟⠛⣧⡘⣻⠁⠉⡇         │
│   ▁▂▄▅▅▆▆▅▅▄▃▂▁       ▁▁▁▁▁           ▁▂▃▅▆▆▆▆▆▅▃▂▁          ▁▁▁▁     ││         ⠈⢣⡀ ⢿⡀⢘   ⢰⠈⢛⠏⣕⡟          │
│   ██████████████▇▇▇▇█████████▇▆▅▅▅▅▆▆▇██████████████▇▆▆▆▆▆▇████████   ││          ⠘⠃⡁⠑⠉⠉⠹⣆⠂⢲⢀⣯⠆⠋           │
│                                                                       ││            ⠉⠓⠦⠾⠤⠻⠤⠖⠃⠉             │
│   ♪ Artist – Song Title  ♡                           MP3 · 128 kbps   ││                                   │
│                                                                       ││    Milan, IT · 13:32 · 9° rain    │
│    |◀   ❚❚ Pause   ▶|                 vol ━━━━━━━━━━━━━━──────  70%   ││                                   │
╰───────────────────────────────────────────────────────────────────────╯╰───────────────────────────────────╯
   / search stations   #tag for tags
╭ Library ──────────────────────────╮╭ Favorites · 3 ────────────────────────────────────────────────────────╮
│  ★ Favorites                   3  ││▌ ★ 1 ▶ Onda Libera FM                                    IT MP3 128   │
│  ◷ Recent                     12  ││  ★ 2 Radio Paradise Main Mix                             US AAC 320   │
│  ♥ Liked songs                 5  ││  ★ 3 FIP                                                 FR AAC 192   │
│  ♫ Genres                     48  ││                                                                       │
│  ⚑ Countries                 234  ││                                                                       │
│  ▲ Top stations              500  ││                                                                       │
│  # All tags                5,660  ││                                                                       │
│                                   ││                                                                       │
╰───────────────────────────────────╯╰───────────────────────────────────────────────────────────────────────╯
╭ Played · 4 ─────────────────────────────────────────╮╭ More like Onda Libera FM · 4 ───────────────────────╮
│  ♡ 14:32 Artist – Song Title      Onda Libera FM    ││  ☆ Dance Wave                          DE AAC 128   │
│  ♡ 14:23 Nova Lights – Paper Moon FIP               ││  ☆ Hits Nonstop                        GB MP3 128   │
│  ♡ 14:19 Le Bleu – Matin calme    FIP               ││  ☆ Radio Italia Hits                   IT MP3 128   │
│  ♡ 14:11 Sora – Kaze no Uta       Radio Paradise M  ││  ☆ Canzoni Pop                         IT MP3 192   │
│                                                     ││                                                     │
╰─────────────────────────────────────────────────────╯╰─────────────────────────────────────────────────────╯
   ⏎ play   f remove   J/K reorder   u undo   space pause   n/p next   / search   ? help   q quit
```

## Features

- **Favorites first:** star any station with `f`; `1`–`9` play your first nine from anywhere.
- **Browse by genre and country** in Finder-style columns, in either order, with complete lists and counts.
- **Instant search** by name, typos forgiven, or `#jazz` for a tag.
- **One entry per station,** with its best stream.
- **Now playing, Winamp-style:** the name in big letters, the song, a live equalizer, and a globe with the station's town, local time and weather.
- **Played and Liked songs:** every song you've heard, newest first. Like one with ♡, and look it up in Spotify, YouTube or Apple Music.
- **More like this:** stations that share the playing station's genres and tags.
- **The mouse for everything:** whatever can be clicked lights up under the pointer.
- **Themes:** Phosphor, Amber, Classic, Paper, Catppuccin and Gruvbox, or your own.
- **Fits any window:** wide, narrow or short.
- **Plays nearly everything:** MP3 and AAC in pure Rust; AAC+, HLS, Opus and the rest through ffmpeg. If ffmpeg isn't installed, termamp downloads a checked copy the first time a station needs it.

## Install

From a clone of this repository, with Rust 1.88 or newer:

```sh
cargo install --path crates/tui    # installs the `termfm` command
cargo radio                        # or build and run it without installing
```

On Linux, building needs ALSA's development files (`libasound2-dev` on Debian and Ubuntu).

Options:

- `--no-mouse` leaves the mouse to the terminal, to select and copy text.
- `--colors 256` or `--colors truecolor` overrides the colour detection.
- `TERMFM_HOME=/some/folder` keeps all files in that folder.

## Keys

| Key                   | Action                                   |
| --------------------- | ---------------------------------------- |
| ↑ ↓ ← → or h j k l    | Move                                     |
| Enter                 | Play the station, or open the entry      |
| Space                 | Pause or play                            |
| n p                   | Next or previous station                 |
| /                     | Search; `#jazz` searches tags            |
| f                     | Add to or remove from favorites          |
| 1 – 9                 | Play favorite 1 to 9                     |
| L, o                  | Like the song; look it up                |
| Tab                   | To Played and More like this             |
| s, b                  | Sort; only the best stream of each station |
| + −                   | Volume                                   |
| e, T, t               | Equalizer, name style, theme             |
| m, M                  | Fold the globe; globe on or off          |
| ?                     | All the keys                             |
| q                     | Quit                                     |

Every key hint on screen is also a button.

## Your files

Favorites, Recent, Played, Liked songs and settings are plain JSON files in `~/Library/Application Support/term.fm/` on macOS and `~/.local/share/term.fm/` on Linux. The station list is cached in `~/Library/Caches/term.fm/` or `~/.cache/term.fm/`.

- **`config.toml`**, written with comments on the first start: your city, °C or °F, a 24- or 12-hour clock, and whether to fetch the weather.
- **Your own themes:** a `.toml` file in the `themes` folder, starting from a built-in theme and changing any colours you list:

  ```toml
  name = "Midnight"
  base = "phosphor"
  accent = "#7aa2f7"
  background = "#1a1b26"          # or "terminal" for the terminal's own
  equalizer = ["#3b4261", "#7aa2f7", "#bb9af7"]
  ```

  The other colours are `text`, `dim`, `border`, `border_focus`, `selection`, `selection_dim`, `star`, `matched`, `warn`, `error`, `on_accent` and `peak`.
- **Your own genres:** a `genres.toml` replaces the [built-in list](crates/core/src/genres.toml).

## How it works

- **`crates/core`:** the radio-browser client and a local copy of the whole station directory (about 38 MB, downloaded in the background on the first start and refreshed weekly), so every list is complete and search is instant. Also genres, song titles, weather and towns.
- **`crates/audio`:** plays a stream with symphonia or ffmpeg, through rodio, and feeds the equalizer.
- **`crates/tui`:** the app.

Threads and channels, no async. New to the code, or to Rust? Read [the guide](docs/guide.md). `cargo test --workspace` runs the tests.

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
