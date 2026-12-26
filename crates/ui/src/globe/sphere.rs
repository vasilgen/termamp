//! The globe in pixels, where pictures can be shown: a lit sphere, the sea and the
//! land, the night side dark, the station and your city as dots. [`paint`] makes the
//! picture. `State::paint_globe` calls it in the clock's tick, only when what the globe
//! shows ([`Sphere`]) changes; drawing only places it.

use image::{Rgba, RgbaImage};

use super::{View, project, subsolar};
use crate::pixels::BLOCKS;
use crate::theme::{Rgb, Theme};

/// Land and sea, 1024 × 512 places, one bit each (1 is land): longitude -180° to 180°
/// from the left, latitude 90° to -90° from the top. Natural Earth's land, made into a
/// picture; the bits are the file's end.
const LAND: &[u8] = include_bytes!("../../assets/land.pbm");
const LAND_WIDTH: usize = 1024;
const LAND_HEIGHT: usize = 512;

/// What the globe in pixels shows: it's painted again only when this changes.
#[derive(Debug, Clone, PartialEq)]
pub struct Sphere {
    /// Its size, in cells.
    pub cells: (u16, u16),
    /// How many times as tall as it's wide a cell is.
    pub aspect: f64,
    /// Where it faces.
    pub view: View,
    /// Where the sun is, to the minute (the minutes since 1970).
    pub minute: i64,
    /// The station and your city, as longitude and latitude.
    pub station: Option<(f64, f64)>,
    pub home: Option<(f64, f64)>,
    /// The theme, by name, and whether it's faded, under a popup.
    pub theme: String,
    pub faded: bool,
}

/// How much of the place at `longitude` and `latitude` is land, from 0 to 1: the four
/// nearest bits blended, so the coasts are smooth.
fn land(longitude: f64, latitude: f64) -> f32 {
    let bits = &LAND[LAND.len() - LAND_WIDTH * LAND_HEIGHT / 8..];
    let bit = |x: isize, y: isize| {
        let x = x.rem_euclid(LAND_WIDTH as isize) as usize;
        let y = y.clamp(0, LAND_HEIGHT as isize - 1) as usize;
        f32::from(bits[(y * LAND_WIDTH + x) / 8] >> (7 - x % 8) & 1)
    };
    let u = (longitude + 180.0) / 360.0 * LAND_WIDTH as f64 - 0.5;
    let v = (90.0 - latitude) / 180.0 * LAND_HEIGHT as f64 - 0.5;
    let (x, y) = (u.floor() as isize, v.floor() as isize);
    let (across, down) = ((u - u.floor()) as f32, (v - v.floor()) as f32);
    let top = bit(x, y) + (bit(x + 1, y) - bit(x, y)) * across;
    let bottom = bit(x, y + 1) + (bit(x + 1, y + 1) - bit(x, y + 1)) * across;
    top + (bottom - top) * down
}

type Colour = [f32; 3];

fn colour(Rgb(r, g, b): Rgb) -> Colour {
    [f32::from(r), f32::from(g), f32::from(b)]
}

/// The colour `t` of the way (0 to 1) from `a` to `b`.
fn mix(a: Colour, b: Colour, t: f32) -> Colour {
    let t = t.clamp(0.0, 1.0);
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]
}

/// The order the blocks turn from night to day where the sun sets (a 4 × 4 Bayer
/// matrix): the two are dithered over a few degrees, as old pixel art shades.
const DITHER: [[u8; 4]; 4] = [[0, 8, 2, 10], [12, 4, 14, 6], [3, 11, 1, 9], [15, 7, 13, 5]];

