//! The screen's cells, drawn into pixels. To ratatui this is a [`Backend`], as a terminal
//! is: it hands over the cells that changed. Lines, blocks and dots are drawn here, to
//! the edges of their cells, so they join. Letters come from the app's own fonts, and what
//! they haven't (other scripts, emoji) from the computer's, through cosmic-text.

use std::collections::HashMap;
use std::convert::Infallible;
use std::rc::Rc;
use std::sync::Arc;

use cosmic_text::fontdb::Source;
use cosmic_text::{Attrs, Buffer, Family, FontSystem, Metrics, Shaping, SwashCache, SwashContent, Weight, Wrap};
use image::RgbaImage;
use ratatui::backend::{Backend, ClearType, WindowSize};
use ratatui::buffer::{Cell, CellDiffOption, CellWidth};
use ratatui::layout::{Position, Rect, Size};
use ratatui::style::{Color, Modifier};
use termamp::pixels::FIRST_MARK;

/// The font for text, and the app's symbols it hasn't, from another one, so they look the
/// same on every computer. Their licences are in `assets/`.
const FONT: &str = "JetBrains Mono NL";
const SYMBOLS_FONT: &str = "termamp symbols";
const SYMBOLS: &str = "★☆♥♡♪♫◷⚑❚";
const FACES: [&[u8]; 3] = [
    include_bytes!("../assets/JetBrainsMonoNL-Regular.ttf"),
    include_bytes!("../assets/JetBrainsMonoNL-Bold.ttf"),
    include_bytes!("../assets/symbols.ttf"),
];
/// A row is this many times as tall as the text.
const ROW: f32 = 1.3;
/// Arabic and Hebrew letters are this many times as large as the rest, if they have the
/// room: they're narrower than their cells, and look small beside Latin ones. Larger, and
/// a row cuts off their tails.
const STRETCH: f32 = 1.15;

type Rgb = [u8; 3];
/// What a theme of yours calls the terminal's own colours: text, and what's behind it.
const INK: Rgb = [0xd8, 0xdc, 0xe4];
const PAPER: Rgb = [0x0f, 0x11, 0x16];

/// A letter (or a part of one, like an accent) as pixels, from the corner of its cell. In
/// colour, for emoji, four bytes a pixel; otherwise one, how much ink there is.
struct Glyph {
    left: i32,
    top: i32,
    width: usize,
    colour: bool,
    data: Vec<u8>,
}

pub struct Canvas {
    /// The window's size, and its pixels as `0x00RRGGBB`, row by row.
    size: (usize, usize),
    pixels: Vec<u32>,
    /// The text's size and a cell's, in pixels.
    text: f32,
    cell: (usize, usize),
    /// Where the first cell starts: what's left of the window goes around the cells.
    corner: (usize, usize),
    fonts: FontSystem,
    swash: SwashCache,
    /// The letters drawn so far, plain and bold.
    letters: [HashMap<String, Rc<[Glyph]>>; 2],
    /// The cells a picture goes in that changed (see [`Canvas::place`]).
    pictured: Vec<Position>,
}

impl Canvas {
    /// Without a size: see [`Canvas::resize`].
    pub fn new() -> Self {
        Self {
            size: (0, 0),
            pixels: Vec::new(),
            text: 0.0,
            cell: (1, 1),
            corner: (0, 0),
            fonts: FontSystem::new_with_fonts(FACES.map(|face| Source::Binary(Arc::new(face)))),
            swash: SwashCache::new(),
            letters: Default::default(),
            pictured: Vec::new(),
        }
    }

    /// For a window of `size` and text of `text`, in pixels. Everything has to be drawn
    /// again.
    pub fn resize(&mut self, text: f32, size: (usize, usize)) {
        if self.text != text {
            self.text = text;
            self.letters = Default::default();
            // Every letter is as wide as an M.
            let wide = self.shape("M", false, text, |buffer, _, _| buffer.layout_runs().next().map(|run| run.line_w));
            self.cell = (wide.unwrap_or(text / 2.0).round().max(1.0) as usize, (text * ROW).round().max(1.0) as usize);
        }
        let ((width, height), (across, down)) = (size, self.cell);
        self.size = size;
        self.corner = (width % across / 2, height % down / 2);
        self.pixels = vec![pack(PAPER); width * height];
    }

