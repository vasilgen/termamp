//! Pictures in the terminal, where it shows them (kitty's way, iTerm2's or sixel):
//! the globe ([`crate::globe::sphere`]) and the station's name ([`crate::player::title`]).
//! Both are pixel art, drawn in blocks of 4 × 8 a cell, then made the size of the cells
//! they fill and sent the terminal's way. `main` asks the terminal what it shows, once,
//! at start ([`State::pixels`](crate::state::State)).

use image::imageops::{FilterType, resize};
use image::{Rgba, RgbaImage};
use ratatui::layout::Size;
use ratatui_image::Resize;
use ratatui_image::picker::Picker;
use ratatui_image::protocol::Protocol;

use crate::theme::{Rgb, Theme};

/// Blocks to a cell, across and down: twice braille's dots each way, so there's detail,
/// and still a grid of pixels like the text around it.
pub const BLOCKS: (u16, u16) = (4, 8);

/// A picture of `blocks`, for `cells` columns and rows: each block made the size it
/// takes in the terminal's font, and where nothing is drawn the box's colour (or
/// nothing, where the box is the terminal's own). None if the terminal can't take it.
pub fn picture(picker: &Picker, blocks: &RgbaImage, cells: (u16, u16), t: &Theme) -> Option<Protocol> {
    let font = picker.font_size();
    let (width, height) = (u32::from(cells.0 * font.width), u32::from(cells.1 * font.height));
    let mut pixels = resize(blocks, width, height, FilterType::Nearest);
    let p = t.palette();
    if let Some(Rgb(r, g, b)) = p.panel.or(p.background) {
        for pixel in pixels.pixels_mut().filter(|pixel| pixel[3] == 0) {
            *pixel = Rgba([r, g, b, 255]);
        }
    }
    picker.new_protocol(pixels.into(), Size::new(cells.0, cells.1), Resize::Fit(None)).ok()
}
