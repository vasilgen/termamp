# The Elm architecture in termamp

A guide to the pattern we want termamp's interface to follow. Each part is compared with React and Redux, which many people already know. The first half explains the pattern with small examples. The second half shows what would change in our code, step by step.

**Status:** all of it was built on Dec 14, 2026. This file is the plan it was built from, kept for the record; the explanations now live in DOCS.md, "The Elm architecture". What turned out differently: `State` has 20 fields, not 16; `lists/` has a fourth file, `library.rs`; `look.rs` is at the top; the globe's turning and the weather's picture are in `on_tick`, and drawing returns what it noted (`Drawn`) instead of writing it.

1. [The idea](#1-the-idea)
2. [The pattern in one small program](#2-the-pattern-in-one-small-program)
3. [What's different from React](#3-whats-different-from-react)
4. [The Rust you need to read it](#4-the-rust-you-need-to-read-it)
5. [termamp today](#5-termamp-today)
6. [The five steps](#6-the-five-steps)
7. [Follow it through the app](#7-follow-it-through-the-app)
8. [How to add something new](#8-how-to-add-something-new)
9. [The rules](#9-the-rules)
10. [The order of the work](#10-the-order-of-the-work)

## 1. The idea

Elm is a language for web pages. Its way of building them inspired Redux, and it's popular for Rust apps too. It's a circle:

```
    STATE ─────────→ VIEW ─────────→ ACTION ────────→ UPDATE ───────→ COMMANDS
 what the app      draws the       you press a      changes the     play a stream,
    knows           screen         key or click        state         save a file…
      ↑                                                  │
      └──────────────────────────────────────────────────┘
```

Five words, each with a match in Redux:

| Here        | In Redux        | What it is                                          |
| ----------- | --------------- | --------------------------------------------------- |
| **State**   | the store       | Everything the app knows, in one place.             |
| **Action**  | an action       | Something you want, by name: `Next`, `ToggleGlobe`. |
| **update**  | the reducer     | The only place where the state changes.             |
| **Command** | a thunk         | Work outside the state: play a stream, save a file. |
| **view**    | your components | Draws the state, and never changes it.              |

**Why it's easy to follow:** everything goes round the same circle. To find out what a key does, find its action. To find out what an action does, find it in `update`. You don't need to look anywhere else.

## 2. The pattern in one small program

This is a complete radio in about 75 lines, except that it makes no sound. It has three keys: `n` for the next station, `+` for louder, `q` to quit.

```rust
use ratatui::Frame;
use ratatui::crossterm::event::{self, Event, KeyCode};
use ratatui::widgets::Paragraph;

const STATIONS: [&str; 3] = ["Jazz FM", "Radio Paradise", "SomaFM"];

// 1. STATE: everything the app knows.
#[derive(Default)]
struct State {
    playing: Option<usize>, // which station; None: nothing yet
    volume: u8,
}

// 2. ACTION: everything you can do.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Action {
    Next,
    VolumeUp,
    Quit,
}

// 3. COMMAND: work for the outside world.
#[derive(Debug, PartialEq)]
enum Command {
    Play(&'static str),
    SetVolume(u8),
    Quit,
}

// 4. UPDATE: the only place the state changes.
fn update(state: &mut State, action: Action) -> Vec<Command> {
    match action {
        Action::Next => {
            let next = state.playing.map_or(0, |at| (at + 1) % STATIONS.len());
            state.playing = Some(next);
            vec![Command::Play(STATIONS[next])]
        }
        Action::VolumeUp => {
            state.volume = (state.volume + 5).min(100);
            vec![Command::SetVolume(state.volume)]
        }
        Action::Quit => vec![Command::Quit],
    }
}

// 5. VIEW: the state, drawn. It can't change it: `&State`, not `&mut State`.
fn view(frame: &mut Frame, state: &State) {
    let station = state.playing.map_or("Nothing playing", |at| STATIONS[at]);
    let text = format!("♪ {station}\nvolume {}%\n\nn next   + louder   q quit", state.volume);
    frame.render_widget(Paragraph::new(text), frame.area());
}

// 6. KEYS: which key sends which action.
fn action_for(key: KeyCode) -> Option<Action> {
    match key {
        KeyCode::Char('n') => Some(Action::Next),
        KeyCode::Char('+') => Some(Action::VolumeUp),
        KeyCode::Char('q') => Some(Action::Quit),
        _ => None,
    }
}

// 7. THE LOOP: draw, wait for a key, update, carry out the commands.
fn main() -> std::io::Result<()> {
    ratatui::run(|terminal| {
        let mut state = State { playing: None, volume: 60 };
        loop {
            terminal.draw(|frame| view(frame, &state))?;
            let Event::Key(key) = event::read()? else { continue };
            let Some(action) = action_for(key.code) else { continue };
            for command in update(&mut state, action) {
                match command {
                    Command::Play(_station) => {}     // here: start the stream
                    Command::SetVolume(_volume) => {} // here: tell the speakers
                    Command::Quit => return Ok(()),
                }
            }
        }
    })
}
```

To try it: `cargo new mini && cd mini && cargo add ratatui`, paste it into `src/main.rs`, and `cargo run`.

### The same in React

Parts 1, 2 and 4 are `useReducer`:

```jsx
const initial = { playing: null, volume: 60 }

function reducer(state, action) {
  switch (action.type) {
    case 'next': {
      const next =
        state.playing === null ? 0 : (state.playing + 1) % STATIONS.length
      return { ...state, playing: next }
    }
    case 'volumeUp':
      return { ...state, volume: Math.min(state.volume + 5, 100) }
  }
}
```

Part 5 is the component, part 6 is `onKeyDown`, and part 7 is the work React does behind the scenes.

### What happens when you press `n`

1. The **loop** gets the key `n`.
2. **`action_for`** says: that's `Action::Next`.
3. **`update`** sets `playing` to the next station and returns `[Command::Play("Jazz FM")]`.
4. The **loop** carries out the command: it starts the stream.
5. The **loop** goes round, and **`view`** draws the new state.

### Why `update` doesn't play the station itself

It only says what should be played, and the loop does it. So `update` can be tested without internet or speakers, in three lines:

```rust
#[test]
fn next_plays_the_first_station_then_the_second() {
    let mut state = State::default();
    assert_eq!(update(&mut state, Action::Next), [Command::Play("Jazz FM")]);
    assert_eq!(update(&mut state, Action::Next), [Command::Play("Radio Paradise")]);
}
```

It's the reason reducers in Redux must be pure, and `fetch` goes in a thunk.

## 3. What's different from React

**The state is changed in place.** A reducer returns a copy (`{ ...state, volume }`). `update` just sets `state.volume`. Copies protect you from code that changes the state behind your back. Rust protects you another way, called **borrowing**: at any moment a value can have many readers (`&`) or one writer (`&mut`), but never both. Code that breaks this won't compile.

**Side effects are returned.** React has `useEffect`, and Redux has thunks. Here `update` returns a list of `Command`s. An empty list, `vec![]`, means there's nothing more to do.

**Components have no state of their own.** There's no `useState`. Even "is the help open?" is in `State`.

**The whole screen is redrawn every time.** So you don't need `key`, `memo` or dependency arrays. ratatui compares the new screen with the old one and sends the terminal only what changed.

**There's no `onClick`.** A terminal knows only that you clicked in column 15 of row 3. So while drawing, we note where each button went. A click looks that up (see [step 5](#step-5-components)).

**The parts of the state don't all hear every action.** In Redux every slice gets every action. Here `update` calls the right part by name, so in your editor you can jump straight to it.

## 4. The Rust you need to read it

**`enum` is a TypeScript union.** Each choice can carry its own data:

```ts
type Action = { type: 'next' } | { type: 'changeVolume'; by: number }
```

```rust
enum Action { Next, ChangeVolume(f32) }
```

**`match` is a `switch` that can't forget a case.** Leave one out and it won't compile. It also unpacks the data: here, `by`.

```rust
match action {
    Action::Next => …,
    Action::ChangeVolume(by) => …,
}
```

**`&` is read-only and `&mut` can change it.** This is the most useful thing to look for in our code. The first line tells you that `view` can't change anything, before you read a line of it:

```rust
fn view(frame: &mut Frame, state: &State)                             // only reads the state
fn update(state: &mut State, action: Action) -> Vec<Command>          // may change it
```

**`Option<T>` is `T | null`.** It's either `Some(value)` or `None`, and you have to check which.

## 5. termamp today

We have most of it already:

| The pattern | In termamp today                                                          |
| ----------- | ------------------------------------------------------------------------- |
| State       | `State`, in `state.rs`                                                    |
| Action      | **Missing.** Keys and clicks call the code they need directly.            |
| update      | `on_key`, `on_mouse` and others, in `state/`                              |
| Command     | `Command`, in `state.rs`. `App` carries them out (`execute` in `app.rs`). |
| view        | `ui::draw`, in `ui.rs` and `ui/`                                          |

Four things make it hard to follow:

1. **Five fields for one popup.** Each popup has its own field, and about 40 places check them.
2. **No actions.** A click on a hint pretends to be a key press. A click on a button goes a third way.
3. **One big `State`.** It has 51 fields, and all the code in seven files can change any of them.
4. **Features are scattered.** The QR code's logic is in `library.rs`, its keys in `keys.rs`, its clicks in `mouse.rs`, and its drawing in `popups.rs`.

A fifth is about drawing: most drawing functions get all of `State` and can change it.

## 6. The five steps

These are the five ideas; the order of the work is in [the last section](#10-the-order-of-the-work). After each piece of it the app runs as before, all the tests pass, and it's tried in the app before the next. The code shown as "After" is simplified.

### Step 1: one popup

Only one popup shows at a time, but nothing in the code says so.

**Now:** five fields.

```rust
pub struct State {
    pub popup: Option<FfmpegPopup>,
    pub intro: bool,
    pub help: bool,
    pub song_menu: Option<String>,
    pub qr: Option<Picker>,
    // …46 more
}

pub fn modal(&self) -> bool {
    self.popup.is_some() || self.intro || self.help || self.song_menu.is_some() || self.qr.is_some()
}
```

**After:** one field.

```rust
pub enum Popup {
    Intro,
    Help,
    SongMenu(String),    // the song to look up
    Qr(Picker),          // the stations ticked
    Ffmpeg(FfmpegPopup), // the station that needs it
}

pub struct State {
    pub popup: Option<Popup>,
    // …
}

pub fn modal(&self) -> bool {
    self.popup.is_some()
}
```

In TypeScript it would be `popup: { type: "help" } | { type: "qr", picker: Picker } | … | null`. Two open popups can't even be written down.

### Step 2: actions

**Now:** there are three ways to the next station.

```rust
// keys.rs: the key n
KeyCode::Char('n' | '>') => return self.step(1),

// mouse.rs: the button ››
Button::Next => self.step(1),

// mouse.rs: a click on the hint "n/p station" pretends you pressed n
if let Some(&(_, code)) = self.hits.keys.iter().find(|(area, _)| area.contains(at)) {
    return self.on_key(KeyEvent::from(code), now);
}
```

**After:** they all send `Action::Next`.

```rust
// action.rs: everything you can do, on one screen
pub enum Action {
    // Playing
    PlayPause,
    Next,
    Previous,
    ChangeVolume(f32),
    // The playlist and songs
    AddOrRemove,
    Like,
    Undo,
    // The look
    ToggleGlobe,
    // …
}

// keys.rs: which key sends which
KeyCode::Char('n' | '>') => Action::Next,
KeyCode::Char('m') => Action::ToggleGlobe,

// state.rs: what each one does
pub fn update(&mut self, action: Action) -> Vec<Command> {
    match action {
        Action::Next => self.step(1),
        Action::ToggleGlobe => self.toggle_globe(),
        // …
    }
}

// mouse.rs: a click sends the action of what's under it
match self.hits.action_at(at) {
    Some(action) => self.update(action),
    None => Vec::new(),
}
```

`Action` is then a table of contents for the whole app.

**Some keys depend on where you are.** → is `Next` in the playlist, and moves to the next column elsewhere. So `keys.rs` looks at the state before it picks the action.

**What stays special:** clicks on the volume bar and on a row of a list. For those, it matters exactly where you click.

**News from outside** isn't an action: the stream started, the weather came, a second passed. Those keep their own ways in, as today: `on_engine`, `on_done` and `on_tick`. `on_done` moves from `App` to `State`, so that all the decisions are in one place.

### Step 3: the state in parts

Redux calls these slices. Two exist already: `library` and `places`.

**After:**

```rust
pub struct State {
    pub player: Player,   // what's playing, the volume, the equalizer, ffmpeg
    pub lists: Lists,     // the columns and the boxes, and where the cursor is
    pub search: Search,   // the search box and its results
    pub library: Library, // the playlist, Recent and your songs (as today)
    pub places: Places,   // your city, the weather and towns (as today)
    pub globe: Globe,     // where it faces, and the weather's picture
    pub look: Look,       // the theme, °C or °F, the globe on or off
    pub popup: Option<Popup>,
    // …and 8 small ones, such as the message at the bottom and the clock
}
```

So 51 fields become 16. Names get shorter too: `search_text`, `search_active` and `search_due` become `search.text`, `search.active` and `search.due`.

Most actions need one part. When one needs several, `State` calls them in order:

```rust
fn play(&mut self, station: StationRef) -> Vec<Command> {
    self.player.start(&station);           // the player shows it, connecting
    self.library.played_station(&station); // it goes first in Recent
    self.lists.refresh(/* … */);           // and the lists show that
    vec![Command::Play(station), Command::SaveRecent]
}
```

This is the biggest step, so it goes one part at a time. **Lists are the hard one, so they come last:** they show what's in the other parts, so refreshing them needs those passed in (the `/* … */`).

### Step 4: a folder for each feature

**Now:** sorted by kind.

```
crates/ui/src/
  state.rs      state/keys.rs  library.rs  mouse.rs  playback.rs  search.rs  view.rs
  ui.rs         ui/hints.rs  lists.rs  map.rs  player.rs  playing.rs  popups.rs
  bigtext.rs  browse.rs  equalizer.rs  globe.rs  theme.rs  weather.rs  …
```

**After:** sorted by feature, as React projects often are.

```
crates/ui/src/
  app.rs        the loop, and carrying out commands
  action.rs     every action
  keys.rs       which key sends which action
  mouse.rs      which click sends which action
  state.rs      the state's parts, and update
  view.rs       the layout: which box goes where
  player/       state.rs  view.rs  equalizer.rs  bigtext.rs
  lists/        state.rs  view.rs  browse.rs
  search/       state.rs  view.rs
  globe/        state.rs  view.rs  weather.rs
  popups/       help.rs  qr.rs  song_menu.rs  intro.rs  ffmpeg.rs
  shared/       theme.rs, buttons, frames
```

Working on the QR code? Everything is in `popups/qr.rs`. This step only moves code.

### Step 5: components

Drawing functions that read like React components. First the play buttons, to judge the style; then everything else on the screen.

In React:

```jsx
function PlayButtons({ playing }) {
  return (
    <Row>
      <Button onClick={playPause}>{playing ? '❚❚ Pause' : '▶ Play'}</Button>
      <Button onClick={previous}>‹‹</Button>
      <Button onClick={next}>››</Button>
    </Row>
  )
}
```

Ours:

```rust
fn play_buttons(ui: &mut Ui, row: Rect, playing: bool) {
    let label = if playing { " ❚❚ Pause " } else { "  ▶ Play  " };
    let [play, previous, next] = Layout::horizontal([10, 4, 4]).areas(row);
    ui.button(play, label, Action::PlayPause);
    ui.button(previous, " ‹‹ ", Action::Previous);
    ui.button(next, " ›› ", Action::Next);
}
```

| React                    | Ours                                                   |
| ------------------------ | ------------------------------------------------------ |
| `{ playing }`, the props | `playing: bool`                                        |
| `<Row>`                  | `Layout::horizontal([10, 4, 4])`: how wide each one is |
| `<Button>`               | `ui.button`                                            |
| `onClick={next}`         | `Action::Next`                                         |

Besides `ui` and where to draw (`row`), it gets one `bool`: that's all it depends on. `ui` is what every component needs: the screen to draw on, where the pointer is, and a list of what can be clicked. And this is all of `<Button>`:

```rust
fn button(&mut self, area: Rect, label: &str, action: Action) {
    let hovered = self.pointer.is_some_and(|at| area.contains(at));
    let style = if hovered { Style::new().reversed() } else { Style::new() };
    self.frame.render_widget(Line::styled(label, style), area); // draw it
    self.hits.clicks.push((area, action));                      // its onClick
}
```

## 7. Follow it through the app

Three examples, as they'd work after the steps.

### You press `n`

| Where                | What happens                                                                                             |
| -------------------- | -------------------------------------------------------------------------------------------------------- |
| `app.rs`             | The terminal says: key `n`.                                                                              |
| `keys.rs`            | `n` is `Action::Next`.                                                                                   |
| `state.rs`, `update` | `Action::Next` calls `step(1)`. It finds the next station in the playlist and calls `play`.              |
| `state.rs`, `play`   | The player shows the station, connecting. Recent has it first. It returns `[Play(station), SaveRecent]`. |
| `app.rs`, `execute`  | `Play` starts the stream on another thread. `SaveRecent` writes the file.                                |
| `view.rs`            | The screen is redrawn: "connecting".                                                                     |
| _a second later_     | The stream says it's playing. `on_engine` marks the station as playing, and the screen is redrawn.       |

### You click `››`

| Where                | What happens                                                 |
| -------------------- | ------------------------------------------------------------ |
| `app.rs`             | The terminal says: a click in column 25 of row 14.           |
| `mouse.rs`           | Under it is `Action::Next`, noted when the button was drawn. |
| `state.rs`, `update` | From here on, the same as `n`.                               |

### The weather arrives

In React you'd use `useEffect` and `fetch`. Here:

| Where                 | What happens                                                                                                                       |
| --------------------- | ---------------------------------------------------------------------------------------------------------------------------------- |
| `state.rs`, `on_tick` | It runs many times a second. It asks `places` if any weather is due. It is, so it returns `Command::Run(Job::FetchWeather { … })`. |
| `app.rs`, `execute`   | Hands the job to a background thread. The app goes on as normal.                                                                   |
| _a moment later_      | The thread is done: `Done::Weather(…)`.                                                                                            |
| `state.rs`, `on_done` | Gives it to `places`, which keeps it.                                                                                              |
| `view.rs`             | The screen is redrawn, with the weather under the globe.                                                                           |

## 8. How to add something new

Say we want a mute key, `z`. (It's only an example.)

**1. Name it,** in `action.rs`:

```rust
Mute,
```

**2. Ask the compiler what's missing** (`cargo check`):

```
error[E0004]: non-exhaustive patterns: `Action::Mute` not covered
    match action {
          ^^^^^^ pattern `Action::Mute` not covered
```

It won't build until `Mute` does something.

**3. Say what it does,** in `player/state.rs`, with a new field, `muted: Option<f32>`, for how loud it was:

```rust
/// The sound off, or back on as loud as it was.
pub fn toggle_mute(&mut self) -> Vec<Command> {
    self.volume = match self.muted.take() {
        Some(before) => before,
        None => {
            self.muted = Some(self.volume);
            0.0
        }
    };
    vec![Command::SetVolume(self.volume)]
}
```

**4. Connect it,** in `update` (`state.rs`) and then in `keys.rs`:

```rust
Action::Mute => self.player.toggle_mute(),
```

```rust
KeyCode::Char('z') => Action::Mute,
```

**5. Test it:**

```rust
assert_eq!(state.update(Action::Mute), [Command::SetVolume(0.0)]);
assert_eq!(state.update(Action::Mute), [Command::SetVolume(0.6)]);
```

To make it clickable as well, one line in a component: `ui.button(area, "mute", Action::Mute)`.

## 9. The rules

1. **All the state is in `State`.** Components keep nothing.
2. **It changes in `update`,** and when there's news from outside (`on_engine`, `on_done`, `on_tick`). Drawing only reads it.
3. **Work outside the state is a `Command`.** `State` never plays, saves or fetches anything itself.
4. **Keys and clicks only send actions.** What an action does is in `update`.
5. **A component gets only what it needs,** rather than all of `State`.

And what we leave out, as it would be more to follow: Redux libraries, several stores, event buses, and hooks of our own.

## 10. The order of the work

**This was next in the plan** (Dec 11), before the rest of the polish. Steps 1 and 2 come first, across the whole app. Steps 3 to 5 go together, one part of the screen at a time, so each file is rewritten once:

| The work                           | Size                   | What to try                                |
| ---------------------------------- | ---------------------- | ------------------------------------------ |
| 1. One popup                       | Small, and less code   | Every popup: open it, use it, close it     |
| 2. Actions                         | Medium                 | Every key, and everything you can click    |
| 3. The player                      | Medium                 | The play buttons first; then all of it     |
| 4. The search                      | Small                  | Typing, `#tag`, clearing                   |
| 5. The globe and the weather       | Small                  | `m`, `w`, changing station                 |
| 6. The popups                      | Medium                 | Every popup again                          |
| 7. The header, the hints, the look | Small                  | The hints in each box, `t`                 |
| 8. The lists                       | Large, the hardest     | Browsing, sorting, the playlist, the mouse |
| 9. Finish                          | Small                  | Everything once more                       |

The app should look and work the same after each one. The code ends up about as long as it is now. What makes it safe is 60 tests of the state and the screen. Most press keys and look at what comes out, so the first two pieces barely touch them.

Decisions made before the work:

1. **When a second popup opens, should it replace the first?** It can only happen when a station turns out to need ffmpeg while you're in the help, say. _Decided Dec 14: replace it; the old popup doesn't come back._
2. **`Action`, or `Message` as Elm says?** _Decided Dec 14: `Action`, as in Redux._
