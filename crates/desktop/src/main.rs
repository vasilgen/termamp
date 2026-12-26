//! termamp in a window of its own, for people who never use a terminal. The screen, the
//! keys and the mouse are the terminal app's ([`App`]). Here is the window: it hands the
//! app its keys, its mouse and its size, and shows the cells the app draws, as pixels
//! ([`Canvas`]).

// On Windows, no terminal window behind it.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod canvas;
mod rtl;

use std::num::NonZeroU32;
use std::ops::RangeInclusive;
use std::path::Path;
use std::sync::Arc;
use std::time::Instant;

use anyhow::{Result, anyhow};
use image::imageops::FilterType;
use ratatui::Terminal;
use ratatui::crossterm::event::{Event, KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use ratatui::layout::Margin;
use ratatui::widgets::{Paragraph, Wrap};
use softbuffer::{Context, SoftBufferError, Surface};
use termamp::app::{App, TICK};
use termamp::pixels::Pixels;
use termamp::theme::Depth;
use termamp_app::files::{Paths, load_json, save_json};
use termamp_audio::Engine;
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{MouseButton as Button, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{Key, ModifiersState, NamedKey};
use winit::window::{Icon, Window, WindowId};

use canvas::Canvas;

/// How big the text is at first, at the least and at the most, and the window at first and
/// at the least: all in points, which are several pixels on a sharp display. At first
/// there's room for blank rows around the song (from 43 rows), on a small laptop too.
const TEXT: f64 = 14.0;
const TEXTS: RangeInclusive<f64> = 9.0..=40.0;
const SIZE: LogicalSize<f64> = LogicalSize::new(1280.0, 840.0);
const SMALLEST: LogicalSize<f64> = LogicalSize::new(360.0, 240.0);

fn main() -> Result<()> {
    let mut desktop = Desktop::default();
    EventLoop::new()?.run_app(&mut desktop)?;
    desktop.problem.map_or(Ok(()), Err)
}

/// Gets the system's events. The window opens once the system says it can, and a problem
/// with it ends the program.
#[derive(Default)]
struct Desktop {
    open: Option<Open>,
    problem: Option<anyhow::Error>,
}

impl Desktop {
    /// `result`: whether it's time to close.
    fn close_if(&mut self, events: &ActiveEventLoop, result: Result<bool>) {
        let close = result.unwrap_or_else(|problem| {
            self.problem = Some(problem);
            true
        });
        if close {
            events.exit();
        }
    }
}

impl ApplicationHandler for Desktop {
    fn resumed(&mut self, events: &ActiveEventLoop) {
        if self.open.is_none() {
            let opened = Open::new(events).map(|open| self.open = Some(open));
            self.close_if(events, opened.map(|()| false));
        }
    }

    fn window_event(&mut self, events: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        if let Some(open) = &mut self.open {
            let result = open.on_event(event);
            self.close_if(events, result);
        }
    }

    fn about_to_wait(&mut self, events: &ActiveEventLoop) {
        if let Some(open) = &mut self.open {
            let result = open.tick();
            events.set_control_flow(ControlFlow::WaitUntil(open.due));
            self.close_if(events, result);
        }
    }

    fn exiting(&mut self, _: &ActiveEventLoop) {
        if let Some(open) = &self.open {
            open.remember(&Paths::locate().window);
        }
    }
}

/// The window, open.
struct Open {
    /// The app, or why it couldn't start: the window then says so.
    app: Result<App, String>,
    window: Arc<Window>,
    surface: Surface<Arc<Window>, Arc<Window>>,
    terminal: Terminal<Canvas>,
    /// How big the text is, in points ([`text_size`]).
    text: f64,
    /// Nothing of the window can be seen: nothing is drawn.
    covered: bool,
    /// When to update the app next.
    due: Instant,
    /// Shift, Ctrl, Alt and Cmd, if held.
    held: ModifiersState,
    /// The mouse pointer, in the window's pixels: another cell when the text's size changes.
    pointer: (f64, f64),
    /// How far the wheel turned, in rows: a trackpad sends parts of one.
    wheel: f64,
}

impl Open {
    fn new(events: &ActiveEventLoop) -> Result<Self> {
        let (size, text) = last(&load_json::<Vec<f64>>(&Paths::locate().window));
        // It shows once it's drawn, so it doesn't flash.
        let look = Window::default_attributes()
            .with_title("termamp")
            .with_inner_size(on_display(events, size))
            .with_min_inner_size(SMALLEST)
            // A Mac takes the icon from termamp.app (`scripts/app.sh`).
            .with_window_icon(if cfg!(target_os = "macos") { None } else { Some(icon()?) })
            .with_visible(false);
        let window = Arc::new(events.create_window(look)?);
        set_up_mac(&window);
        let context = shown(Context::new(window.clone()))?;
        let surface = shown(Surface::new(&context, window.clone()))?;
        let app = Engine::new().map_err(|error| format!("termamp needs a working audio output: {error:#}"));
        let mut open = Self {
            app: app.map(|engine| {
                // `fit` says how the cells are.
                let pixels = Pixels::Window { aspect: 2.0 };
                let mut app = App::new(engine, Paths::locate(), Depth::TrueColor, Some(pixels));
                app.start();
                app
            }),
            surface,
            terminal: Terminal::new(Canvas::new())?,
            text,
            covered: false,
            due: Instant::now(),
            held: ModifiersState::default(),
            pointer: (f64::MAX, f64::MAX),
            wheel: 0.0,
            window,
        };
        open.fit()?;
        open.window.set_visible(true);
        Ok(open)
    }

    /// For [`last`]: the text's size, and the window's, but not the whole display's, nor
    /// nothing (minimised, on Windows). If they can't be saved, they're as at first.
    fn remember(&self, path: &Path) {
        let mut size = self.window.inner_size().to_logical(self.window.scale_factor());
        if self.window.fullscreen().is_some() || size.width == 0.0 {
            size = last(&load_json::<Vec<f64>>(path)).0;
        }
        let _ = save_json(path, &[size.width, size.height, self.text]);
    }

    /// The window or the text has another size, or the display smaller or larger pixels.
    fn fit(&mut self) -> Result<()> {
        let size = self.window.inner_size();
        let (Some(width), Some(height)) = (NonZeroU32::new(size.width), NonZeroU32::new(size.height)) else {
            return Ok(()); // minimised, on Windows
        };
        shown(self.surface.resize(width, height))?;
        let canvas = self.terminal.backend_mut();
        canvas.resize((self.text * self.window.scale_factor()) as f32, (size.width as usize, size.height as usize));
        let aspect = canvas.aspect();
        self.terminal.clear()?;
        if let Ok(app) = &mut self.app {
            app.set_pixels(Pixels::Window { aspect });
        }
        self.mouse(MouseEventKind::Moved); // over another cell now
        self.draw()
    }

    fn draw(&mut self) -> Result<()> {
        match &mut self.app {
            Ok(app) => {
                self.terminal.draw(|frame| {
                    app.draw(frame);
                    rtl::join(frame.buffer_mut());
                })?;
                self.terminal.backend_mut().place(app.pictures());
            }
            Err(problem) => {
                self.terminal.draw(|frame| {
                    let text = Paragraph::new(format!("{problem}\n\nPress any key to close."));
                    let area = frame.area().inner(Margin::new(4, 2));
                    frame.render_widget(text.wrap(Wrap { trim: true }), area);
                })?;
            }
        }
        let mut buffer = shown(self.surface.buffer_mut())?;
        buffer.copy_from_slice(self.terminal.backend().pixels());
        self.window.pre_present_notify();
        shown(buffer.present())
    }

    /// About 30 times a second, and right after a key or a click.
    fn tick(&mut self) -> Result<bool> {
        let now = Instant::now();
        if now < self.due {
            return Ok(false);
        }
        self.due = now + TICK;
        let Ok(app) = &mut self.app else { return Ok(false) };
        if app.update() {
            return Ok(true);
        }
        if app.needs_draw() && !self.covered {
            self.draw()?;
        }
        Ok(false)
    }

    /// As `q` does. True when it's time to close: the screen turns off first.
    fn quit(&mut self) -> bool {
        self.due = Instant::now();
        self.app.as_mut().map_or(true, App::quit)
    }

    /// What the system says about the window. True when it's time to close.
    fn on_event(&mut self, event: WindowEvent) -> Result<bool> {
        match event {
            WindowEvent::CloseRequested => return Ok(self.quit()),
            WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. } => self.fit()?,
            WindowEvent::RedrawRequested => self.draw()?,
            WindowEvent::Occluded(covered) => {
                self.covered = covered;
                if !covered {
                    self.draw()?;
                }
            }
            WindowEvent::ModifiersChanged(held) => self.held = held.state(),
            WindowEvent::KeyboardInput { event, .. } if event.state.is_pressed() => {
                if closes(&event.logical_key, self.held) {
                    return Ok(self.quit());
                }
                if let Some(text) = text_size(&event.logical_key, self.held, self.text) {
                    self.text = text;
                    self.fit()?;
                } else if let Some(key) = key(&event.logical_key, self.held) {
                    self.due = Instant::now();
                    return Ok(match &mut self.app {
                        Ok(app) => app.handle(Event::Key(key)),
                        Err(_) => true,
                    });
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                self.pointer = position.into();
                return Ok(self.mouse(MouseEventKind::Moved));
            }
            WindowEvent::CursorLeft { .. } => {
                self.pointer = (f64::MAX, f64::MAX); // nothing lights up
                return Ok(self.mouse(MouseEventKind::Moved));
            }
            WindowEvent::MouseInput { state, button: Button::Left, .. } if state.is_pressed() => {
                self.due = Instant::now();
                return Ok(self.mouse(MouseEventKind::Down(MouseButton::Left)));
            }
            WindowEvent::MouseWheel { delta, .. } => {
                self.wheel += match delta {
                    MouseScrollDelta::LineDelta(_, rows) => f64::from(rows),
                    MouseScrollDelta::PixelDelta(by) => by.y / self.terminal.backend().cell_height(),
                };
                let kind = if self.wheel > 0.0 { MouseEventKind::ScrollUp } else { MouseEventKind::ScrollDown };
                for _ in 0..self.wheel.abs() as usize {
                    self.mouse(kind);
                }
                self.wheel %= 1.0;
            }
            _ => {}
        }
        Ok(false)
    }

    fn mouse(&mut self, kind: MouseEventKind) -> bool {
        let (column, row) = self.terminal.backend().cell_at(self.pointer.0, self.pointer.1);
        let event = MouseEvent { kind, column, row, modifiers: KeyModifiers::NONE };
        self.app.as_mut().is_ok_and(|app| app.handle(Event::Mouse(event)))
    }
}

/// How big the window and its text were when it closed last, from what
/// [`Open::remember`] saved: [`SIZE`] and [`TEXT`] at first.
fn last(saved: &[f64]) -> (LogicalSize<f64>, f64) {
    let size = if let [width, height, ..] = *saved { LogicalSize::new(width, height) } else { SIZE };
    (size, saved.get(2).map_or(TEXT, |text| text.clamp(*TEXTS.start(), *TEXTS.end())))
}

/// As much of a window's `size` as the display has room for.
fn on_display(events: &ActiveEventLoop, size: LogicalSize<f64>) -> LogicalSize<f64> {
    let Some(display) = events.primary_monitor() else { return size };
    let room = display.size().to_logical::<f64>(display.scale_factor());
    LogicalSize::new(size.width.min(room.width), size.height.min(room.height))
}

/// The icon, for the window and the taskbar, without the space around it that a Mac's has.
fn icon() -> Result<Icon> {
    const SIDE: u32 = 128;
    let icon = image::load_from_memory(include_bytes!("../assets/icon.png"))?.crop_imm(100, 100, 824, 824);
    let icon = icon.resize_exact(SIDE, SIDE, FilterType::Lanczos3).into_rgba8();
    Ok(Icon::from_rgba(icon.into_raw(), SIDE, SIDE)?)
}

/// softbuffer's errors can't go to another thread, which anyhow wants.
fn shown<T>(result: Result<T, SoftBufferError>) -> Result<T> {
    result.map_err(|error| anyhow!("Couldn't draw in the window: {error}"))
}

/// The keys that close a window: Cmd+W on a Mac (Cmd+Q is in the menu: [`set_up_mac`]), and Ctrl+W
/// or Ctrl+Q elsewhere. Alt+F4 comes as a click on the close button.
fn closes(key: &Key, held: ModifiersState) -> bool {
    let Key::Character(letter) = key else { return false };
    commands(held) && (letter == "w" || (letter == "q" && !cfg!(target_os = "macos")))
}

/// The text's new size, for the keys that change it, as in a browser: Cmd (elsewhere Ctrl)
/// and + or −, a point at a time, and 0 for the size at first. + is often Shift and =, so
/// = will do.
fn text_size(key: &Key, held: ModifiersState, now: f64) -> Option<f64> {
    let Key::Character(sign) = key else { return None };
    let size = match sign.as_str() {
        "+" | "=" => now + 1.0,
        "-" => now - 1.0,
        "0" => TEXT,
        _ => return None,
    };
    commands(held).then(|| size.clamp(*TEXTS.start(), *TEXTS.end()))
}

/// The key for what the window does itself is held: Cmd on a Mac, Ctrl elsewhere. There,
/// Ctrl and Alt together are AltGr, which types.
fn commands(held: ModifiersState) -> bool {
    if cfg!(target_os = "macos") { held.super_key() } else { held.control_key() && !held.alt_key() }
}

/// A key, as a terminal says it. None for what the app has no use for, and for keys that
/// mean something else in a window: those with Cmd or the Windows key, and Ctrl+C, which
/// copies.
fn key(key: &Key, held: ModifiersState) -> Option<KeyEvent> {
    if held.super_key() || (held.control_key() && *key == Key::Character("c".into())) {
        return None;
    }
    let code = match key {
        Key::Character(text) => KeyCode::Char(text.chars().next()?),
        Key::Named(NamedKey::Space) => KeyCode::Char(' '),
        Key::Named(NamedKey::Enter) => KeyCode::Enter,
        Key::Named(NamedKey::Escape) => KeyCode::Esc,
        Key::Named(NamedKey::Backspace) => KeyCode::Backspace,
        Key::Named(NamedKey::Tab) if held.shift_key() => KeyCode::BackTab,
        Key::Named(NamedKey::Tab) => KeyCode::Tab,
        Key::Named(NamedKey::ArrowUp) => KeyCode::Up,
        Key::Named(NamedKey::ArrowDown) => KeyCode::Down,
        Key::Named(NamedKey::ArrowLeft) => KeyCode::Left,
        Key::Named(NamedKey::ArrowRight) => KeyCode::Right,
        Key::Named(NamedKey::PageUp) => KeyCode::PageUp,
        Key::Named(NamedKey::PageDown) => KeyCode::PageDown,
        Key::Named(NamedKey::Home) => KeyCode::Home,
        Key::Named(NamedKey::End) => KeyCode::End,
        _ => return None,
    };
    let mut modifiers = KeyModifiers::NONE;
    modifiers.set(KeyModifiers::SHIFT, held.shift_key());
    modifiers.set(KeyModifiers::CONTROL, held.control_key());
    modifiers.set(KeyModifiers::ALT, held.alt_key());
    Some(KeyEvent::new(code, modifiers))
}

/// Two settings that winit hasn't. The window's colours are sRGB, as drawn: otherwise
/// macOS works out the display's own colours for every pixel of every frame, which takes
/// longer than all the rest. And Quit in the menu, or Cmd+Q, is a click on the red button:
/// otherwise macOS takes the window away at once, and nobody sees the screen turn off.
#[cfg(target_os = "macos")]
#[allow(unsafe_code)] // the only place in termamp
fn set_up_mac(window: &Window) {
    use objc2::sel;
    use objc2_app_kit::{NSApplication, NSColorSpace, NSView};
    use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};

    let Ok(RawWindowHandle::AppKit(handle)) = window.window_handle().map(|handle| handle.as_raw()) else { return };
    // SAFETY: winit gives the view of a window that's open, and this is the main thread,
    // where macOS wants its windows and menus changed: winit's events come only there.
    let view: &NSView = unsafe { handle.ns_view.cast().as_ref() };
    let Some(window) = view.window() else { return };
    // SAFETY: as above, and the colour space is one of the system's own.
    unsafe { window.setColorSpace(Some(&NSColorSpace::sRGBColorSpace())) };

    let menus = unsafe { NSApplication::sharedApplication(view.into()).mainMenu() };
    // SAFETY: as above. A window has `performClose:`, and this one stays open until
    // termamp ends.
    unsafe {
        let Some(menu) = menus.and_then(|menus| menus.itemAtIndex(0)?.submenu()) else { return };
        let quit = menu.itemArray().into_iter().find(|item| item.action() == Some(sel!(terminate:)));
        let Some(quit) = quit else { return };
        quit.setTarget(Some(&window));
        quit.setAction(Some(sel!(performClose:)));
        menu.setAutoenablesItems(false); // also while the window is minimised
    }
}

#[cfg(not(target_os = "macos"))]
fn set_up_mac(_: &Window) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn has_an_icon() {
        assert!(icon().is_ok());
    }

    #[test]
    fn says_keys_as_a_terminal_does() {
        let none = ModifiersState::empty();
        let typed = |text: &str| Key::Character(text.into());
        let code = |pressed: &Key, held| key(pressed, held).map(|key| key.code);
        assert_eq!(code(&typed("f"), none), Some(KeyCode::Char('f')));
        assert_eq!(code(&typed("L"), ModifiersState::SHIFT), Some(KeyCode::Char('L')));
        assert_eq!(code(&typed("é"), none), Some(KeyCode::Char('é')));
        assert_eq!(code(&Key::Named(NamedKey::Tab), ModifiersState::SHIFT), Some(KeyCode::BackTab));
        let up = key(&Key::Named(NamedKey::ArrowUp), ModifiersState::SHIFT).unwrap();
        assert_eq!((up.code, up.modifiers), (KeyCode::Up, KeyModifiers::SHIFT), "moves a station up");
        assert_eq!(key(&typed("u"), ModifiersState::CONTROL).unwrap().modifiers, KeyModifiers::CONTROL);

        // Not for the app: copying, and the system's own keys.
        assert_eq!(key(&typed("c"), ModifiersState::CONTROL), None);
        assert_eq!(key(&typed("m"), ModifiersState::SUPER), None);
        assert_eq!(key(&Key::Named(NamedKey::F5), none), None);

        let command = if cfg!(target_os = "macos") { ModifiersState::SUPER } else { ModifiersState::CONTROL };
        assert!(closes(&typed("w"), command) && !closes(&typed("w"), none));
    }

    #[test]
    fn changes_the_texts_size() {
        let command = if cfg!(target_os = "macos") { ModifiersState::SUPER } else { ModifiersState::CONTROL };
        let size = |text: &str, held, now| text_size(&Key::Character(text.into()), held, now);
        assert_eq!(size("+", command | ModifiersState::SHIFT, 15.0), Some(16.0));
        assert_eq!((size("=", command, 15.0), size("-", command, 15.0)), (Some(16.0), Some(14.0)));
        assert_eq!((size("0", command, 22.0), size("+", command, 40.0)), (Some(TEXT), Some(40.0)));
        assert_eq!(size("+", ModifiersState::empty(), 15.0), None, "the volume");
    }

    #[test]
    fn opens_as_it_closed() {
        assert_eq!(last(&[]), (SIZE, TEXT), "the first time");
        assert_eq!(last(&[900.0, 600.0]), (LogicalSize::new(900.0, 600.0), TEXT), "saved before the text had a size");
        assert_eq!(last(&[900.0, 600.0, 18.0]), (LogicalSize::new(900.0, 600.0), 18.0));
        assert_eq!(last(&[900.0, 600.0, 0.0]).1, 9.0, "still readable");
    }
}