    pub fn pixels(&self) -> &[u32] {
        &self.pixels
    }

    /// How many times as tall as it's wide a cell is.
    pub fn aspect(&self) -> f64 {
        self.cell.1 as f64 / self.cell.0 as f64
    }

    pub fn cell_height(&self) -> f64 {
        self.cell.1 as f64
    }

    /// The column and row at a place in the window.
    pub fn cell_at(&self, x: f64, y: f64) -> (u16, u16) {
        let at = |place: f64, corner: usize, cell: usize| ((place - corner as f64) / cell as f64) as u16;
        (at(x, self.corner.0, self.cell.0), at(y, self.corner.1, self.cell.1))
    }

    /// Draws the pictures on screen, each in its area, in the cells that changed.
    pub fn place<'a>(&mut self, pictures: impl Iterator<Item = (Rect, &'a RgbaImage)>) {
        let changed = std::mem::take(&mut self.pictured);
        let (w, h) = self.cell;
        for (area, picture) in pictures {
            let (wide, tall) = (usize::from(area.width) * w, usize::from(area.height) * h);
            for &at in changed.iter().filter(|&&at| area.contains(at)) {
                let (x, y) = self.at(at.x, at.y);
                let (left, top) = (usize::from(at.x - area.x) * w, usize::from(at.y - area.y) * h);
                for (dx, dy) in (0..h).flat_map(|dy| (0..w).map(move |dx| (dx, dy))) {
                    let across = (left + dx) * picture.width() as usize / wide;
                    let down = (top + dy) * picture.height() as usize / tall;
                    let [r, g, b, there] = picture.get_pixel(across as u32, down as u32).0;
                    self.fill((x + dx, y + dy), (1, 1), if there > 0 { [r, g, b] } else { PAPER });
                }
            }
        }
    }

    /// Where a cell starts, in pixels.
    fn at(&self, column: u16, row: u16) -> (usize, usize) {
        (self.corner.0 + usize::from(column) * self.cell.0, self.corner.1 + usize::from(row) * self.cell.1)
    }

    /// Fills a rectangle, as much of it as is in the window.
    fn fill(&mut self, (x, y): (usize, usize), (width, height): (usize, usize), colour: Rgb) {
        let right = (x + width).min(self.size.0);
        for row in y..(y + height).min(self.size.1) {
            let row = row * self.size.0;
            self.pixels[row + x.min(right)..row + right].fill(pack(colour));
        }
    }

    /// Puts `much` ink (of 255) on a pixel.
    fn blend(&mut self, (x, y): (usize, usize), ink: Rgb, much: u8) {
        if much > 0 && x < self.size.0 && y < self.size.1 {
            let pixel = &mut self.pixels[y * self.size.0 + x];
            let under = unpack(*pixel);
            let much = u32::from(much);
            *pixel = pack(std::array::from_fn(|i| {
                ((u32::from(under[i]) * (255 - much) + u32::from(ink[i]) * much + 127) / 255) as u8
            }));
        }
    }

    fn draw_cell(&mut self, column: u16, row: u16, cell: &Cell) {
        let symbol = cell.symbol();
        let mark = symbol.chars().next().unwrap_or(' ');
        if mark >= FIRST_MARK {
            self.pictured.push(Position::new(column, row));
            return;
        }
        let ((w, h), (x, y)) = (self.cell, self.at(column, row));
        let wide = w * usize::from(cell.cell_width()).max(1);
        let (ink, paper) = (rgb(cell.fg, INK), rgb(cell.bg, PAPER));
        // At the window's edge, on to the edge itself.
        let (left, top) = (if column == 0 { 0 } else { x }, if row == 0 { 0 } else { y });
        let right = if x + wide + w > self.size.0 { self.size.0 } else { x + wide };
        let bottom = if y + h + h > self.size.1 { self.size.1 } else { y + h };
        self.fill((left, top), (right.saturating_sub(left), bottom.saturating_sub(top)), paper);
        if cell.modifier.contains(Modifier::UNDERLINED) {
            self.fill((x, y + h - h / 10 - 1), (wide, (h / 16).max(1)), ink);
        }
        if symbol == " " || self.draw_shape(mark, (x, y), ink) {
            return;
        }
        let bold = cell.modifier.contains(Modifier::BOLD);
        // A stretch of text from [`crate::rtl`] isn't kept: there's no end to them.
        let stretch = matches!(cell.diff_option, CellDiffOption::ForcedWidth(_));
        let glyphs = match self.letters[usize::from(bold)].get(symbol) {
            _ if stretch => self.glyphs(symbol, bold, wide, stretch).into(),
            Some(glyphs) => glyphs.clone(),
            None => {
                let glyphs: Rc<[Glyph]> = self.glyphs(symbol, bold, wide, false).into();
                self.letters[usize::from(bold)].insert(symbol.to_string(), glyphs.clone());
                glyphs
            }
        };
        for glyph in glyphs.iter() {
            for (i, dot) in glyph.data.chunks_exact(if glyph.colour { 4 } else { 1 }).enumerate() {
                let (dx, dy) = (glyph.left + (i % glyph.width) as i32, glyph.top + (i / glyph.width) as i32);
                if (0..wide as i32).contains(&dx) && (0..h as i32).contains(&dy) {
                    let (ink, much) = if glyph.colour { ([dot[0], dot[1], dot[2]], dot[3]) } else { (ink, dot[0]) };
                    self.blend((x + dx as usize, y + dy as usize), ink, much);
                }
            }
        }
    }

    /// Lays out `symbol` in text of this size, and hands it to `read`.
    fn shape<T>(
        &mut self,
        symbol: &str,
        bold: bool,
        text: f32,
        read: impl FnOnce(&Buffer, &mut FontSystem, &mut SwashCache) -> T,
    ) -> T {
        let (font, weight) = match (SYMBOLS.contains(symbol), bold) {
            (true, _) => (SYMBOLS_FONT, Weight::NORMAL), // it has no bold ones
            (false, true) => (FONT, Weight::BOLD),
            (false, false) => (FONT, Weight::NORMAL),
        };
        let look = Attrs::new().family(Family::Name(font)).weight(weight);
        let mut buffer = Buffer::new(&mut self.fonts, Metrics::new(text, self.cell.1 as f32));
        buffer.set_wrap(Wrap::None);
        buffer.set_text(symbol, &look, Shaping::Advanced, None);
        buffer.shape_until_scroll(&mut self.fonts, false);
        read(&buffer, &mut self.fonts, &mut self.swash)
    }

    /// What a cell says, as pixels, in the middle of its `room`. Letters of another font may
    /// be wider: those are made smaller. A `stretch` of right-to-left text starts at the
    /// left, a little larger.
    fn glyphs(&mut self, symbol: &str, bold: bool, room: usize, stretch: bool) -> Vec<Glyph> {
        let room = room as f32;
        let width = |buffer: &Buffer| buffer.layout_runs().next().map_or(0.0, |run| run.line_w);
        let wide = self.shape(symbol, bold, self.text, |buffer, _, _| width(buffer));
        let text = if stretch {
            self.text * (room / wide).min(STRETCH)
        } else if wide > room * 1.02 {
            self.text * room / wide
        } else {
            self.text
        };
        self.shape(symbol, bold, text, |buffer, fonts, swash| {
            let start = if stretch { 0.0 } else { (room - width(buffer)).max(0.0) / 2.0 };
            let runs = buffer.layout_runs();
            let glyphs =
                runs.flat_map(|run| run.glyphs.iter().map(move |glyph| glyph.physical((start, run.line_y), 1.0)));
            glyphs
                .filter_map(|glyph| {
                    let image = swash.get_image_uncached(fonts, glyph.cache_key)?;
                    Some(Glyph {
                        left: glyph.x + image.placement.left,
                        top: glyph.y - image.placement.top,
                        width: image.placement.width.max(1) as usize,
                        colour: image.content == SwashContent::Color,
                        data: image.data,
                    })
                })
                .collect()
        })
    }

    /// Draws a line, a block or braille dots. False if `mark` is none of them: a letter.
    fn draw_shape(&mut self, mark: char, (x, y): (usize, usize), ink: Rgb) -> bool {
        let (w, h) = self.cell;
        let eighths = |all: usize, n: u32| (all * n as usize + 4) / 8;
        let line = (w / 9).max(1);
        let code = u32::from(mark);
        match mark {
            '─' | '━' => {
                let thick = if mark == '━' { 2 * line } else { line };
                self.fill((x, y + (h - thick) / 2), (w, thick), ink);
            }
            '│' => self.fill((x + (w - line) / 2, y), (line, h), ink),
            '╭' | '╮' | '╯' | '╰' => self.draw_corner(mark, (x, y), line, ink),
            '▀' => self.fill((x, y), (w, eighths(h, 4)), ink),
            '▁'..='█' => {
                let tall = eighths(h, code - 0x2580);
                self.fill((x, y + h - tall), (w, tall), ink);
            }
            '▉'..='▏' => self.fill((x, y), (eighths(w, 0x2590 - code), h), ink),
            '▐' => self.fill((x + eighths(w, 4), y), (w - eighths(w, 4), h), ink),
            '▔' => self.fill((x, y), (w, eighths(h, 1)), ink),
            '\u{2800}'..='\u{28FF}' => {
                // Two columns of dots, numbered 1 2 3 7 and 4 5 6 8, a bit each.
                for (dot, column, row) in
                    [(0, 0, 0), (1, 0, 1), (2, 0, 2), (6, 0, 3), (3, 1, 0), (4, 1, 1), (5, 1, 2), (7, 1, 3)]
                {
                    if (code - 0x2800) >> dot & 1 == 1 {
                        self.draw_dot((x + (2 * column + 1) * w / 4, y + (2 * row + 1) * h / 8), ink);
                    }
                }
            }
            _ => return false,
        }
        true
    }

    /// A round dot, half as wide as its half of the cell.
    fn draw_dot(&mut self, (x, y): (usize, usize), ink: Rgb) {
        let size = (self.cell.0 as f64 / 4.0).round().max(1.0) as usize;
        let radius = size as f64 / 2.0;
        for (dx, dy) in (0..size).flat_map(|dy| (0..size).map(move |dx| (dx, dy))) {
            let out = (dx as f64 + 0.5 - radius).hypot(dy as f64 + 0.5 - radius);
            let much = (radius + 0.5 - out).clamp(0.0, 1.0);
            self.blend(
                ((x + dx).saturating_sub(size / 2), (y + dy).saturating_sub(size / 2)),
                ink,
                (much * 255.0) as u8,
            );
        }
    }

    /// A round corner: a quarter of a circle, and a straight line from it to the cell's
    /// edge above or below.
    fn draw_corner(&mut self, mark: char, (x, y): (usize, usize), line: usize, ink: Rgb) {
        let (w, h) = self.cell;
        let (right, down) = (matches!(mark, '╭' | '╰'), matches!(mark, '╭' | '╮'));
        // The middle of │ and of ─, which it joins.
        let middle = |all: usize| ((all - line) / 2) as f64 + line as f64 / 2.0;
        let (across, along) = (middle(w), middle(h));
        let radius = if right { w as f64 - across } else { across };
        let centre =
            (if right { across + radius } else { across - radius }, if down { along + radius } else { along - radius });
        for (dx, dy) in (0..h).flat_map(|dy| (0..w).map(move |dx| (dx, dy))) {
            let (px, py) = (dx as f64 + 0.5, dy as f64 + 0.5);
            let straight = if down { py > centre.1 } else { py < centre.1 };
            let off =
                if straight { (px - across).abs() } else { ((px - centre.0).hypot(py - centre.1) - radius).abs() };
            let much = (line as f64 / 2.0 + 0.5 - off).clamp(0.0, 1.0);
            self.blend((x + dx, y + dy), ink, (much * 255.0) as u8);
        }
    }
}