/// The globe in blocks (see [`BLOCKS`]) of flat colours from the theme: the sea in the
/// selection's colour and the land in the equalizer's (as the coasts are in dots), the
/// night side most of the way to the box's colour, an outline in the border's. The
/// station is a round dot in the match colour, about a cell wide, your city a smaller
/// one in the text's. Around it, nothing.
pub fn paint(shows: &Sphere, t: &Theme) -> RgbaImage {
    let p = t.palette();
    let back = colour(p.panel.or(p.background).unwrap_or(Rgb(0, 0, 0)));
    let (sea, ground) = (colour(p.selection), colour(t.equalizer_rgb(0.4)));
    let (night_sea, night_ground) = (mix(back, sea, 0.35), mix(back, ground, 0.35));
    let (rim, station, home) = (colour(p.border), colour(p.matched), colour(p.text.unwrap_or(Rgb(230, 230, 230))));
    let (sun_longitude, sun_latitude) = subsolar(shows.minute * 60);
    let (sun_sin, sun_cos) = sun_latitude.to_radians().sin_cos();
    let (view_sin, view_cos) = shows.view.latitude.to_radians().sin_cos();

    // Blocks are square, so the globe is round: as many down a cell as its shape asks for,
    // and an even number in all, as across, so its top and bottom are like its sides.
    let columns = u32::from(shows.cells.0 * BLOCKS.0);
    let rows = (f64::from(shows.cells.1 * BLOCKS.0) * shows.aspect / 2.0).round() as u32 * 2;
    let radius = f64::from(columns.min(rows)) / 2.0;
    let (middle_x, middle_y) = (f64::from(columns) / 2.0, f64::from(rows) / 2.0);
    let block_at = |place: Option<(f64, f64)>| {
        let (x, y) = place.and_then(|(longitude, latitude)| project(shows.view, longitude, latitude))?;
        Some(((middle_x + x * radius) as i64, (middle_y - y * radius) as i64))
    };
    let (station_at, home_at) = (block_at(shows.station), block_at(shows.home));

    RgbaImage::from_fn(columns, rows, |column, row| {
        // Where on the globe, with its radius 1: x east, y north, z toward you.
        let x = (f64::from(column) + 0.5 - middle_x) / radius;
        let y = (middle_y - f64::from(row) - 0.5) / radius;
        let out = (x * x + y * y).sqrt();
        // How far from the station and your city, in blocks; each dot has a ring in the
        // box's colour, so it shows on land too.
        let away = |at: Option<(i64, i64)>| {
            at.map_or(f64::MAX, |(c, r)| ((i64::from(column) - c).pow(2) + (i64::from(row) - r).pow(2)) as f64)
        };
        let here = match (away(station_at).sqrt(), away(home_at).sqrt()) {
            (station_away, _) if station_away <= 2.0 => station,
            (station_away, _) if station_away <= 3.0 => back,
            (_, home_away) if home_away <= 1.0 => home,
            (_, home_away) if home_away <= 2.0 => back,
            _ if out > 1.0 => return Rgba([0, 0, 0, 0]),
            _ if out > 1.0 - 1.0 / radius => rim,
            _ => {
                let z = (1.0 - out * out).sqrt();
                let latitude = (y * view_cos + z * view_sin).asin();
                let longitude = shows.view.longitude + x.atan2(z * view_cos - y * view_sin).to_degrees();
                // How high the sun is there: 1 overhead, 0 at sunset. Day turns to night
                // over a few degrees, block by block.
                let (lat_sin, lat_cos) = latitude.sin_cos();
                let sun = lat_sin * sun_sin + lat_cos * sun_cos * (longitude - sun_longitude).to_radians().cos();
                let dither = (f64::from(DITHER[row as usize % 4][column as usize % 4]) + 0.5) / 16.0 - 0.5;
                match (land(longitude, latitude.to_degrees()) >= 0.5, sun > dither * 0.15) {
                    (true, true) => ground,
                    (true, false) => night_ground,
                    (false, true) => sea,
                    (false, false) => night_sea,
                }
            }
        };
        Rgba([here[0] as u8, here[1] as u8, here[2] as u8, 255])
    })
}

#[cfg(test)]
mod tests {
    use ratatui::buffer::Buffer;
    use ratatui::layout::Rect;
    use ratatui::widgets::Widget;
    use ratatui_image::picker::{Picker, ProtocolType};

    use super::*;
    use crate::pixels::Pixels;

