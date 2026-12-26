//! Pictures, where they can be shown: in a terminal that shows images (kitty's way,
//! iTerm2's or sixel), and in termamp's own window. The globe ([`crate::globe::sphere`])
//! and the station's name ([`crate::player::title`]) are pixel art, drawn in blocks of
//! 4 × 8 a cell, then made the size of the cells they fill.

use std::sync::atomic::{AtomicU16, Ordering};

use image::imageops::{FilterType, resize};
use image::{Rgba, RgbaImage};
use ratatui::buffer::Buffer;
use ratatui::crossterm::terminal::window_size;
use ratatui::layout::{Rect, Size};
use ratatui::widgets::Widget;
use ratatui_image::picker::Picker;
use ratatui_image::protocol::Protocol;
use ratatui_image::{Image, Resize};

use crate::theme::{Rgb, Theme};

/// Blocks to a cell, across and down: twice braille's dots each way, so there's detail,
/// and still a grid of pixels like the text around it.
pub const BLOCKS: (u16, u16) = (4, 8);

/// The first character that stands for a picture in the window's cells, from the part of
/// Unicode nobody else uses. There are 65,536.
pub const FIRST_MARK: char = '\u{F0000}';

/// Where the pictures are shown.
pub enum Pixels {
    /// A terminal that shows images, and how to send them. `main` asks it once, at start.
    Terminal(Picker),
    /// termamp's own window, which draws them itself ([`crate::app::App::pictures`]). Its
    /// cells are this many times as tall as they're wide.
    Window { aspect: f64 },
}

/// A picture, ready to be placed on the screen.
pub enum Picture {
    Terminal(Protocol),
    /// Its cells hold a character in its place, another for each picture. ratatui draws
    /// only the cells that change, so a new picture is drawn, and one that rests isn't.
    Window {
        blocks: RgbaImage,
        mark: char,
    },
}

impl Widget for &Picture {
    fn render(self, area: Rect, buffer: &mut Buffer) {
        match self {
            Picture::Terminal(protocol) => Image::new(protocol).render(area, buffer),
            Picture::Window { mark, .. } => {
                for at in area.intersection(buffer.area).positions() {
                    buffer[at].set_char(*mark);
                }
            }
        }
    }
}

/// How many times as tall as it's wide a cell is, so the globe is round. The window
/// knows; in a terminal it's from the window's size in pixels, or the answer at start. If
/// the terminal says neither, 2, near enough for most fonts.
pub fn cell_aspect(pixels: Option<&Pixels>) -> f64 {
    let font = match pixels {
        Some(Pixels::Window { aspect }) => return *aspect,
        Some(Pixels::Terminal(picker)) => Some(picker.font_size()),
        None => None,
    };
    let window = window_size().ok().map(|window| {
        let (width, height) = (f64::from(window.width), f64::from(window.height));
        height * f64::from(window.columns) / (width * f64::from(window.rows))
    });
    let font = font.map(|font| f64::from(font.height) / f64::from(font.width));
    window.into_iter().chain(font).find(|aspect| (1.5..=3.0).contains(aspect)).unwrap_or(2.0)
}

/// A picture of `blocks`, for `cells` columns and rows. Where nothing is drawn, it's the
/// box's colour (or nothing, where the box is the terminal's own). For a terminal, each
/// block is made the size it takes in its font. None if the terminal can't take it.
pub fn picture(pixels: &Pixels, mut blocks: RgbaImage, cells: (u16, u16), t: &Theme) -> Option<Picture> {
    static PAINTED: AtomicU16 = AtomicU16::new(0);

    let p = t.palette();
    if let Some(Rgb(r, g, b)) = p.panel.or(p.background) {
        for block in blocks.pixels_mut().filter(|block| block[3] == 0) {
            *block = Rgba([r, g, b, 255]);
        }
    }
    match pixels {
        Pixels::Terminal(picker) => {
            let font = picker.font_size();
            let (width, height) = (u32::from(cells.0 * font.width), u32::from(cells.1 * font.height));
            let sized = resize(&blocks, width, height, FilterType::Nearest);
            let size = Size::new(cells.0, cells.1);
            picker.new_protocol(sized.into(), size, Resize::Fit(None)).ok().map(Picture::Terminal)
        }
        Pixels::Window { .. } => {
            let number = PAINTED.fetch_add(1, Ordering::Relaxed); // starts again after the last
            let mark = char::from_u32(u32::from(FIRST_MARK) + u32::from(number))?;
            Some(Picture::Window { blocks, mark })
        }
    }
}
