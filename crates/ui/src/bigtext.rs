//! Big letters for the station's name, like the title display of a classic player. A
//! terminal can't change its font size, so each letter comes from a pixel font, seven
//! dots tall and mostly five wide, drawn with characters that show a few dots each.
//! There are three styles, all four rows tall, and `T` (or a click on the name) goes to
//! the next:
//!
//! - **large:** half blocks (`▀ ▄ █`): each character shows two dots, one above the
//!   other, like an LCD.
//! - **dots:** braille (`⣏⣉⠆`), each dot a dot apart from the next, like an LED sign.
//! - **slim:** braille too, each dot two tall and none apart: narrower letters, so
//!   longer names fit.
//!
//! A name the font can't draw, or with no room for a letter, is in normal letters.
//!
//! Capitals only, like the displays it copies, and accents are left off: "Café" is
//! `CAFE`. A name with letters the fonts haven't (Cyrillic, Japanese…) is in normal
//! letters.

use serde::{Deserialize, Serialize};

/// Every style is this many rows tall.
pub const ROWS: usize = 4;

/// How the station's name is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Style {
    /// Styles there were before (a smaller font, and plain letters) read as this one.
    #[default]
    #[serde(alias = "pixel", alias = "plain")]
    Large,
    Dots,
    Slim,
}

impl Style {
    pub fn next(self) -> Self {
        match self {
            Self::Large => Self::Dots,
            Self::Dots => Self::Slim,
            Self::Slim => Self::Large,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Large => "large",
            Self::Dots => "dots",
            Self::Slim => "slim",
        }
    }
}

/// A character's rows of dots, top first, `#` for a dot.
type Glyph = Vec<&'static str>;

type Large = [&'static str; 7];

/// A gap between words.
const LARGE_SPACE: Large = ["...", "...", "...", "...", "...", "...", "..."];

/// What ends a name cut short.
const LARGE_ELLIPSIS: Large = [".....", ".....", ".....", ".....", ".....", ".....", "#.#.#"];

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
    let font = |ch| large(ch).map(Vec::from);
    let (space, ellipsis): (Glyph, Glyph) = (LARGE_SPACE.into(), LARGE_ELLIPSIS.into());
    // A character shows one dot across in half blocks, and in braille a dot and the
    // space after it; slim braille shows two.
    let columns = |dots: usize| if style == Style::Slim { dots.div_ceil(2) } else { dots };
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
    Some(match style {
        Style::Large => half_blocks(&dots),
        Style::Dots => braille(&stretch(&dots, true)),
        Style::Slim => braille(&stretch(&dots, false)),
    })
}

/// Each dot two tall, for braille: with `apart`, a dot and a space under it and after it,
/// like an LED sign's; without, the dot twice, one above the other.
fn stretch(dots: &[Vec<bool>], apart: bool) -> Vec<Vec<bool>> {
    dots.iter()
        .flat_map(|row| {
            let across: Vec<bool> =
                if apart { row.iter().flat_map(|&dot| [dot, false]).collect() } else { row.clone() };
            let under = if apart { vec![false; across.len()] } else { across.clone() };
            [across, under]
        })
        .collect()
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
            assert!(even(&large(ch).unwrap()), "large {ch}");
        }
    }

    #[test]
    fn draws_each_style() {
        let mut widths = Vec::new();
        for style in [Style::Large, Style::Dots, Style::Slim] {
            let rows = render("Radio Paradise 24", 200, style).unwrap();
            println!("{}\n", rows.join("\n"));
            assert_eq!(rows.len(), 4, "{style:?}: the same height, all of them");
            assert!(rows.iter().all(|row| row.chars().count() == rows[0].chars().count()), "{style:?}: even rows");
            widths.push(rows[0].chars().count());
        }
        assert!(widths[0] == widths[1] && widths[2] < widths[0], "slim is narrower: {widths:?}");
        let dots = render("RTL", 200, Style::Dots).unwrap();
        assert!(dots.iter().all(|row| !row.contains(['⠉', '⠛', '⣿'])), "never two dots side by side: {dots:?}");
        let cut = render("Radio Paradise", 30, Style::Dots).unwrap();
        assert!(cut[0].chars().count() <= 30, "cut short with …: {cut:?}");
    }

    #[test]
    fn draws_big_letters() {
        let jazz = render("Jazz FM", 100, Style::Large).unwrap();
        println!("{}", jazz.join("\n"));
        assert_eq!(
            jazz,
            [
                "  ▀█▀ ▄▀▀▀▄ ▀▀▀▀█ ▀▀▀▀█     █▀▀▀▀ █▄ ▄█",
                "   █  █▄▄▄█   ▄▀    ▄▀      █▄▄▄  █ █ █",
                "▄  █  █   █ ▄▀    ▄▀        █     █   █",
                " ▀▀   ▀   ▀ ▀▀▀▀▀ ▀▀▀▀▀     ▀     ▀   ▀"
            ]
        );
        assert_eq!(
            render("Café Ölé", 100, Style::Large),
            render("CAFE OLE", 100, Style::Large),
            "capitals, no accents"
        );
        assert_eq!(render("Радио", 100, Style::Large), None, "no Cyrillic");
        assert_eq!(
            render("Jazz ★ FM", 100, Style::Large),
            render("Jazz   FM", 100, Style::Large),
            "other symbols are spaces"
        );
    }

    #[test]
    fn cuts_long_names_short() {
        let full = render("Christmas FM Non-stop!", 200, Style::Large).unwrap();
        let cut = render("Christmas FM Non-stop!", 40, Style::Large).unwrap();
        println!("{}", cut.join("\n"));
        assert!(full[0].chars().count() > 40 && cut[0].chars().count() <= 40);
        assert!(cut[3].ends_with("▀ ▀ ▀"), "the …");
        assert_eq!(cut, render("Christmas FM…", 40, Style::Large).unwrap(), "no space before the …");
        assert_eq!(render("Christmas", 4, Style::Large), None, "no room for a letter and the …");
    }
}
