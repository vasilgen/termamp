//! Big letters for the station's name, like the title display of a classic player. A
//! terminal can't change its font size, so each letter comes from a tiny pixel font
//! and is drawn with characters that show a few dots each. There are four styles, and
//! `T` (or a click on the name) goes to the next:
//!
//! - **pixel:** a small font, five dots tall and mostly three wide, in half blocks
//!   (`▀ ▄ █`): each character on screen shows two dots, one above the other. 3 rows.
//! - **large:** a bigger font, seven dots tall and mostly five wide, like an LCD, in
//!   half blocks too. 4 rows, and fewer letters fit.
//! - **dots:** that bigger font in braille (`⣏⣉⠆`): each character shows two dots
//!   across and four down, like an LED sign. 2 rows.
//! - **plain:** the name in normal letters (drawn by the player, not here).
//!
//! Capitals only, like the displays it copies, and accents are left off: "Café" is
//! `CAFE`. A name with letters the fonts haven't (Cyrillic, Japanese…) is in normal
//! letters.

use serde::{Deserialize, Serialize};

/// How the station's name is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Style {
    #[default]
    Pixel,
    Large,
    Dots,
    Plain,
}

impl Style {
    pub fn next(self) -> Self {
        match self {
            Self::Pixel => Self::Large,
            Self::Large => Self::Dots,
            Self::Dots => Self::Plain,
            Self::Plain => Self::Pixel,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Pixel => "pixel",
            Self::Large => "large",
            Self::Dots => "dots",
            Self::Plain => "plain",
        }
    }
}

/// A character's rows of dots, top first, `#` for a dot.
type Glyph = Vec<&'static str>;

