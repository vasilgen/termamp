//! The station's name in pixels, where pictures can be shown: in a pixel font,
//! Jersey 15 (`assets/title.txt`, under the OFL), one of its pixels to a block of the
//! globe's grid, in the station's own case, and a star at its top right.
//! Elsewhere, and under a popup in a terminal, the name is in big letters
//! ([`super::bigtext`]). Painted in the clock's tick, only when what it shows ([`Title`])
//! changes; drawing only places it.

use std::collections::HashMap;
use std::sync::LazyLock;

use image::{Rgba, RgbaImage};
use ratatui::layout::Rect;

use super::bigtext::fit;
use crate::effects::noise;
use crate::pixels::{BLOCKS, Picture, picture};
use crate::player::state::Playback;
use crate::state::State;
use crate::theme::{Rgb, Theme};

/// The font: a line a character (see the file's head).
const FONT: &str = include_str!("../../assets/title.txt");
/// A line of the name: three rows of cells, 24 blocks, from the top of the accents to the
/// foot of the descenders (the font's rows 1 to 24). Å's ring and a cedilla's tail go a
/// block beyond, where there's room.
pub const LINE_ROWS: u16 = 3;
const LINE: i32 = LINE_ROWS as i32 * BLOCKS.1 as i32;
const FIRST_ROW: i32 = 1;
/// Where the capitals start in a line, in blocks. They're 15 tall.
const CAPITALS: i32 = 5;
/// The star at the name's top right, two thirds as tall as the capitals: `o` is its edge,
/// all there is of it until the station is in the playlist. And the blocks before it.
#[rustfmt::skip]
const STAR: [&str; 10] = [
    ".....o.....",
    "....o#o....",
    "....o#o....",
    "oooo###oooo",
    ".o#######o.",
    "..o#####o..",
    "...o###o...",
    "...o#o#o...",
    "..ooo.ooo..",
    "..o.....o..",
];
const STAR_WIDTH: i32 = STAR[0].len() as i32;
const STAR_GAP: i32 = 4;

/// A character of the font: how far the next starts, where its pixels start (0, or left
/// of that), and its rows of pixels, each with as many bits as it has pixels.
struct Glyph {
    advance: i32,
    left: i32,
    rows: Vec<(u32, u32)>,
}

static GLYPHS: LazyLock<HashMap<char, Glyph>> = LazyLock::new(|| {
    let glyph = |line: &str| {
        let mut parts = line.split(' ');
        let ch = char::from_u32(u32::from_str_radix(parts.next()?, 16).ok()?)?;
        let (advance, left) = (parts.next()?.parse().ok()?, parts.next()?.parse().ok()?);
        let rows =
            parts.map(|row| Some((u32::from_str_radix(row, 16).ok()?, row.len() as u32 * 4))).collect::<Option<_>>()?;
        Some((ch, Glyph { advance, left, rows }))
    };
    FONT.lines().filter(|line| !line.starts_with('#')).filter_map(glyph).collect()
});

/// How wide `text` is, in blocks. None if the font hasn't one of its letters.
fn width(text: &str) -> Option<usize> {
    text.chars().map(|ch| GLYPHS.get(&ch).map(|glyph| glyph.advance as usize)).sum()
}

/// What the name in pixels shows: it's painted again only when this changes.
#[derive(Debug, Clone, PartialEq)]
pub struct Title {
    /// The rows kept for the name, in cells.
    pub cells: (u16, u16),
    pub name: String,
    /// Dim when it's stopped.
    pub stopped: bool,
    /// The star lit and whole, not an outline: it's in the playlist.
    pub favorite: bool,
    /// The theme, by name, and whether it's faded, under a popup.
    pub theme: String,
    pub faded: bool,
    /// Another station: the static on it, by how far it has cleared (see
    /// [`crate::effects`]).
    pub static_step: Option<u8>,
}

/// The name in pixels: what it shows, and the picture with where its star is (in cells,
/// from the picture's corner). No picture if the font hasn't the name's letters, or
/// there's no room: then it's in big letters.
pub struct PaintedTitle {
    pub shows: Title,
    pub picture: Option<(Picture, Rect)>,
}

/// The name in blocks, as many lines as the rows hold (one if it fits, else two), at
/// the bottom so it's right over the tags, and the star after the first line, its top at
/// the capitals'. And where the star is, in cells. None if the font hasn't its letters.
pub fn paint(shows: &Title, t: &Theme) -> Option<(RgbaImage, Rect)> {
    let p = t.palette();
    let (columns, rows) = (i32::from(shows.cells.0 * BLOCKS.0), i32::from(shows.cells.1 * BLOCKS.1));
    let room = usize::try_from(columns - STAR_GAP - STAR_WIDTH).ok()?;
    let lines = fit(&shows.name, room, usize::from(shows.cells.1 / LINE_ROWS), width)?;
    let ink = if shows.stopped { p.dim } else { p.text.unwrap_or(Rgb(230, 230, 230)) };
    let star = if shows.favorite { p.star } else { p.dim };
    let mut blocks = RgbaImage::new(columns as u32, rows as u32);
    let mut put = |x: i32, y: i32, Rgb(r, g, b): Rgb| {
        if (0..columns).contains(&x) && (0..rows).contains(&y) {
            blocks.put_pixel(x as u32, y as u32, Rgba([r, g, b, 255]));
        }
    };
    let first = rows - lines.len() as i32 * LINE;
    for (i, line) in lines.iter().enumerate() {
        let (top, mut pen) = (first + i as i32 * LINE - FIRST_ROW, 0);
        for glyph in line.chars().filter_map(|ch| GLYPHS.get(&ch)) {
            for (y, &(bits, count)) in glyph.rows.iter().enumerate() {
                for x in (0..count).filter(|x| bits >> (count - 1 - x) & 1 == 1) {
                    let (x, y) = (pen + glyph.left + x as i32, top + y as i32);
                    // Through static, some of the letters' blocks are dim, some out.
                    match shows.static_step.and_then(|step| noise(x as u32, y as u32, step)) {
                        Some(n) if n % 2 == 0 => put(x, y, p.dim),
                        Some(_) => {}
                        None => put(x, y, ink),
                    }
                }
            }
            pen += glyph.advance;
        }
    }
    let (x, y) = (width(&lines[0])? as i32 + STAR_GAP, first + CAPITALS);
    for (dy, row) in STAR.iter().enumerate() {
        for (dx, _) in row.bytes().enumerate().filter(|&(_, dot)| dot == b'o' || (dot == b'#' && shows.favorite)) {
            put(x + dx as i32, y + dy as i32, star);
        }
    }
    let (across, down) = (i32::from(BLOCKS.0), i32::from(BLOCKS.1));
    let (left, top) = (x / across, y / down);
    let (right, bottom) = ((x + STAR_WIDTH + across - 1) / across, (y + STAR.len() as i32 + down - 1) / down);
    Some((blocks, Rect::new(left as u16, top as u16, (right - left) as u16, (bottom - top) as u16)))
}

