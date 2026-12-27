//! Records videos of the app: the real app, as its own window draws it, but with no
//! window. Each frame goes straight to ffmpeg, so none is lost. `scripts/videos.sh` makes
//! the videos of the website and the README with it.
//!
//! It follows steps, given as words:
//!
//! - `text:28 size:2560x1680`: the sizes of the text and the screen, in pixels
//! - `crop:0,2060,2000,540`: record only this part: left, top, width, height
//! - `see:Rock`: wait until this is on the screen (a minute at most); `_` is a space
//! - `song`: wait until the station plays and its song shows (12 seconds at most)
//! - `wait:1.5`: seconds
//! - `key:n key:enter type:#jazz`: press a key, type
//! - `to:KEXP`: move the pointer to this text. `#2` after it: the second one on the
//!   screen. `+0`: its first letter, not its middle
//! - `click`, and `off`: move the pointer away
//! - `rec:tour.mkv` and `cut`: start and end a video

use std::io::Write;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{SyncSender, sync_channel};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, anyhow, bail, ensure};
use ratatui::Terminal;
use ratatui::buffer::{Buffer, Cell};
use ratatui::crossterm::event::{Event, KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use termamp::app::App;
use termamp::pixels::Pixels;
use termamp::theme::Depth;
use termamp_app::files::Paths;
use termamp_audio::Engine;

#[allow(dead_code)]
#[path = "../../src/canvas.rs"]
mod canvas;
#[path = "../../src/rtl.rs"]
mod rtl;

const FPS: u32 = 30;
/// The pointer's outline, from its tip, in points; and how many pixels a point is.
const POINTER: [(f64, f64); 7] =
    [(0.0, 0.0), (0.0, 17.0), (4.0, 13.4), (6.7, 19.6), (9.5, 18.4), (6.8, 12.3), (12.2, 12.0)];
const POINT: f64 = 2.0;

struct Recorder {
    app: App,
    terminal: Terminal<canvas::Canvas>,
    text: f32,
    size: (usize, usize),
    /// Left, top, width, height.
    crop: Option<[usize; 4]>,
    /// Where the pointer is, in pixels, if it's on the screen.
    pointer: Option<(f64, f64)>,
    /// When the next frame is due.
    next: Instant,
    video: Option<Video>,
}

/// A video being made. Its frames go to ffmpeg through a queue, on a thread of their own,
/// so they don't hold up the app.
struct Video {
    ffmpeg: Child,
    queue: SyncSender<Vec<u32>>,
    writer: JoinHandle<std::io::Result<()>>,
    frames: u32,
    /// Frames the computer was too slow for: with many, the video plays too fast.
    late: u32,
}

fn main() -> Result<()> {
    let pixels = Pixels::Window { aspect: 2.0 }; // until the first `size:`
    let mut app = App::new(Engine::new()?, Paths::locate(), Depth::TrueColor, Some(pixels));
    app.start();
    let mut recorder = Recorder {
        app,
        terminal: Terminal::new(canvas::Canvas::new())?,
        text: 28.0,
        size: (0, 0),
        crop: None,
        pointer: None,
        next: Instant::now(),
        video: None,
    };
    for step in std::env::args().skip(1) {
        recorder.step(&step).with_context(|| format!("at {step}"))?;
    }
    ensure!(recorder.video.is_none(), "the video has no cut");
    Ok(())
}

impl Recorder {
    fn step(&mut self, step: &str) -> Result<()> {
        let (what, how) = step.split_once(':').unwrap_or((step, ""));
        match what {
            "text" => self.text = how.parse()?,
            "size" => {
                let (width, height) = how.split_once('x').context("no x")?;
                self.size = (width.parse()?, height.parse()?);
                self.terminal.backend_mut().resize(self.text, self.size);
                self.terminal.clear()?;
                self.app.set_pixels(Pixels::Window { aspect: self.terminal.backend().aspect() });
            }
            "crop" => {
                let numbers = how.split(',').map(str::parse).collect::<Result<Vec<usize>, _>>()?;
                self.crop = Some(numbers.try_into().map_err(|_| anyhow!("four numbers"))?);
            }
            "see" => {
                let text = how.replace('_', " ");
                self.wait_until(60, |screen| screen.contains(&text))?;
            }
            "song" => self.wait_until(12, |screen| screen.contains('♪') && !screen.contains("connecting"))?,
            "wait" => self.wait(how.parse()?)?,
            "key" => self.key(match how {
                "enter" => KeyCode::Enter,
                "esc" => KeyCode::Esc,
                "down" => KeyCode::Down,
                "up" => KeyCode::Up,
                _ => KeyCode::Char(how.chars().next().context("no key")?),
            })?,
            "type" => {
                for letter in how.chars() {
                    self.key(KeyCode::Char(if letter == '_' { ' ' } else { letter }))?;
                    self.wait(0.1)?;
                }
            }
            "to" => {
                let (how, first) = how.strip_suffix("+0").map_or((how, false), |how| (how, true));
                let (text, nth) = match how.rsplit_once('#') {
                    Some((text, nth)) if !text.is_empty() => (text, nth.parse()?),
                    _ => (how, 1),
                };
                let to = self.find(&text.replace('_', " "), nth, first)?;
                self.glide(to)?;
            }
            "click" => {
                self.wait(0.1)?;
                self.mouse(MouseEventKind::Down(MouseButton::Left));
                self.frame()?;
            }
            "off" => {
                self.glide((self.size.0 as f64 * 0.8, self.size.1 as f64 + 60.0))?;
                self.pointer = None;
                self.mouse(MouseEventKind::Moved);
            }
            "rec" => self.record(how)?,
            "cut" => {
                let mut video = self.video.take().context("no video")?;
                drop(video.queue);
                video.writer.join().map_err(|_| anyhow!("the writer stopped"))??;
                ensure!(video.ffmpeg.wait()?.success(), "ffmpeg failed");
                println!("{} frames, {} late", video.frames, video.late);
            }
            _ => bail!("no such step"),
        }
        Ok(())
    }

    /// Draws the screen. `look` sees its cells.
    fn draw(&mut self, look: impl FnOnce(&Buffer)) -> Result<()> {
        let app = &mut self.app;
        self.terminal.draw(|frame| {
            app.draw(frame);
            look(frame.buffer_mut());
            rtl::join(frame.buffer_mut());
        })?;
        self.terminal.backend_mut().place(self.app.pictures());
        Ok(())
    }

    /// One frame: the app goes on, the screen is drawn and recorded, and we wait until
    /// the next one is due.
    fn frame(&mut self) -> Result<()> {
        self.app.update();
        self.draw(|_| {})?;
        let picture = self.video.is_some().then(|| self.picture());
        self.next += Duration::from_secs(1) / FPS;
        let now = Instant::now();
        if let (Some(video), Some(picture)) = (&mut self.video, picture) {
            video.queue.send(picture)?;
            video.frames += 1;
            video.late += u32::from(self.next < now);
        }
        thread::sleep(self.next.saturating_duration_since(now));
        self.next = self.next.max(now);
        Ok(())
    }

    fn wait(&mut self, seconds: f64) -> Result<()> {
        (0..(seconds * f64::from(FPS)).round() as u32).try_for_each(|_| self.frame())
    }

    /// Goes on until the text on the screen is as wanted, or for so many seconds.
    fn wait_until(&mut self, seconds: u32, wanted: impl Fn(&str) -> bool) -> Result<()> {
        for _ in 0..seconds * FPS {
            self.frame()?;
            if wanted(&self.rows()?.concat().concat()) {
                return Ok(());
            }
        }
        bail!("not in {seconds} seconds")
    }

    /// The text on the screen: its rows, each a list of its cells.
    fn rows(&mut self) -> Result<Vec<Vec<String>>> {
        let mut rows = Vec::new();
        self.draw(|buffer| {
            let row = |cells: &[Cell]| cells.iter().map(|cell| cell.symbol().to_string()).collect();
            rows = buffer.content.chunks(usize::from(buffer.area.width)).map(row).collect();
        })?;
        Ok(rows)
    }

    /// Where the `nth` such text on the screen is, in pixels: its middle, or its first
    /// letter.
    fn find(&mut self, text: &str, nth: usize, first: bool) -> Result<(f64, f64)> {
        let letters: Vec<String> = text.chars().map(String::from).collect();
        let rows = self.rows()?;
        let mut starts = rows.iter().enumerate().flat_map(|(y, row)| {
            row.windows(letters.len()).enumerate().filter(|(_, cells)| *cells == letters).map(move |(x, _)| (x, y))
        });
        let (x, y) = starts.nth(nth - 1).context("it isn't on the screen")?;
        let height = self.terminal.backend().cell_height();
        let width = height / self.terminal.backend().aspect();
        let across = if first { 0.5 } else { letters.len() as f64 / 2.0 };
        Ok(((x as f64 + across) * width, (y as f64 + 0.55) * height))
    }

    fn key(&mut self, code: KeyCode) -> Result<()> {
        self.app.handle(Event::Key(KeyEvent::new(code, KeyModifiers::NONE)));
        self.frame()
    }

    fn mouse(&mut self, kind: MouseEventKind) {
        let at = |(x, y): (f64, f64)| self.terminal.backend().cell_at(x, y);
        let (column, row) = self.pointer.map_or((u16::MAX, u16::MAX), at);
        self.app.handle(Event::Mouse(MouseEvent { kind, column, row, modifiers: KeyModifiers::NONE }));
    }

    /// Moves the pointer as a hand does: in a slight curve, slow at both ends.
    fn glide(&mut self, to: (f64, f64)) -> Result<()> {
        let from = self.pointer.unwrap_or((self.size.0 as f64 * 0.72, self.size.1 as f64 + 60.0));
        let (dx, dy) = (to.0 - from.0, to.1 - from.1);
        let bend = (from.0 + dx / 2.0 - dy * 0.09, from.1 + dy / 2.0 + dx * 0.09);
        let frames = FPS * 6 / 10;
        for frame in 1..=frames {
            let t = f64::from(frame) / f64::from(frames);
            let t = if t < 0.5 { 4.0 * t.powi(3) } else { 1.0 - (2.0 - 2.0 * t).powi(3) / 2.0 };
            let at = |a: f64, b: f64, c: f64| (1.0 - t).powi(2) * a + 2.0 * (1.0 - t) * t * b + t * t * c;
            self.pointer = Some((at(from.0, bend.0, to.0), at(from.1, bend.1, to.1)));
            self.mouse(MouseEventKind::Moved);
            self.frame()?;
        }
        Ok(())
    }

    /// Starts a video, without any loss: it's made smaller afterwards.
    fn record(&mut self, file: &str) -> Result<()> {
        let (width, height) = self.crop.map_or(self.size, |[_, _, width, height]| (width, height));
        let mut ffmpeg = Command::new("ffmpeg")
            .args(["-y", "-loglevel", "error", "-f", "rawvideo", "-pix_fmt", "bgra"])
            .args(["-s", &format!("{width}x{height}"), "-r", &FPS.to_string(), "-i", "-"])
            .args(["-c:v", "libx264rgb", "-preset", "ultrafast", "-qp", "0", file])
            .stdin(Stdio::piped())
            .spawn()
            .context("ffmpeg")?;
        let mut input = ffmpeg.stdin.take().context("no way in")?;
        let (queue, frames) = sync_channel::<Vec<u32>>(90);
        let writer = thread::spawn(move || {
            // Blue, green, red and an unused byte for each pixel.
            let bytes = |frame: Vec<u32>| frame.into_iter().flat_map(u32::to_le_bytes).collect::<Vec<u8>>();
            frames.into_iter().try_for_each(|frame| input.write_all(&bytes(frame)))
        });
        self.video = Some(Video { ffmpeg, queue, writer, frames: 0, late: 0 });
        self.next = Instant::now();
        Ok(())
    }

    /// The screen with the pointer on it, or the part to record.
    fn picture(&self) -> Vec<u32> {
        let (width, height) = self.size;
        let mut pixels = self.terminal.backend().pixels().to_vec();
        if let Some((left, top)) = self.pointer {
            for (dx, dy) in (-4..45).flat_map(|dy| (-4..30).map(move |dx| (dx, dy))) {
                let (x, y) = (left as i64 + dx, top as i64 + dy);
                if (0..width as i64).contains(&x) && (0..height as i64).contains(&y) {
                    let pixel = &mut pixels[y as usize * width + x as usize];
                    *pixel = pointer((dx as f64 / POINT, dy as f64 / POINT), *pixel);
                }
            }
        }
        match self.crop {
            Some([x, y, w, h]) => {
                pixels.chunks(width).skip(y).take(h).flat_map(|row| &row[x..x + w]).copied().collect()
            }
            None => pixels,
        }
    }
}

/// The pointer over a pixel: black with a white edge, at a place in points from its tip.
fn pointer((x, y): (f64, f64), under: u32) -> u32 {
    let mut inside = false;
    let mut distance = f64::MAX;
    for (i, &(ax, ay)) in POINTER.iter().enumerate() {
        let (bx, by) = POINTER[(i + 1) % POINTER.len()];
        let along = ((x - ax) * (bx - ax) + (y - ay) * (by - ay)) / ((bx - ax).powi(2) + (by - ay).powi(2));
        let along = along.clamp(0.0, 1.0);
        distance = distance.min((x - ax - along * (bx - ax)).hypot(y - ay - along * (by - ay)));
        inside ^= (ay > y) != (by > y) && x < (bx - ax) * (y - ay) / (by - ay) + ax;
    }
    // How much of the pixel is in the black part, and in the white around it.
    let covered = |edge: f64| ((if inside { distance } else { -distance } + edge) * POINT + 0.5).clamp(0.0, 1.0);
    let mix = |shift: u32| {
        let under = f64::from(under >> shift & 0xff);
        let white = under + (255.0 - under) * covered(1.2);
        ((white * (1.0 - covered(0.0))) as u32) << shift
    };
    mix(16) | mix(8) | mix(0)
}
