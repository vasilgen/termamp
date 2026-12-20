//! termamp: internet radio in the terminal. Stations from radio-browser.info.

mod action;
mod app;
mod globe;
mod keys;
mod lists;
mod look;
mod mouse;
mod player;
mod popups;
mod search;
mod settings;
mod shared;
mod state;
mod theme;
mod view;

use std::io::stdout;

use anyhow::{Context, Result};
use ratatui::crossterm::event::{DisableMouseCapture, EnableMouseCapture};
use ratatui::crossterm::execute;

const HELP: &str = "\
termamp: internet radio in the terminal

Usage: termamp [--no-mouse] [--colors 256|truecolor]

  --no-mouse          leave the mouse to the terminal (to select and copy text)
  --colors 256        use only the 256 standard colours (found by itself, normally)
  --colors truecolor  use every colour, for terminals that don't say they can
  --version           print the version

Favorites, recently played, settings and your own themes (themes/*.toml) are kept
in the data folder; set TERMAMP_HOME to keep everything in another folder.";

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|arg| arg == "--version" || arg == "-V") {
        println!("termamp {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }
    if args.iter().any(|arg| arg == "--help" || arg == "-h") {
        println!("{HELP}");
        return Ok(());
    }
    let mouse = !args.iter().any(|arg| arg == "--no-mouse");
    let depth = match args.iter().position(|arg| arg == "--colors").map(|i| args.get(i + 1).map(String::as_str)) {
        None => theme::Depth::detect(|name| std::env::var(name).ok()),
        Some(Some("256")) => theme::Depth::Ansi256,
        Some(Some("truecolor" | "24bit")) => theme::Depth::TrueColor,
        Some(_) => anyhow::bail!("--colors takes 256 or truecolor"),
    };

    // Open the speakers before taking over the terminal, so a failure prints normally.
    let engine = termamp_audio::Engine::new().context("termamp needs a working audio output")?;
    let paths = termamp_app::files::Paths::locate();
    let mut terminal = ratatui::init();
    if mouse {
        let _ = execute!(stdout(), EnableMouseCapture);
        // ratatui's panic hook restores the screen; also give the mouse back.
        let restore = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            let _ = execute!(stdout(), DisableMouseCapture);
            restore(info);
        }));
    }
    let result = app::App::new(engine, paths, depth).run(&mut terminal);
    if mouse {
        let _ = execute!(stdout(), DisableMouseCapture);
    }
    ratatui::restore();
    result
}