impl State {
    /// Where pictures can be shown, the station's name in pixels, the size of the
    /// rows last kept for it, painted again only when what it shows changes (another
    /// station, with its static, stopped or playing, the star, the theme, a popup that
    /// fades it, the window's size).
    pub(crate) fn paint_title(&mut self) {
        let area = self.hits.title;
        let (Some(pixels), Some(now)) = (&self.pixels, &self.player.now) else { return };
        if area.is_empty() {
            return;
        }
        let shows = Title {
            cells: (area.width, area.height),
            name: now.station.display_name().to_string(),
            stopped: now.playback == Playback::Stopped,
            favorite: self.is_favorite(&now.station.stationuuid),
            theme: self.look.theme.name.clone(),
            faded: self.pictures_faded(),
            static_step: self.effects.static_step(),
        };
        if self.player.title.as_ref().is_some_and(|painted| painted.shows == shows) {
            return;
        }
        let t = self.look.theme.behind(shows.faded);
        let picture =
            paint(&shows, &t).and_then(|(blocks, star)| Some((picture(pixels, blocks, shows.cells, &t)?, star)));
        self.player.title = Some(PaintedTitle { shows, picture });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn title(name: &str, cells: (u16, u16)) -> Title {
        Title {
            cells,
            name: name.into(),
            stopped: false,
            favorite: true,
            theme: "Classic".into(),
            faded: false,
            static_step: None,
        }
    }

    #[test]
    fn reads_the_font() {
        assert!(GLYPHS.len() > 250, "Latin, and its accented letters");
        assert!("Radio Paradise Ölé Łódź…".chars().all(|ch| GLYPHS.contains_key(&ch)));
        assert_eq!(width("R"), Some(12));
        assert_eq!(width("Радио"), None, "no Cyrillic");
    }

    #[test]
    fn paints_the_name_and_the_star() {
        let t = Theme::default();
        let p = t.palette();
        // Six rows: a short name on one line, at the bottom; the star after it, in the
        // capitals' top rows.
        let (blocks, star) = paint(&title("Jazz FM", (60, 6)), &t).unwrap();
        assert_eq!(blocks.dimensions(), (240, 48));
        let lit = |y: u32| (0..240).filter(|&x| blocks.get_pixel(x, y)[3] == 255).count();
        assert!((0..24).all(|y| lit(y) == 0), "nothing on the top line");
        assert!(lit(24 + 10) > 0, "the name on the bottom one");
        // The star's 11 × 10 blocks, from the capitals' top (block 5 of the line): the
        // cells it touches, to click.
        assert_eq!((star.y, star.height), (3, 2), "at the top");
        assert!((3..=4).contains(&star.width), "{star:?}");
        let at = |x, y| blocks.get_pixel(x, y).0;
        let (Rgb(r, g, b), x) = (p.star, u32::from(star.x) * 4);
        assert!((x..x + 16).any(|x| at(x, 24 + 5) == [r, g, b, 255]), "lit, in the playlist");
        let (outline, _) = paint(&Title { favorite: false, ..title("Jazz FM", (60, 6)) }, &t).unwrap();
        let drawn = |of: &RgbaImage| of.pixels().filter(|block| block[3] == 255).count();
        assert!(drawn(&outline) < drawn(&blocks), "only an outline, not in it");
        // A long one on two lines; one too long for them cut short.
        let two = paint(&title("SomaFM Underground Eighties", (40, 6)), &t).unwrap().0;
        assert!((0..24).any(|y| (0..160).any(|x| two.get_pixel(x, y)[3] == 255)), "two lines");
        assert!(paint(&title("Радио", (60, 6)), &t).is_none(), "letters it hasn't: big letters");
        // The static of another station is on the letters only: about half of their blocks
        // are out, and the rest is as it was, the star too.
        let (noisy, _) = paint(&Title { static_step: Some(0), ..title("Jazz FM", (60, 6)) }, &t).unwrap();
        let (mut letters, mut out) = (0, 0);
        for (x, y, block) in blocks.enumerate_pixels() {
            let with = noisy.get_pixel(x, y);
            if block[3] == 255 && x < u32::from(star.x) * 4 {
                (letters, out) = (letters + 1, out + u32::from(with[3] == 0));
            } else {
                assert_eq!(with, block, "at {x}, {y}");
            }
        }
        assert!((letters / 3..letters * 2 / 3).contains(&out), "{out} of {letters} out");
    }
}
