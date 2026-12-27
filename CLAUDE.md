# termamp: notes for Claude

Read this, then PLAN.md (the plan, kept short), then the README and DOCS.md.
ELM-ARCHITECTURE.md is the plan the interface was rewritten from; DOCS.md explains the
result ("The Elm architecture").

## How we work

- **Ask before each commit.** Leave a finished change uncommitted, report it and offer a
  commit message. Commit only after the owner's yes, which covers that change and no
  other. In this project this replaces the "never commit" rule in the owner's general
  notes.
- **Pushing:** Claude may push other branches, but asks before each push to `main`, which
  also publishes the site. Never open pull requests.
- **The owner tests each change** before the next one starts. Claude runs the checks
  (fmt, clippy, tests, release build) and reports the results; the owner tries the app.
  End each piece of work with what to try in it (which keys, what should happen).
  Then wait for their go.
- **One plan item at a time,** unless the owner asks for more. Tick it in PLAN.md when
  it's done, and correct anything in the plan that turned out differently.
- **Docs change with the code,** in the same change:
  - **README.md:** short. What the app does, how to install and use it.
    No plans, phases or screen mock-ups (screenshots come
    later). No "Made with Claude" note, there or on the site.
  - **DOCS.md:** for beginners: the architecture, the crates, the code and the
    stack, explained from the start. Update it when files, crates or the flow change.
  - **PLAN.md:** plans, decisions, open questions. Keep it short: what we
    have, what's next, what's done. Write the decision, not who made it or when they
    said so.
- **Plain English** in docs and comments: short sentences, no jargon without an
  explanation.

## The code

- **Crates:** `core` (stations, the directory, weather, towns), `audio` (playing a
  stream), `app` (everything but the screen: library, settings, places, background
  jobs), `ui` (the screen, and the
  terminal app: package and command `termamp`), `desktop` (the same app in a window of
  its own: `termamp-desktop`). `web/` is the website, termamp.com: the home page, the
  player phones open (`session/`), and one shared stylesheet. Static files, no build
  step, no server. The player's link format must match `crates/app/src/share.rs`.
- **The brain has no UI.** `core`, `audio` and `app` never import ratatui. `ui` holds
  only what's on screen (cursor, scroll, hover, popups), `desktop` only the window.
- **`State` is pure:** keys, clicks and events go in, `Command`s come out, and `App`
  carries them out (`Command::Run(Job)` for background work). Keep it testable that way.
- **No bloat, but no line limits either.** A new part can take the lines it needs.
  `scripts/loc.sh` counts them. The program people download stays under 15 MB.
- **Delete before adding.** No abstraction with one user, no trait with one
  implementation, no new layer. No new dependency without a reason.
- **Assets live in the crate that uses them** (`crates/<crate>/assets/`), so the crates
  can be published.
- **Check:** `cargo test --workspace`, `cargo clippy --workspace --all-targets`, and run
  it (`cargo radio`, `cargo desktop`) to see a change working, not just the tests.
