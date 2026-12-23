//! Big letters for the station's name, like the title display of a classic player. A
//! terminal can't change its font size, so each letter comes from a pixel font, five
//! dots tall and mostly three wide, drawn in half blocks (`▀ ▄ █`): each character shows
//! two dots, one above the other. A long name goes on two lines.
//!
//! Capitals only, like the displays it copies, and accents are left off: "Café" is
//! `CAFE`. A name with letters the font hasn't (Cyrillic, Japanese…), or with no room
//! for a letter, is in normal letters.

/// The rows a line of big letters takes, and the most lines of them.
pub const LINE: usize = 3;
pub const LINES: usize = 2;

/// A character's rows of dots, top first, `#` for a dot.
type Glyph = [&'static str; 5];

/// A gap between words.
const SPACE: Glyph = [".."; 5];

/// The font: a line for each letter. First the characters it's drawn for (a letter and
/// its accented ones), then its rows.
const FONT: &str = include_str!("../../assets/letters.txt");

fn glyph(ch: char) -> Option<Glyph> {
    let (_, rows) = FONT.lines().filter_map(|line| line.split_once(' ')).find(|(chars, _)| chars.contains(ch))?;
    let mut rows = rows.split(' ');
    Some(std::array::from_fn(|_| rows.next().unwrap_or_default()))
}

/// `text`'s letters, as capitals without their accents. A mark the font hasn't is a
/// space; with a letter it hasn't, None.
fn letters(text: &str) -> Option<Vec<Glyph>> {
    let letter = |ch: char| {
        let capital = ch.to_uppercase().next().unwrap_or(ch);
        glyph(capital).or_else(|| (!ch.is_alphanumeric()).then_some(SPACE))
    };
    text.chars().map(letter).collect()
}

/// How many columns the letters take, with one between each two.
fn width(letters: &[Glyph]) -> usize {
    letters.iter().map(|glyph| glyph[0].len() + 1).sum::<usize>().saturating_sub(1)
}

/// `text` in big letters, in at most `room` columns and `lines` lines: its rows. On one
/// line if it fits; or else on two, as even as they go. Cut short with "…" when it still
/// doesn't fit. None if it has a letter the font hasn't, or if there's no room.
pub fn render(text: &str, room: u16, lines: usize) -> Option<Vec<String>> {
    let size = |text: &str| letters(text).map(|letters| width(&letters));
    let lines = fit(text, usize::from(room), lines, size)?;
    Some(
        lines
            .iter()
            .map(|line| letters(line).map(|letters| half_blocks(&letters)))
            .collect::<Option<Vec<_>>>()?
            .concat(),
    )
}

/// `text` in lines at most `room` wide, as `width` measures them (None: a letter it can't
/// draw), and at most `lines` of them: on one if it fits; or else on two, broken between
/// words, as even as they go. Cut short with "…" when it still doesn't fit. None if a
/// letter can't be drawn, or there's no room. The big letters use it, and the name in
/// pixels.
pub fn fit(text: &str, room: usize, lines: usize, width: impl Fn(&str) -> Option<usize>) -> Option<Vec<String>> {
    let words: Vec<&str> = text.split_whitespace().collect();
    let whole = words.join(" ");
    let whole_width = width(&whole)?;
    if lines == 0 || whole.is_empty() {
        return None;
    }
    if lines > 1 && whole_width > room {
        let halves = (1..words.len())
            .filter_map(|at| {
                let (first, rest) = (words[..at].join(" "), words[at..].join(" "));
                Some((width(&first)?, width(&rest)?, first, rest))
            })
            .filter(|(first, ..)| *first <= room)
            .min_by_key(|(first, rest, ..)| *first.max(rest));
        if let Some((_, _, first, rest)) = halves {
            return Some(vec![first, cut(&rest, room, &width)?]);
        }
    }
    Some(vec![cut(&whole, room, &width)?])
}

/// `text`, if it fits in `room`; or else as much of it as fits with "…" after it, and no
/// space before it. None if there's no room for a letter.
fn cut(text: &str, room: usize, width: &impl Fn(&str) -> Option<usize>) -> Option<String> {
    if width(text)? <= room {
        return Some(text.to_string());
    }
    let mut text = text.to_string();
    while width(&format!("{text}…"))? > room || text.ends_with(' ') {
        text.pop()?;
    }
    (!text.is_empty()).then(|| text + "…")
}

/// The letters side by side, a column apart, in half blocks: each character shows the
/// dot of a row and the one under it.
fn half_blocks(letters: &[Glyph]) -> Vec<String> {
    let dots = |y: usize| -> Vec<u8> {
        letters.iter().map(|glyph| *glyph.get(y).unwrap_or(&"")).collect::<Vec<_>>().join(".").into_bytes()
    };
    (0..LINE)
        .map(|row| {
            let (upper, mut lower) = (dots(row * 2), dots(row * 2 + 1));
            lower.resize(upper.len(), b'.'); // there's no sixth row
            let pair = |(upper, lower): (&u8, &u8)| match (upper == &b'#', lower == &b'#') {
                (true, true) => '█',
                (true, false) => '▀',
                (false, true) => '▄',
                (false, false) => ' ',
            };
            upper.iter().zip(&lower).map(pair).collect()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Its widest row.
    fn columns(rows: &[String]) -> usize {
        rows.iter().map(|row| row.chars().count()).max().unwrap()
    }

    #[test]
    fn every_letter_has_even_rows() {
        for ch in "ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789.,:;!?'\"-_+=&/\\()[]#@*%$|<>°…".chars() {
            let rows = glyph(ch).unwrap();
            assert!(rows.iter().all(|row| row.len() == rows[0].len() && row.chars().all(|c| "#.".contains(c))), "{ch}");
        }
    }

    #[test]
    fn draws_big_letters() {
        let jazz = render("Jazz FM", 100, 1).unwrap();
        println!("{}", jazz.join("\n"));
        assert_eq!(
            jazz,
            [
                "  █ ▄▀▄ ▀▀█ ▀▀█    █▀▀ █▄ ▄█", //
                "▄ █ █▀█ ▄▀  ▄▀     █▀  █ ▀ █",
                " ▀  ▀ ▀ ▀▀▀ ▀▀▀    ▀   ▀   ▀",
            ]
        );
        assert_eq!(render("Café Ölé", 100, 1), render("CAFE OLE", 100, 1), "capitals, no accents");
        assert_eq!(render("Радио", 100, 1), None, "no Cyrillic");
        assert_eq!(render("Jazz ★ FM", 100, 1).unwrap().len(), LINE, "other symbols are spaces");
        assert_eq!(render(" ", 100, 1), None, "nothing to draw");
    }

    #[test]
    fn a_long_name_goes_on_two_lines() {
        let name = "SomaFM Underground 80s";
        assert_eq!(render(name, 200, 2).unwrap().len(), LINE, "one, when it fits");
        let two = render(name, 60, 2).unwrap();
        println!("{}", two.join("\n"));
        assert!(two.len() == LINE * LINES && columns(&two) <= 60);
        assert_eq!(two[..LINE], render("SomaFM", 60, 1).unwrap());
        assert_eq!(two[LINE..], render("Underground 80s", 60, 1).unwrap());
        let even = render("One Two Three Four", 50, 2).unwrap();
        assert_eq!(even[..LINE], render("One Two", 50, 1).unwrap(), "as even as they go");
        assert_eq!(render(name, 60, 1).unwrap().len(), LINE, "with room for one line, one");
        assert_eq!(render(name, 60, 0), None, "and none");
    }

    #[test]
    fn cuts_long_names_short() {
        let cut = render("Christmas FM Non-stop!", 40, 1).unwrap();
        println!("{}", cut.join("\n"));
        assert!(columns(&cut) <= 40 && cut[2].ends_with("▀ ▀ ▀"), "the …");
        assert_eq!(render("Christmas FM Non", 44, 1), render("Christmas…", 100, 1), "no space before the …");
        assert_eq!(render("Christmas", 4, 2), None, "no room for a letter and the …");
        let two = render("The very best of Christmas music, all day long", 40, 2).unwrap();
        assert!(two.len() == LINE * LINES && columns(&two) <= 40 && two[5].ends_with("▀ ▀ ▀"), "the second line");
    }
}