    #[test]
    fn paints_the_sea_the_land_the_night_and_the_dots() {
        let t = Theme::default();
        let p = t.palette();
        // At noon UTC at the March equinox the sun is over the Gulf of Guinea, where
        // the globe faces; the station is in Chad.
        let shows = Sphere {
            cells: (20, 10),
            aspect: 2.0,
            view: View { longitude: 0.0, latitude: 0.0 },
            minute: 1_742_472_000 / 60,
            station: Some((19.0, 15.0)),
            home: None,
            theme: t.name.clone(),
            faded: false,
        };
        let picture = paint(&shows, &t); // 80 × 80 blocks
        let at = |longitude, latitude| {
            let (x, y) = project(shows.view, longitude, latitude).unwrap();
            let pixel = picture.get_pixel((40.0 + x * 39.0) as u32, (40.0 - y * 39.0) as u32);
            [f32::from(pixel[0]), f32::from(pixel[1]), f32::from(pixel[2])]
        };
        let near = |a: Colour, b: Colour| a.iter().zip(b).map(|(a, b)| (a - b).abs()).sum::<f32>();
        let (sea, land) = (colour(p.selection), colour(t.equalizer_rgb(0.4)));
        assert_eq!(picture.get_pixel(0, 0)[3], 0, "around it, nothing");
        assert!(near(at(-20.0, -10.0), sea) < near(at(-20.0, -10.0), land), "the Atlantic");
        assert!(near(at(25.0, -20.0), land) < near(at(25.0, -20.0), sea), "Africa");
        assert!(near(at(19.0, 15.0), colour(p.matched)) < 1.0, "the station");
        // Facing away from the sun, it's dark: most of the way to the box's colour.
        let back = colour(p.panel.unwrap());
        let night = paint(&Sphere { view: View { longitude: 180.0, latitude: 0.0 }, ..shows.clone() }, &t);
        let middle = |picture: &RgbaImage| {
            let pixel = picture.get_pixel(40, 40);
            near([f32::from(pixel[0]), f32::from(pixel[1]), f32::from(pixel[2])], back)
        };
        assert!(middle(&night) * 2.0 < middle(&picture));
    }

    #[test]
    fn is_round_whatever_the_font() {
        let t = Theme::default();
        for (cells, font) in [((28, 15), (16.0, 30.0)), ((20, 10), (10.0, 20.0)), ((24, 11), (9.0, 20.0))] {
            let shows = Sphere {
                cells,
                aspect: font.1 / font.0,
                view: View { longitude: 0.0, latitude: 0.0 },
                minute: 0,
                station: None,
                home: None,
                theme: t.name.clone(),
                faded: false,
            };
            let blocks = paint(&shows, &t);
            let globe = || blocks.enumerate_pixels().filter(|(_, _, pixel)| pixel[3] > 0);
            let across = globe().map(|(x, ..)| x).max().unwrap() - globe().map(|(x, ..)| x).min().unwrap() + 1;
            let down = globe().map(|(_, y, _)| y).max().unwrap() - globe().map(|(_, y, _)| y).min().unwrap() + 1;
            // The blocks are made the size of the cells: how big is the globe then?
            let width = f64::from(across) * f64::from(cells.0) * font.0 / f64::from(blocks.width());
            let height = f64::from(down) * f64::from(cells.1) * font.1 / f64::from(blocks.height());
            assert!((width / height - 1.0).abs() < 0.01, "{width} × {height} pixels in cells of {font:?}");
        }
    }

    #[test]
    fn kitty_iterm2_and_sixel_take_it() {
        let t = Theme::default();
        let shows = Sphere {
            cells: (20, 10),
            aspect: 2.0,
            view: View { longitude: 0.0, latitude: 0.0 },
            minute: 0,
            station: None,
            home: None,
            theme: t.name.clone(),
            faded: false,
        };
        for kind in [ProtocolType::Kitty, ProtocolType::Iterm2, ProtocolType::Sixel] {
            let mut picker = Picker::halfblocks(); // a 10 × 20 font
            picker.set_protocol_type(kind);
            let picture = crate::pixels::picture(&Pixels::Terminal(picker), paint(&shows, &t), (20, 10), &t).unwrap();
            let mut buffer = Buffer::empty(Rect::new(0, 0, 30, 12));
            picture.render(Rect::new(0, 0, 20, 10), &mut buffer);
            // The picture goes out with the first cell.
            assert!(buffer[(0, 0)].symbol().starts_with('\x1b') && buffer[(0, 0)].symbol().len() > 1_000, "{kind:?}");
        }
    }
}
