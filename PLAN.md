# termamp: the plan

What's next comes first, then the decisions and open questions, then what's done.

**In short:** the terminal app, and the same app in its own window for Windows and macOS, installed like any program, polished and open source (MIT). Nothing paid to Apple or Microsoft. No server: termamp.com is static files on GitHub Pages.

## Next: to the launch

One item at a time, each tried in the app before the next.

### 1. The interface, rewritten

The interface was rewritten to the Elm architecture, which is Redux's pattern, with components like React's and no libraries; the plan is `ELM-ARCHITECTURE.md`. One part at a time: after each, the app looks and works as before, and all the tests pass.

First, across the whole app:

- [x] **One popup:** one field for the five of them. A new popup replaces the old one; none waits underneath.
- [x] **Actions:** keys and clicks send named actions, and one `update` does them. Implemented in `action.rs`, `State::update`, and buttons that store `Action`s; background results moved to `State::on_done`. Position-specific list and volume clicks stay special. The heart beside the song playing has its own action (`LikePlaying`), so it likes that song wherever the cursor is; `L` likes the song under the cursor.

Then one part of the screen at a time. For each: its state in one place, its drawing as components (small functions that get only what they need, with `ui.button(area, label, action)` and the like), and its files in one folder.

- [x] **The player:** the play buttons first, to judge the style; then the rest of it. `Player` (what's playing, the volume, the equalizer, ffmpeg) is in `player/state.rs`; the components are in `player/view.rs`, with the player's rows (`player_rows`); `equalizer.rs` and `bigtext.rs` moved to `player/`. As built: the player's box, which reads `State` and hands each component its part, stays with the layout in `view/top.rs`, as it reads the playlist, the liked songs and where the station is too. The equalizer's double-click memory stays in `State`, beside the lists'. `truncate`, `marquee` and `panel_padding` moved to `shared.rs`. `ui` went from 5,007 lines to 5,049.
- [x] **The search.** `Search` in `search/state.rs` (what's typed, when it goes out, the results, the online search before the station list is there); the box in `search/view.rs`.
- [x] **The globe and the weather.** `Globe` in `globe/state.rs`; the box in `globe/view.rs`; `globe.rs` became `globe/mod.rs`, and `weather.rs` moved there. The globe's turning and the weather's picture moved from drawing to `on_tick` (`move_globe`), while the globe is on screen. `Spot` (where the station is, with the time and the weather there, and the dots) is what the globe's and the player's components get; the greeting and the tags take it too.
- [x] **The popups:** the introduction, the help, the song menu, the QR picker, ffmpeg's. Each a file in `popups/`, with what opens it, its keys (`Popup::action_for`) and its drawing; the mouse while one is open, and the frame they share, are in `popups/mod.rs`. As built: ffmpeg arriving (`on_ffmpeg`) is in `popups/ffmpeg.rs`, as it plays what the popup waited for. `key_hints`, `window` and `draw_scroll_thumb` moved to `shared.rs`.
- [x] **The header and the hints,** and the look (the theme and the other settings). `Look` in `look.rs`, with the keys `t`, `e`, `m`, `w` and the settings kept between runs; the header and the hints in `view.rs` (the `ui` module became `view`). The hints are a component: `hint_keys` says which keys, `hints` draws them.
- [x] **The lists,** last: the hardest, as they show what's in the other parts. `Lists` in `lists/state.rs`; the drawing in `lists/view.rs`; `browse.rs` and the playlist's code (`lists/library.rs`) moved there. As built: the lists' methods stay `impl State` (joining code), as nearly all of them read the search results, the hits or the other parts. The rows get `Marks` (what they show of the rest) instead of `State`. `keys.rs` and `mouse.rs` moved to the top; `done.rs`, the tick and the station list's loading went into `state.rs`; the player's joining code into `player/playback.rs`. `state/` keeps only its tests.

To finish:

- [x] **Drawing only reads:** it can't change `State`. Drawing returns what it noted (where things are to click, how far the lists are scrolled, how many bars fit), and `State` keeps it. The explanations moved from `ELM-ARCHITECTURE.md` to DOCS.md ("The Elm architecture"). As built: `view::draw` is four steps: `State::fit` (the focus stays on what fits the window), `screen` (reads only, returns `Hits`, which now holds the scroll positions and the bar count too), `State::on_drawn`, and the light under the pointer, which needs the new hits. `ui` went from 5,049 lines to 5,336: about half of it the imports of the new files (140 lines of them before, 281 after; stable rustfmt can't merge them), the rest `Spot`, `Lists`, `Look`, `Marks`, `fit` and `on_drawn`.

Left out: ratatui-kit and reratui (as much code, many new packages, async), iocraft (replaces ratatui), tui-realm, React itself.

### 2. Sharing

Three changes, in this order.

- [x] **My stations becomes the Playlist** everywhere: the app, the help, the introduction, the README, DOCS.md and the site. `f` adds and removes; `y` opens it. `favorites.json` and the code keep the old word. "Playlist" is used in titles and headings, "the playlist" in sentences.
- [x] **The QR picker.** `c` opens it on the playlist; it's the only way to share (to share a station, add it with `f` first).
  - The code on the left, the playlist on the right (under it in a narrow window). The first 5 are ticked; ↑↓ and space, or a click, tick and untick; the code redraws at once; a sixth tick is refused.
  - Each row is marked: ▶ plays in the web player; ↗ plain http, opens in a new tab.
  - The theme's colours, dark on light (Paper the other way round); black on white when a theme can't reach 7:1. A test checks every built-in theme.
  - As built: the code's squares are the box colour and the text colour. The popup keeps room for the biggest code its stations can make, so it doesn't jump as you tick (the code sits top left in that room). Over the list, "Tick up to 5 · 3 ticked"; under it, what ↗ means, only when a station has it. A refused tick says "5 at most: untick one first." inside the popup. The wheel moves the cursor; a click outside the rows and keys closes it. An empty playlist: `c` says to add stations with `f`. The playlist's hint line shows `c share`. Too small a window: the list still works, with "Make the window bigger to see the code."
- [x] **The web player, redone** (`web/session/`), with no scrolling:
  - The player: the logo (or the initials), the name, play/pause. No previous and next, no tags, no time. The lock screen and headphones get play and pause only, nothing more (whether an iPhone still shows ±10 s is up to iOS).
  - Up to 5 stations, each a logo and a name: tap one to play it. A link with more shows the first 5.
  - ↗ plain-http ones are tried over https first, as now (it saves some, like GotRadio and 100Hitz); if that fails, the error line offers to open the stream in a new tab, a second tap (browsers open tabs only on a tap). The app's line under the picker becomes "↗ plain http: may open in a new tab".
  - On a phone, one column, the rows in alternating colours. On a computer, a 3 × 2 grid: the player is the first place, the 5 stations the rest. Empty places are faint boxes.
  - The stations fill the rest of the screen, its full height and width: flat, no borders, the TUI feel (the first build had them in a bordered box). The player stays a box titled in its border.
  - The TUI feel: boxes titled in their top border, one monospace font, ▶ and the bar on the station playing, the `⠋` spinner while connecting, an error line only when needed.
  - The app's theme travels in the link (`#amber.…`; none means Phosphor, so old links keep working; your own theme sends its base). A test keeps the page's six palettes in step with the theme files. No logo, or one on plain http or that fails to load: the station's initials.
  - As built: the player's title (in its top border) says ready, connecting (with the spinner), buffering, playing, paused or stopped. Logos under 32 px stay initials. The page's colours are the theme files' own (`--page`, `--box`, `--text`, `--weak`, `--accent`, `--on-accent`, `--line`, `--focus`, `--selection`, `--warn`); stripes, faint frames and hovers are worked out with `color-mix`. The home page keeps Phosphor. Fixed on the way: Pause showed only once the sound started, "connecting" turned into "buffering" at once, pausing never said so, and a failed stream kept its Pause button.

### 3. Polish

- [x] **Theme order:** Classic, Amber, Phosphor, Catppuccin, Gruvbox, Paper (the light one last). Classic is the default (`theme::default_index`), on the site too: `style.css`'s `:root`, links without a theme (`share::DEFAULT_THEME`), the favicon and the browser bar. Theme files without a `base` still start from Phosphor, whose file sets every colour.
- [x] **Back to the station played last:** termamp opens with the playlist's cursor on it (if it's in the playlist); before anything has played, Space and Play play it, as the Play button says (Enter plays the row under the cursor); `autoplay = true` in `config.toml` plays it at start (off by default).
- [x] **Boxes with a line on the left only** (after trying no frames at all): it curves into a box's title, runs only beside what's inside, faint or in the focus colour. A column more room on the right; a blank row under every list's title from 32 rows.
- [x] **The station's star** is at the top right of its big name, level with the capitals and two thirds as tall: whole and lit when it's in the playlist, an outline when it isn't. In pixels where images show, else a `★` on the letters' first row. Tried and left out: smaller ones (under 9 pixels it doesn't look like a star), a bigger one of coarse dots (it never lined up with the letters), one before the tags, a bookmark, and a heart (the lists have ★ for stations and ♥ for songs).
- [x] **The station's name in one font** (large, dots and slim are gone, and `T` and a click on the name with them): small block letters, three rows a line, on one line or two. Six rows are kept for the name whatever it is, so the tags stay on one row; a one-line name is right over them. In a window under 44 rows the equalizer has a row less for it. Tried and left out: small dots (braille).
- [x] **The equalizer:** thin, LED and off; the wide style is gone (without gaps it looked like thin). The bars sit side by side and fill the width (columns left over are shared among them). Off, it keeps its place, so nothing moves, and all of it lights up and can be clicked; in a short window it gives up all rows but one.
- [x] **The play buttons:** Play/Pause first, on a block of colour with half a column more at each end (`▐ ❚❚ Pause ▌`); then Previous and Next, only their symbols, side by side (`‹‹  ››`), so it stands out; they fill with the accent colour under the pointer. Tried and left out: `|◀ ▶|`, and outlines with rounded corners (three rows tall, and a filled one can't be round).
- [x] **Looking a song up:** Spotify (`s`) and Apple Music (`a`), YouTube (`y`) and YouTube Music (`m`), Bandcamp (`b`) and SoundCloud (`c`), a pair to a row. Tried and left out: Deezer, Tidal, Amazon Music, Qobuz.
- [x] **The weather by the globe:** at the bottom of the box, the place and the time, and under a short faint line (the globe in the middle of what's left) a picture of the weather on two rows with the temperature and the words beside it. The pictures are drawn in braille dots, as the globe is (not one-column symbols such as ☁), and move three times round when a station starts or the weather changes (the temperature too), then rest: sun, moon, sun or moon behind a cloud, cloud, fog, rain, snow, storm. The sun or the moon by where the sun is now, as the globe works it out. Words too long for the box are left out. Where there's no globe, words alone. `w`, or a click on the weather: °C (the default) or °F, remembered; the weather is always fetched in °C, so it changes at once. With motion off, the pictures rest.
- [x] **The motion setting:** all motion is optional, and on by default. One setting turns it all off: effects B and C, the glitch, the stars' twinkle, the globe's turn (it jumps instead), the pulsing dot, a long name's scrolling (cut with "…" instead). It's kept with the other settings and shown in the help. The equalizer keeps its own `e`, as off is one of its styles. As built: the key is `x` ("Motion off. Press x to bring it back."); `Look::still`, saved as `still` in the settings (a file without it has motion on). What it stops today: the globe's turn (even one under way), the pulsing dot, the song title's scrolling, and the weather's pictures, which show at rest. The spinner stays, as it says something's happening. The stars and effects B and C, when they come, check `still` too.
- [x] **Stars by the globe:** at night where the station is, stars beside the globe, in the space around it, in braille dots like the globe. They twinkle, subtly: now and then one star, slowly (an exception to the effects' rule that nothing loops but the sound). Frames only while one twinkles; off with the motion setting. They come at sunset itself, not at the next weather request. As built: one dot in about one empty cell in eleven, in the night coasts' faint colour, always the same cells; every nine seconds one star brightens over 1.5 s (dim, bright, dim), so four frames each time. Night is worked out from the sun, so the stars come with the minute's redraw at sunset. With motion off they stay, still.
- [x] **Pixels where images show** (Ghostty, kitty, WezTerm, iTerm2, Windows Terminal; half blocks or braille elsewhere): the globe, and the station's name in a better font. No station logos, no comet. In two steps:
  - [x] **The globe in pixels.** As built: `ratatui-image` 12 (MIT) asks the terminal at start and sends the picture its way; `image` holds the pixels (PNG only, for iTerm2). The globe (`globe/sphere.rs`) is pixel art, to keep the TUI feel: 4 × 8 blocks a cell (twice braille's dots each way), flat colours (the sea in the selection's colour, the land in the equalizer's, the night side most of the way to the box's colour), an outline a block wide, day and night dithered where the sun sets, the station and your city as round dots with a dark ring. Tried and left out: a smooth, shaded sphere (not the TUI look), and 2 × 4 blocks a cell (too coarse). The land from Natural Earth (public domain), a 64 KB picture of the world (`assets/land.pbm`). Painted in the tick, only when what it shows changes. Where the terminal answers half blocks only, and in a terminal under a popup, the braille globe. When the window changes size, the pictures are painted in the new one in the same drawing. `--no-pixels` keeps the dots. The program went from 9.2 MB to 9.8 MB.
  - [x] **The station's name in a better-looking font:** where images show, drawn in pixels like the globe, from a pixel font with more detail than today's 3 × 5 letters and a licence that fits MIT; the same rows as now, so nothing else moves. Elsewhere, today's block letters. As built: Jersey 15 (OFL; its licence is in `assets/title-font-OFL.txt`), made into a data file at its pixel size, 27 px (`assets/title.txt`, 287 characters: Latin and its accented letters), so no font crate; in the station's own case; one of its pixels to a block of the globe's grid, so a line (accents to descenders) is exactly 3 rows. `pixels.rs` holds what the globe and the name share; `bigtext::fit` breaks both fonts' lines. Tried and left out: Press Start 2P and Departure Mono (too wide for most names on one line), Jersey 10, Pixelify Sans, Micro 5, Handjet, VT323.
- [x] **Effects B:** columns slide, a new song title types in. As built (`effects.rs`): the clock's tick sees what changed on screen and starts the effect, so nothing else knows about them; drawing draws the screen as it will be, then moves it back to where the effect is. 250 ms for the columns, 400 for the title. The columns slide as one strip, by the columns that go or come. Pausing, buffering or resizing starts nothing. Tried and left out: popups growing, the help sliding up and the QR code drawing in; popups open at once. Left out: `tachyonfx` (six packages, 34,000 lines: it fades and covers cells where they are, and doesn't move or squash what's drawn, which one function of ours does).
- [x] **Effects C:** static or a glitch on a station change, a boot sequence (any key skips it), the screen collapsing on quit. As built: static, not a glitch: on the letters of the station's name only (some of their dots dim, some out), not the space around them nor the star; 400 ms, clearing in eight steps, in the picture where the name is in pixels. Tried and left out: static over the name's width, and over the whole space kept for it. The boot sequence is a second long, the one exception to the 400 ms: five lines that say how things are (the version, the speakers, ffmpeg, the playlist, the directory), then the screen opens from a line in the middle, like an old television. The key or click that skips it does nothing else (`q` quits). `q` stops the sound at once, and the screen collapses in 350 ms; another key closes it at once. While the whole screen moves, the globe and the name aren't pictures. The CPU: the same as before when idle (0.6%) and while playing (8%). The program grew by 21 KB.
- [x] **A friendly introduction** for new users (an empty playlist), in four steps: tick what you like (16 genres); local radio, if you want it; untick any of the up to ten stations it offers, or swap one for another with `s`; then how to play, add, remove and the rest. Enter plays the first, so it's four times Enter to the music. As built: the most played alone recommended the same few stations with sixty tags for everything, so a station's plays count by how many of its tags are the genre's. Local radio is a question of its own: near your city, anywhere in the country, in another country (type to find it), or none. Your city is only a guess from the time zone, and may not be known yet, hence the choice of a country. A local station is second of the ten, so it's there however many genres are ticked. A swapped one is for the same wish (local for local, jazz for jazz); `r` swaps all the unticked ones, or all of them. Tried and left out: unticking one brought another by itself. With a playlist, only the last step, after each update.
- [x] **Tags that say nothing about a station** (the stream's format and bitrate, a frequency, "radio", "live") don't count in More like this and don't show under the name. FIP is tagged `hls` and `m3u8`; few stations are, and a rare tag counts most, so it suggested unrelated stations from Poland, Brazil and China. The search (`#flac`) and All tags still have them.
- [x] **Small things on the screen:** a search with more than it shows says "500+", and one with nothing says what to try instead. The dot at the top turns red when a station won't play. A station without a town or region has its country's name by the globe ("UK", not "GB"). The help's columns stay apart. The equalizer's marks no longer look like a line under the tags. A town too long for the globe's box makes way for the country's name ("UK"), and "City of Westminster" is Westminster.
- [x] **AAC stations start at once.** Many stations (8 of the 59 popular ones tried, KEXP too) mark their AAC as MPEG-2, which symphonia doesn't look for. They waited for 256 KB, then went to ffmpeg, and without ffmpeg they didn't play; now and then one failed with "could not decode the stream". Now they're marked as MPEG-4 on the way in (`adts.rs`): KEXP starts in 2 seconds instead of 7, without ffmpeg.
- [ ] **Better first stations.** The introduction picks them by how much they're played. Instead, a list of the best ones by genre and country, each tried by ear: rock and alternative first, then pop.

The rules: 150 to 400 ms (the boot sequence a second); nothing loops except what shows the sound, and the stars' subtle twinkle; frames only while something moves; measure the CPU. Any of these can move to after the launch.

### 4. A code review

After the polish, before the installs: the whole code read again, to make it better and shorter. One change at a time, each tried in the app.

- [x] **Better:** bugs, unclear code, needless work. All four crates read. Fixed:
  - **At the start:** every start asked radio-browser for Top stations, though the saved list has them (now only when there's no saved list). After the start, → on the first genre did nothing until the cursor moved.
  - **Playing:** a station that dropped was tried again once, not three times, if the first try failed. Changing station froze the app while ffmpeg was slow to quit (up to 5 s in a test). Plugging in headphones showed a problem that wasn't one.
  - **The search:** a search online that failed said "Searching…" for good, and a new one could show the last one's stations. `1` to `9` moved the cursor in the search results, not in the playlist. The weekly station list moved the cursor and the keys to the top of the results. On Windows, a `#` typed with AltGr was ignored.
  - **The rest:** the globe was flat in fonts whose cells aren't exactly twice as tall as wide (now it goes by the font's real shape). With the equalizer off, the screen was drawn 30 times a second even when paused. Ctrl and a letter did what the letter does. The QR picker crashed in a window a few columns wide. Error messages about the station list spoke of a station.
  - **Speed:** nothing slow is left to fix: with 69,000 stations a whole screen takes 0.6 ms to draw, all the lists 0.1 ms to build again, a search 12 ms.
- [x] **Less code of our own:** ready crates where they replace code we wrote, and ratatui's own widgets where they'd do. A crate earns its place when it removes clearly more than it adds, keeps the program under 15 MB, and has a licence that fits MIT.
  - **Replaced:** the scroll bars and centring the popups (ratatui); reading colours, and the empty parts of the frames (ratatui); base64 in the QR code's link, and what's safe in a web link (`base64`, `percent-encoding`: both were in the program already, for the web requests); cutting text to fit (`unicode-truncate`, there for ratatui); opening the browser (`open`: new, small, and it works on more Linux systems). A list's rows are drawn directly, without ratatui's `Table`, which only laid them out again. Earlier: the copying from term.fm is gone; the letters and the short country names are data files; `icy.rs` is half as long.
  - **Fixed on the way:** a search longer than its box shows its end as you type.
  - **Left out:** `tui-input` (it adds a cursor to move, not less code), `textwrap` (a package for one function of 15 lines; ratatui's own count is marked unstable, which could break `cargo install`), `tui-qrcode` and `qrcode`'s own drawing (about as long as ours), `ansi_colours` (its licence, LGPL), `supports-color` (it knows fewer terminals), the `icy-metadata` crate (it loses accented titles from older stations, and holds the sound back on slow streams).
  - **Kept:** searching online until the first download is done, as it's all a new user has to play.
- [x] **The line budgets:** tried, then dropped. A limit for each crate got in the way of parts the app needs. `scripts/loc.sh` still counts the lines, on GitHub too; the program people download stays under 15 MB.
- [x] **Tools:** `cargo machete` found two unused crates, now gone. `cargo deny` found an old `serde` and `serde_json` (updated), and licences that all fit MIT; it runs on GitHub on every push (`deny.toml`). `cargo bloat` found no one big part, but 2 MB of debugging names: the download has its own build (`--profile dist`), 7.0 MB, not 9.9. From clippy's stricter lints, five stay on, with one of Rust's, and `unsafe` code is forbidden; the rest are off, as they'd add code without making it better.

### 5. Open source

Moved ahead of the QR picker, so the QR code and the web player can be tried live on termamp.com.

- [x] The repo, `vasilgen/termamp`.
- [x] Pages on: the source "GitHub Actions", the domain `termamp.com`, HTTPS. The site is live.
- [x] Check a QR code on a phone: it opens the player on termamp.com, still the old one until change 3.

### 6. The desktop app

termamp in its own window, for Windows and macOS: the same app, opened like any program, for people who never use a terminal. It keeps the TUI look: the screen is still text cells in one monospace font, drawn into the window, and the globe is a picture in it.

- [x] **A window for the app** (`crates/desktop`, `cargo desktop`): the same `State`, `update` and screen code; the window's keys, mouse and size go into the same `App::handle`. We draw the cells ourselves, with `winit` (the window), `softbuffer` (the pixels) and `cosmic-text` (the letters). No web view (no Tauri, no Electron).
  - **Tried:** `soft_ratatui` (no letters outside its font, gaps in the lines), `egui_ratatui` (over twice the work for the processor, and the app froze while its window was covered) and `ratatui-wgpu` (an Arabic name turned its whole row around; 3 MB more). Ours shows every script and joined lines.
  - **Numbers:** 9.6 MB to download, open in 0.3 s, about 15% of one processor core while the equalizer moves in a large window, and nothing drawn while it's covered.
  - **Fixed on the way:** the introduction would have opened again at each change between the two apps. On Windows, ffmpeg would have opened a terminal window of its own.
  - **Not yet:** it hasn't run on Windows or Linux. Search results colour the found letters, but not in Arabic and Hebrew, which are drawn whole. Typing Chinese, Japanese or Korean in the search needs the system's input method.
- [x] **The globe and the name stay in pixels under a popup,** faded with the rest, so the screen doesn't jump when one opens. Only in the window: in a terminal a popup would have to cover a part of a picture, so there they turn into dots and letters. Nor do they turn into those for a moment while the window is resized, and the equalizer's bars stretch instead of dropping to nothing.
- [x] **Arabic and Hebrew** read from the right, with Arabic's letters joined: in names, tags, songs and the search. As built (`rtl.rs`): each stretch of them is drawn as one piece, as wide as its cells, so the rest of the row stays where it is; a little larger than the rest, as they're narrower than their cells. Only in the window: some terminals do this themselves, and it can't be told which.
- [x] **The text's size:** Cmd (Ctrl on Windows) with + or −, and 0 for the first size, from 9 to 40 points, remembered. The first window is 1280 × 840 with text of 14 points (it was 1240 × 780 with 15): from 43 rows there's a blank row above and below the song, and there are 46 now. It fits a small laptop.
- [x] **A font in the app:** JetBrains Mono (OFL; the files without joined letters for code, 0.4 MB), so it looks the same everywhere. As built: neither it nor Cascadia Mono has the app's ★ ☆ ♡, which each computer would have drawn from its own fonts, so nine symbols come from JuliaMono, in a file of 2 KB (`scripts/symbols.py`). Tried and left out: Cascadia Mono (1.2 MB; as many station names whole, about 95%, and the same number of columns and rows), and DejaVu Sans Mono for the symbols (its ☆ and ♡ are faint).
- [x] **The app's look as an app:** its icon, its name in the menu bar and the Dock or the taskbar, the window's size remembered. As built: the icon is the app's globe in pixels, half in the night, with a station on it, drawn by `scripts/icon.py` as the app paints it. `scripts/app.sh` makes `target/termamp.app`, where a Mac takes the name and the icon from (9.3 MB). The size is kept in `window.json`. Closing the window and Cmd+Q turn the screen off first, as `q` does; Quit in the Dock's menu ends it at once, as macOS takes the window away. Tried and left out: termamp's ◉, alone and around the globe, and the equalizer. On Windows the program file has the icon too (`build.rs`), not tried there yet.

### 7. Installs

Nothing paid: no Apple Developer Program, no bought Windows certificate.

- [ ] **The desktop app's installers,** built on a version tag. Made; to tick when they have run once on GitHub. As built (`.github/workflows/release.yml`): GitHub makes both, installs each on a new machine, checks that the app opens and stays open, and puts them in a draft of the release. Their names have no version, so the site's buttons can always point to the newest. No packaging tool: `cargo-packager` would add one and replace only `scripts/app.sh`, and `dist` is for command-line programs.
  - **macOS:** `termamp.app` in a `.dmg`, to drag into Applications (`scripts/app.sh dmg`, 7.8 MB): one file for Apple Silicon and Intel, so nobody has to know which they have. Signed ad hoc (free, and Apple Silicon needs a signature), not notarized (that takes the paid programme). Downloaded in a browser, macOS blocks it the first time: System Settings → Privacy & Security → Open Anyway, once (from macOS 15, Control-click → Open no longer does it). The site shows how, with pictures. The install script gets around it: files `curl` downloads aren't marked as from the internet.
  - **Windows:** a setup program (`scripts/windows.iss`, with Inno Setup, which GitHub's Windows machines have) with a Start-menu entry and an uninstall in Settings, for one person, so without an administrator. For 64-bit Intel and AMD; Windows 11 on ARM runs it too. Unsigned, a browser download gets SmartScreen's "Windows protected your PC": More info → Run anyway, once. Scoop and the PowerShell script get around it.
- [ ] **`dist`** builds the terminal app on a version tag: macOS (Apple Silicon, Intel), Linux (x86-64, ARM64; an older Ubuntu; ALSA), Windows (x86-64, ARM64). `scripts/package.sh` goes.
- [ ] **Licence notices** (`cargo about`) and the data credits in each download.
- [ ] **ffmpeg for Windows** in the downloader (a pinned build, checked by its SHA-256).
- [ ] **The commands:** `curl -fsSL https://termamp.com/install.sh | sh`, `brew install vasilgen/tap/termamp`, `irm https://termamp.com/install.ps1 | iex`, winget, Scoop, `cargo install termamp`.
- [ ] **A trial release** (`v0.1.1`) on a clean Mac, a Windows virtual machine and Linux.
- [ ] **The README, the site and DOCS.md** with the commands, and the site's download buttons for the desktop app.

### 8. The launch

- [x] **Videos and GIFs** (`web/media/`): a tour of the app (18 s), the globe, browsing, and the six themes. As built: the desktop app's own drawing, saved frame by frame with no window, so no frame is lost; real stations and songs. `scripts/videos.sh` makes them again. An MP4 and a still picture of each for the site; GIFs, and a picture of all six themes, for the README.
- [ ] A newsletter sign-up on the site (Buttondown or Kit), linked from the README and the help. The app collects nothing.
- [ ] **Counting users, from outside the app:** the app stays without telemetry. A cookieless counter on termamp.com (no cookies, no banner, nothing personal; it must ignore the part of the link after `#`, which holds the stations), so `/session` shows how often QR codes are opened. GitHub Pages gives no logs, so a counter script is the only way to count the site. The rest from the download numbers: GitHub's per release file, and crates.io's. The README's privacy section says what the site counts.
- [ ] The first release.

## Decisions

| Topic        | Decision |
| ------------ | -------- |
| Stack        | Rust only; ratatui; threads, no async; no web runtime |
| Interface    | The Elm architecture (as Redux), with no libraries |
| Desktop app  | A crate of its own, so the terminal app stays small. We draw the cells ourselves; `unsafe` code only in its one function for a macOS setting |
| Two at once  | Not made for it: each termamp saves its own playlist over the other's |
| Releases     | MIT; the terminal app, and the desktop app for Windows and macOS (installers). Unsigned or signed ad hoc: nothing paid to Apple or Microsoft |
| Site         | Static, on GitHub Pages |
| Server       | None (`ssh termamp.com` dropped) |
| Privacy      | No telemetry, no accounts, no ads. Users counted from outside the app: downloads, and a cookieless counter on the site |
| Out of scope | Song ripping, charging for the stations, relaying streams, phone apps, a web app |
| Size         | No bloat, and no line limits (dropped after trying them); the release program under 15 MB |

## Open questions

- To check on Windows and Linux: when the speakers go away, the sound may not come back until termamp starts again.
- The desktop app on Linux too (an AppImage or a `.deb`): little more work, if the window works there.
- Free signing for Windows: the SignPath Foundation signs open-source projects at no cost, which would take away SmartScreen's warning. To ask. Apple has no free way to notarize.
- To check: whether winget and a Homebrew cask from our own tap open the apps without the warnings.

- The Homebrew tap: `vasilgen/homebrew-tap` or a `termamp` organization.
- The newsletter service.
- The site counter, chosen at the launch: GoatCounter (open source) or Cloudflare Web Analytics.

## Done

- The README and this plan; Effects A and the ssh idea dropped; the sharing feature decided.
- The app as it is: about 60,000 stations, with a local copy of the directory; columns by genre and country; instant search; My stations, with `n`, `p` and `1`–`9`; Recent, Played songs and likes, More like this; the player with the name in big letters, an equalizer (peaks, afterglow) and a globe with the town, time and weather; the QR code to the phone; the mouse everywhere; six themes and your own; any window size; an introduction; ffmpeg when needed. The site: the home page and the phone player. Four crates, `core`, `audio`, `app` and `ui`.