type Small = [&'static str; 5];
type Large = [&'static str; 7];

/// A gap between words.
const SMALL_SPACE: Small = ["..", "..", "..", "..", ".."];
const LARGE_SPACE: Large = ["...", "...", "...", "...", "...", "...", "..."];

/// What ends a name cut short.
const SMALL_ELLIPSIS: Small = [".....", ".....", ".....", ".....", "#.#.#"];
const LARGE_ELLIPSIS: Large = [".....", ".....", ".....", ".....", ".....", ".....", "#.#.#"];

/// The small font: five rows of dots. M, N and W are wider, so they don't look alike.
#[rustfmt::skip]
fn small(ch: char) -> Option<Small> {
    Some(match ch {
        'A' => [".#.", "#.#", "###", "#.#", "#.#"],
        'B' => ["##.", "#.#", "##.", "#.#", "##."],
        'C' => [".##", "#..", "#..", "#..", ".##"],
        'D' => ["##.", "#.#", "#.#", "#.#", "##."],
        'E' => ["###", "#..", "##.", "#..", "###"],
        'F' => ["###", "#..", "##.", "#..", "#.."],
        'G' => [".##", "#..", "#.#", "#.#", ".##"],
        'H' => ["#.#", "#.#", "###", "#.#", "#.#"],
        'I' => ["###", ".#.", ".#.", ".#.", "###"],
        'J' => ["..#", "..#", "..#", "#.#", ".#."],
        'K' => ["#.#", "#.#", "##.", "#.#", "#.#"],
        'L' => ["#..", "#..", "#..", "#..", "###"],
        'M' => ["#...#", "##.##", "#.#.#", "#...#", "#...#"],
        'N' => ["#..#", "##.#", "#.##", "#..#", "#..#"],
        'O' => [".#.", "#.#", "#.#", "#.#", ".#."],
        'P' => ["##.", "#.#", "##.", "#..", "#.."],
        'Q' => [".#.", "#.#", "#.#", "##.", ".##"],
        'R' => ["##.", "#.#", "##.", "#.#", "#.#"],
        'S' => [".##", "#..", ".#.", "..#", "##."],
        'T' => ["###", ".#.", ".#.", ".#.", ".#."],
        'U' => ["#.#", "#.#", "#.#", "#.#", "###"],
        'V' => ["#.#", "#.#", "#.#", "#.#", ".#."],
        'W' => ["#...#", "#...#", "#.#.#", "##.##", "#...#"],
        'X' => ["#.#", "#.#", ".#.", "#.#", "#.#"],
        'Y' => ["#.#", "#.#", ".#.", ".#.", ".#."],
        'Z' => ["###", "..#", ".#.", "#..", "###"],
        '0' => ["###", "#.#", "#.#", "#.#", "###"],
        '1' => [".#.", "##.", ".#.", ".#.", "###"],
        '2' => ["##.", "..#", ".#.", "#..", "###"],
        '3' => ["##.", "..#", ".#.", "..#", "##."],
        '4' => ["#.#", "#.#", "###", "..#", "..#"],
        '5' => ["###", "#..", "##.", "..#", "##."],
        '6' => [".##", "#..", "##.", "#.#", ".#."],
        '7' => ["###", "..#", ".#.", ".#.", ".#."],
        '8' => [".#.", "#.#", ".#.", "#.#", ".#."],
        '9' => [".#.", "#.#", ".##", "..#", "##."],
        '.' => [".", ".", ".", ".", "#"],
        ',' => ["..", "..", "..", ".#", "#."],
        ':' => [".", "#", ".", "#", "."],
        ';' => ["..", ".#", "..", ".#", "#."],
        '!' => ["#", "#", "#", ".", "#"],
        '?' => ["##.", "..#", ".#.", "...", ".#."],
        '\'' | '’' | '`' => ["#", "#", ".", ".", "."],
        '"' | '“' | '”' => ["#.#", "#.#", "...", "...", "..."],
        '-' | '–' | '—' => ["...", "...", "###", "...", "..."],
        '_' => ["...", "...", "...", "...", "###"],
        '+' => ["...", ".#.", "###", ".#.", "..."],
        '=' => ["...", "###", "...", "###", "..."],
        '&' => [".#.", "#.#", ".#.", "#.#", ".##"],
        '/' => ["..#", "..#", ".#.", "#..", "#.."],
        '\\' => ["#..", "#..", ".#.", "..#", "..#"],
        '(' => [".#", "#.", "#.", "#.", ".#"],
        ')' => ["#.", ".#", ".#", ".#", "#."],
        '[' => ["##", "#.", "#.", "#.", "##"],
        ']' => ["##", ".#", ".#", ".#", "##"],
        '#' => ["#.#", "###", "#.#", "###", "#.#"],
        '@' => [".##", "#.#", "###", "#..", ".##"],
        '*' => ["...", "#.#", ".#.", "#.#", "..."],
        '%' => ["#.#", "..#", ".#.", "#..", "#.#"],
        '$' => [".##", "##.", ".#.", ".##", "##."],
        '|' => ["#", "#", "#", "#", "#"],
        '<' => ["..#", ".#.", "#..", ".#.", "..#"],
        '>' => ["#..", ".#.", "..#", ".#.", "#.."],
        '°' => ["###", "#.#", "###", "...", "..."],
        '…' => SMALL_ELLIPSIS,
        ' ' => SMALL_SPACE,
        _ => return None,
    })
}

/// The large font: seven rows of dots, like the characters of an LCD. I, 1 and the
/// marks are narrower.
#[rustfmt::skip]
fn large(ch: char) -> Option<Large> {
    Some(match ch {
        'A' => [".###.", "#...#", "#...#", "#####", "#...#", "#...#", "#...#"],
        'B' => ["####.", "#...#", "#...#", "####.", "#...#", "#...#", "####."],
        'C' => [".###.", "#...#", "#....", "#....", "#....", "#...#", ".###."],
        'D' => ["####.", "#...#", "#...#", "#...#", "#...#", "#...#", "####."],
        'E' => ["#####", "#....", "#....", "####.", "#....", "#....", "#####"],
        'F' => ["#####", "#....", "#....", "####.", "#....", "#....", "#...."],
        'G' => [".###.", "#...#", "#....", "#.###", "#...#", "#...#", ".####"],
        'H' => ["#...#", "#...#", "#...#", "#####", "#...#", "#...#", "#...#"],
        'I' => ["###", ".#.", ".#.", ".#.", ".#.", ".#.", "###"],
        'J' => ["..###", "...#.", "...#.", "...#.", "...#.", "#..#.", ".##.."],
        'K' => ["#...#", "#..#.", "#.#..", "##...", "#.#..", "#..#.", "#...#"],
        'L' => ["#....", "#....", "#....", "#....", "#....", "#....", "#####"],
        'M' => ["#...#", "##.##", "#.#.#", "#.#.#", "#...#", "#...#", "#...#"],
        'N' => ["#...#", "#...#", "##..#", "#.#.#", "#..##", "#...#", "#...#"],
        'O' => [".###.", "#...#", "#...#", "#...#", "#...#", "#...#", ".###."],
        'P' => ["####.", "#...#", "#...#", "####.", "#....", "#....", "#...."],
        'Q' => [".###.", "#...#", "#...#", "#...#", "#.#.#", "#..#.", ".##.#"],
        'R' => ["####.", "#...#", "#...#", "####.", "#.#..", "#..#.", "#...#"],
        'S' => [".####", "#....", "#....", ".###.", "....#", "....#", "####."],
        'T' => ["#####", "..#..", "..#..", "..#..", "..#..", "..#..", "..#.."],
        'U' => ["#...#", "#...#", "#...#", "#...#", "#...#", "#...#", ".###."],
        'V' => ["#...#", "#...#", "#...#", "#...#", "#...#", ".#.#.", "..#.."],
        'W' => ["#...#", "#...#", "#...#", "#.#.#", "#.#.#", "#.#.#", ".#.#."],
        'X' => ["#...#", "#...#", ".#.#.", "..#..", ".#.#.", "#...#", "#...#"],
        'Y' => ["#...#", "#...#", ".#.#.", "..#..", "..#..", "..#..", "..#.."],
        'Z' => ["#####", "....#", "...#.", "..#..", ".#...", "#....", "#####"],
        '0' => [".###.", "#...#", "#..##", "#.#.#", "##..#", "#...#", ".###."],
        '1' => [".#.", "##.", ".#.", ".#.", ".#.", ".#.", "###"],
        '2' => [".###.", "#...#", "....#", "...#.", "..#..", ".#...", "#####"],
        '3' => ["#####", "...#.", "..#..", "...#.", "....#", "#...#", ".###."],
        '4' => ["...#.", "..##.", ".#.#.", "#..#.", "#####", "...#.", "...#."],
        '5' => ["#####", "#....", "####.", "....#", "....#", "#...#", ".###."],
        '6' => ["..##.", ".#...", "#....", "####.", "#...#", "#...#", ".###."],
        '7' => ["#####", "....#", "...#.", "..#..", ".#...", ".#...", ".#..."],
        '8' => [".###.", "#...#", "#...#", ".###.", "#...#", "#...#", ".###."],
        '9' => [".###.", "#...#", "#...#", ".####", "....#", "...#.", ".##.."],
        '.' => [".", ".", ".", ".", ".", ".", "#"],
        ',' => ["..", "..", "..", "..", "..", ".#", "#."],
        ':' => [".", ".", "#", ".", ".", "#", "."],
        ';' => ["..", "..", ".#", "..", "..", ".#", "#."],
        '!' => ["#", "#", "#", "#", "#", ".", "#"],
        '?' => [".###.", "#...#", "....#", "...#.", "..#..", ".....", "..#.."],
        '\'' | '’' | '`' => ["#", "#", ".", ".", ".", ".", "."],
        '"' | '“' | '”' => ["#.#", "#.#", "...", "...", "...", "...", "..."],
        '-' | '–' | '—' => ["....", "....", "....", "####", "....", "....", "...."],
        '_' => [".....", ".....", ".....", ".....", ".....", ".....", "#####"],
        '+' => [".....", "..#..", "..#..", "#####", "..#..", "..#..", "....."],
        '=' => [".....", ".....", "#####", ".....", "#####", ".....", "....."],
        '&' => [".##..", "#..#.", "#.#..", ".#...", "#.#.#", "#..#.", ".##.#"],
        '/' => ["....#", "....#", "...#.", "..#..", ".#...", "#....", "#...."],
        '\\' => ["#....", "#....", ".#...", "..#..", "...#.", "....#", "....#"],
        '(' => ["..#", ".#.", "#..", "#..", "#..", ".#.", "..#"],
        ')' => ["#..", ".#.", "..#", "..#", "..#", ".#.", "#.."],
        '[' => ["##", "#.", "#.", "#.", "#.", "#.", "##"],
        ']' => ["##", ".#", ".#", ".#", ".#", ".#", "##"],
        '#' => [".#.#.", ".#.#.", "#####", ".#.#.", "#####", ".#.#.", ".#.#."],
        '@' => [".###.", "#...#", "#.###", "#.#.#", "#.###", "#....", ".###."],
        '*' => [".....", "#.#.#", ".###.", "#####", ".###.", "#.#.#", "....."],
        '%' => ["##..#", "##..#", "...#.", "..#..", ".#...", "#..##", "#..##"],
        '$' => ["..#..", ".####", "#.#..", ".###.", "..#.#", "####.", "..#.."],
        '|' => ["#", "#", "#", "#", "#", "#", "#"],
        '<' => ["...#", "..#.", ".#..", "#...", ".#..", "..#.", "...#"],
        '>' => ["#...", ".#..", "..#.", "...#", "..#.", ".#..", "#..."],
        '°' => [".#.", "#.#", ".#.", "...", "...", "...", "..."],
        '…' => LARGE_ELLIPSIS,
        ' ' => LARGE_SPACE,
        _ => return None,
    })
}

/// The letter without its accent: "é" is 'e'. Other characters as they are.
fn plain(ch: char) -> char {
    match ch {
        'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' | 'ā' | 'ă' | 'ą' => 'a',
        'ç' | 'ć' | 'č' => 'c',
        'ď' | 'đ' => 'd',
        'è' | 'é' | 'ê' | 'ë' | 'ē' | 'ė' | 'ę' | 'ě' => 'e',
        'ğ' => 'g',
        'ì' | 'í' | 'î' | 'ï' | 'ī' | 'ı' => 'i',
        'ł' => 'l',
        'ñ' | 'ń' | 'ň' => 'n',
        'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ø' | 'ō' | 'ő' => 'o',
        'ř' | 'ŕ' => 'r',
        'ś' | 'š' | 'ş' | 'ș' | 'ß' => 's',
        'ť' | 'ţ' | 'ț' => 't',
        'ù' | 'ú' | 'û' | 'ü' | 'ů' | 'ū' | 'ű' => 'u',
        'ý' | 'ÿ' => 'y',
        'ź' | 'ż' | 'ž' => 'z',
        other => other,
    }
}

/// Its glyph in `font`, as a capital without its accent. A mark the font hasn't is a
/// space; a letter it hasn't, None.
fn glyph(ch: char, font: fn(char) -> Option<Glyph>, space: &Glyph) -> Option<Glyph> {
    let lower = ch.to_lowercase().next().unwrap_or(ch);
    let capital = plain(lower).to_uppercase().next().unwrap_or(ch);
    font(capital).or_else(|| (!ch.is_alphanumeric()).then(|| space.clone()))
}

/// How many dots across the letters take, with one between each two.
fn width(letters: &[Glyph]) -> usize {
    letters.iter().map(|rows| rows[0].len() + 1).sum::<usize>().saturating_sub(1)
}

/// `text` in big letters in `style`, in at most `room` columns: its rows. Cut short
/// with "…" when it doesn't fit. None in the plain style, if it has a letter the font
/// hasn't, or if there's no room for a letter and the "…".
pub fn render(text: &str, room: u16, style: Style) -> Option<Vec<String>> {
    let (font, space, ellipsis): (fn(char) -> Option<Glyph>, Glyph, Glyph) = match style {
        Style::Pixel => (|ch| small(ch).map(Vec::from), SMALL_SPACE.into(), SMALL_ELLIPSIS.into()),
        Style::Large | Style::Dots => (|ch| large(ch).map(Vec::from), LARGE_SPACE.into(), LARGE_ELLIPSIS.into()),
        Style::Plain => return None,
    };
    // Braille shows two dots across in a character, half blocks one.
    let columns = |dots: usize| if style == Style::Dots { dots.div_ceil(2) } else { dots };
    let room = usize::from(room);
    let mut letters: Vec<Glyph> = text.trim().chars().map(|ch| glyph(ch, font, &space)).collect::<Option<_>>()?;
    if columns(width(&letters)) > room {
        // Letters off the end until the rest and the "…" fit, with no space before it.
        while !letters.is_empty()
            && (columns(width(&letters) + 1 + ellipsis[0].len()) > room || letters.last() == Some(&space))
        {
            letters.pop();
        }
        if letters.is_empty() {
            return None;
        }
        letters.push(ellipsis);
    }
    let dots = bitmap(&letters);
    Some(if style == Style::Dots { braille(&dots) } else { half_blocks(&dots) })
}

/// The letters side by side, a column apart: true for a dot.
fn bitmap(letters: &[Glyph]) -> Vec<Vec<bool>> {
    let mut rows = vec![Vec::new(); letters[0].len()];
    for (i, glyph) in letters.iter().enumerate() {
        for (row, dots) in rows.iter_mut().zip(glyph) {
            if i > 0 {
                row.push(false);
            }
            row.extend(dots.bytes().map(|dot| dot == b'#'));
        }
    }
    rows
}

/// Half blocks: each character shows the dot of a row and the one under it.
fn half_blocks(dots: &[Vec<bool>]) -> Vec<String> {
    let dot = |y: usize, x: usize| dots.get(y).is_some_and(|row| row[x]);
    (0..dots.len().div_ceil(2))
        .map(|r| {
            (0..dots[0].len())
                .map(|x| match (dot(r * 2, x), dot(r * 2 + 1, x)) {
                    (true, true) => '█',
                    (true, false) => '▀',
                    (false, true) => '▄',
                    (false, false) => ' ',
                })
                .collect()
        })
        .collect()
}

/// Braille: each character shows two dots across and four down. Its dots are bits of
/// the character's code, in this order (x, y): (0,0) (0,1) (0,2) (1,0) (1,1) (1,2)
/// (0,3) (1,3).
fn braille(dots: &[Vec<bool>]) -> Vec<String> {
    const BITS: [(usize, usize); 8] = [(0, 0), (0, 1), (0, 2), (1, 0), (1, 1), (1, 2), (0, 3), (1, 3)];
    let dot = |y: usize, x: usize| dots.get(y).and_then(|row| row.get(x)).copied().unwrap_or(false);
    (0..dots.len().div_ceil(4))
        .map(|r| {
            (0..dots[0].len().div_ceil(2))
                .map(|c| {
                    let mut code = 0;
                    for (bit, (x, y)) in BITS.into_iter().enumerate() {
                        if dot(r * 4 + y, c * 2 + x) {
                            code |= 1 << bit;
                        }
                    }
                    char::from_u32(0x2800 + code).unwrap_or(' ')
                })
                .collect()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_letter_has_even_rows_in_both_fonts() {
        let all = "ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789.,:;!?'\"-_+=&/\\()[]#@*%$|<>°… ";
        for ch in all.chars() {
            let even = |rows: &[&str]| {
                rows.iter().all(|row| row.len() == rows[0].len() && row.chars().all(|c| c == '#' || c == '.'))
            };
            assert!(even(&small(ch).unwrap()), "small {ch}");
            assert!(even(&large(ch).unwrap()), "large {ch}");
        }
    }

    #[test]
    fn draws_each_style() {
        for style in [Style::Pixel, Style::Large, Style::Dots] {
            let rows = render("Radio Paradise 24", 200, style).unwrap();
            println!("{}\n", rows.join("\n"));
            let height = match style {
                Style::Pixel => 3,
                Style::Large => 4,
                _ => 2,
            };
            assert_eq!(rows.len(), height, "{style:?}");
            assert!(rows.iter().all(|row| row.chars().count() == rows[0].chars().count()), "{style:?}: even rows");
        }
        assert_eq!(render("RTL", 200, Style::Dots).unwrap(), ["⣏⣉⠆⠉⡏⠁⡇⠀⠀", "⠇⠑⠄⠀⠇⠀⠧⠤⠄"], "two dots across a character");
        assert_eq!(render("RTL", 200, Style::Plain), None, "plain is the player's");
        let cut = render("Radio Paradise", 30, Style::Dots).unwrap();
        assert!(cut[0].chars().count() <= 30 && cut[1].ends_with('⠄'), "cut short with …: {cut:?}");
    }

    #[test]
    fn draws_big_letters() {
        let jazz = render("Jazz FM", 100, Style::Pixel).unwrap();
        println!("{}", jazz.join("\n"));
        assert_eq!(
            jazz,
            ["  █ ▄▀▄ ▀▀█ ▀▀█    █▀▀ █▄ ▄█", "▄ █ █▀█ ▄▀  ▄▀     █▀  █ ▀ █", " ▀  ▀ ▀ ▀▀▀ ▀▀▀    ▀   ▀   ▀"]
        );
        assert_eq!(
            render("Café Ölé", 100, Style::Pixel),
            render("CAFE OLE", 100, Style::Pixel),
            "capitals, no accents"
        );
        assert_eq!(render("Радио", 100, Style::Pixel), None, "no Cyrillic");
        assert_eq!(
            render("Jazz ★ FM", 100, Style::Pixel),
            render("Jazz   FM", 100, Style::Pixel),
            "other symbols are spaces"
        );
    }

    #[test]
    fn cuts_long_names_short() {
        let full = render("Christmas FM Non-stop!", 200, Style::Pixel).unwrap();
        let cut = render("Christmas FM Non-stop!", 40, Style::Pixel).unwrap();
        println!("{}", cut.join("\n"));
        assert!(full[0].chars().count() > 40 && cut[0].chars().count() <= 40);
        assert!(cut[2].ends_with("▀ ▀ ▀"), "the …");
        assert_eq!(cut, render("Christmas FM…", 40, Style::Pixel).unwrap(), "no space before the …");
        assert_eq!(render("Christmas", 4, Style::Pixel), None, "no room for a letter and the …");
    }
}