fn pack([r, g, b]: Rgb) -> u32 {
    u32::from_be_bytes([0, r, g, b])
}

fn unpack(pixel: u32) -> Rgb {
    let [_, r, g, b] = pixel.to_be_bytes();
    [r, g, b]
}

/// The themes' colours are all like this, or the terminal's own.
fn rgb(colour: Color, own: Rgb) -> Rgb {
    if let Color::Rgb(r, g, b) = colour { [r, g, b] } else { own }
}

impl Backend for Canvas {
    type Error = Infallible;

    fn draw<'a, I: Iterator<Item = (u16, u16, &'a Cell)>>(&mut self, cells: I) -> Result<(), Infallible> {
        for (column, row, cell) in cells {
            self.draw_cell(column, row, cell);
        }
        Ok(())
    }

    fn clear(&mut self) -> Result<(), Infallible> {
        self.pixels.fill(pack(PAPER));
        Ok(())
    }

    fn size(&self) -> Result<Size, Infallible> {
        Ok(Size::new((self.size.0 / self.cell.0) as u16, (self.size.1 / self.cell.1) as u16))
    }

    fn window_size(&mut self) -> Result<WindowSize, Infallible> {
        Ok(WindowSize { columns_rows: self.size()?, pixels: Size::new(self.size.0 as u16, self.size.1 as u16) })
    }

    // The rest is for a terminal's cursor and its scrolling: the app has neither.

    fn clear_region(&mut self, _: ClearType) -> Result<(), Infallible> {
        self.clear()
    }

    fn hide_cursor(&mut self) -> Result<(), Infallible> {
        Ok(())
    }

    fn show_cursor(&mut self) -> Result<(), Infallible> {
        Ok(())
    }

    fn get_cursor_position(&mut self) -> Result<Position, Infallible> {
        Ok(Position::ORIGIN)
    }

    fn set_cursor_position<P: Into<Position>>(&mut self, _: P) -> Result<(), Infallible> {
        Ok(())
    }

    fn flush(&mut self) -> Result<(), Infallible> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use ratatui::Terminal;
    use ratatui::style::{Style, Stylize};
    use ratatui::text::Line;
    use ratatui::widgets::{Block, BorderType};

    use super::*;

    const RED: Rgb = [200, 0, 0];
    const BLUE: Rgb = [0, 0, 90];

    /// A window of 10 × 4 cells, and a little left over.
    fn window() -> Terminal<Canvas> {
        let mut canvas = Canvas::new();
        canvas.resize(20.0, (0, 0));
        let (w, h) = canvas.cell;
        canvas.resize(20.0, (10 * w + 5, 4 * h + 7));
        Terminal::new(canvas).unwrap()
    }

    fn pixel(canvas: &Canvas, x: usize, y: usize) -> Rgb {
        unpack(canvas.pixels[y * canvas.size.0 + x])
    }

    fn on_blue() -> Style {
        Style::new().fg(Color::Rgb(200, 0, 0)).bg(Color::Rgb(0, 0, 90))
    }

    #[test]
    fn fills_the_window_and_knows_its_cells() {
        let mut terminal = window();
        terminal.draw(|frame| frame.render_widget(Block::new().style(on_blue()), frame.area())).unwrap();
        let canvas = terminal.backend();
        assert_eq!(canvas.size().unwrap(), Size::new(10, 4));
        assert!(canvas.pixels.iter().all(|&pixel| pixel == pack(BLUE)), "to the edges, around the cells too");
        assert!((1.5..3.0).contains(&canvas.aspect()));

        let (w, h) = (canvas.cell.0 as f64, canvas.cell.1 as f64);
        assert_eq!(canvas.cell_at(0.0, 0.0), (0, 0), "left of the first cell");
        assert_eq!(canvas.cell_at(2.0 + 3.5 * w, 3.0 + 1.5 * h), (3, 1));
    }

    #[test]
    fn frames_and_blocks_join() {
        let mut terminal = window();
        let frame = Block::bordered().border_type(BorderType::Rounded).style(on_blue());
        terminal.draw(|screen| screen.render_widget(frame, screen.area())).unwrap();
        let canvas = terminal.backend();
        let ((w, h), (left, top)) = (canvas.cell, canvas.corner);
        // Along the top line and the left one, from corner to corner, without a gap.
        let (x, y) = (left + (w - 1) / 2, top + (h - 1) / 2);
        assert!((left + w..left + 9 * w).all(|x| pixel(canvas, x, y) == RED));
        assert!((top + h..top + 3 * h).all(|y| pixel(canvas, x, y) == RED));
        assert_eq!(pixel(canvas, left, top), BLUE, "the corner is round");

        terminal.draw(|screen| screen.render_widget(Line::from("█▌▐▄").style(on_blue()), screen.area())).unwrap();
        let canvas = terminal.backend();
        assert!((left..left + w + w / 2).all(|x| pixel(canvas, x, top) == RED), "█▌ is one block");
        assert_eq!(pixel(canvas, left + 2 * w, top), BLUE, "▐ starts in the middle");
        assert_eq!((pixel(canvas, left + 3 * w, top), pixel(canvas, left + 3 * w, top + h - 1)), (BLUE, RED));
    }

    #[test]
    fn draws_letters_in_their_cells() {
        let mut terminal = window();
        // How much of a cell isn't its background.
        let mut ink = |text: Line<'static>| {
            terminal.draw(|frame| frame.render_widget(text.style(on_blue()), frame.area())).unwrap();
            let canvas = terminal.backend();
            let ((w, h), (left, top)) = (canvas.cell, canvas.corner);
            [0, 1, 2].map(|column| {
                let start = left + column * w;
                let pixels = (top..top + h).flat_map(|y| (start..start + w).map(move |x| (x, y)));
                pixels.filter(|&(x, y)| pixel(canvas, x, y) != BLUE).count()
            })
        };
        let plain = ink(" M ".into());
        assert!(plain[1] > 20 && plain[0] == 0 && plain[2] == 0, "{plain:?}");
        assert!(ink(" M ".bold().into())[1] > plain[1], "bold has more ink");
        assert!(ink(" ⠿ ".into())[1] > 0 && ink(" Ж ".into())[1] > 0);
    }

    #[test]
    fn right_to_left_text_leaves_nothing_behind() {
        let mut terminal = window();
        // The columns with something in them.
        let mut inked = |text: &'static str| {
            terminal
                .draw(|frame| {
                    frame.render_widget(Line::from(text).style(on_blue()), frame.area());
                    crate::rtl::join(frame.buffer_mut());
                })
                .unwrap();
            let canvas = terminal.backend();
            let ((w, h), (left, top)) = (canvas.cell, canvas.corner);
            let ink = |x: &usize| (top..top + h).any(|y| pixel(canvas, *x, y) != BLUE);
            (left..left + 10 * w).filter(ink).map(|x| (x - left) / w).max()
        };
        assert!(inked("רדיו חיפה").unwrap() > 4, "several cells wide");
        assert!(inked("רד").unwrap() < 2, "a shorter one: the rest is drawn over");
        assert!(inked("רדיו חיפה").unwrap() > 4);
        assert_eq!(inked("M    "), Some(0), "also where there were spaces, and are again");
    }

    #[test]
    fn has_the_apps_symbols() {
        let mut canvas = Canvas::new();
        for symbol in format!("{SYMBOLS}←↑→↓↗‹›⏎▲▶◉●•·…✓✗−–—“”").chars().map(String::from)
        {
            for bold in [false, true] {
                let font = canvas.shape(&symbol, bold, 20.0, |buffer, fonts, _| {
                    let glyph = &buffer.layout_runs().next().unwrap().glyphs[0];
                    (glyph.glyph_id > 0).then(|| fonts.db().face(glyph.font_id).unwrap().families[0].0.clone())
                });
                let own = font.as_deref().is_some_and(|font| font == FONT || font == SYMBOLS_FONT);
                assert!(own, "{symbol} is from {font:?}: add it to SYMBOLS, and run scripts/symbols.py");
            }
        }
    }

    #[test]
    fn draws_a_picture_when_it_changes() {
        let mut terminal = window();
        let area = Rect::new(2, 1, 3, 2);
        let picture = |[r, g, b]: Rgb| RgbaImage::from_pixel(12, 16, image::Rgba([r, g, b, 255]));
        let mut show = |mark: char, colour: Rgb| {
            terminal
                .draw(|frame| {
                    for at in area.positions() {
                        frame.buffer_mut()[at].set_char(mark);
                    }
                })
                .unwrap();
            terminal.backend_mut().place([(area, &picture(colour))].into_iter());
            let canvas = terminal.backend();
            let painted = canvas.pixels.iter().filter(|&&pixel| pixel == pack(colour)).count();
            (painted, 6 * canvas.cell.0 * canvas.cell.1)
        };
        let next = char::from_u32(u32::from(FIRST_MARK) + 1).unwrap();
        let (painted, all) = show(FIRST_MARK, RED);
        assert_eq!(painted, all, "its cells, and no others");
        assert_eq!(show(FIRST_MARK, BLUE).0, 0, "the same mark: it's there already");
        assert_eq!(show(next, BLUE).0, all);
    }
}
