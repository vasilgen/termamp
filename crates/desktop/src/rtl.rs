//! Arabic, Hebrew and the other scripts written from right to left. The app puts their
//! letters in cells one after another, from the left, as all text. Here, before the
//! screen is drawn, each stretch of them becomes one cell, as wide as all of its cells,
//! so [`crate::canvas`] draws it whole: from the right, and with Arabic's letters joined.
//! The rest of the row stays where it is, and so does what a click finds there.

use std::num::NonZeroU16;

use ratatui::buffer::{Buffer, Cell, CellDiffOption};

/// In the cells a stretch covers. No text has it, so when the stretch is gone they've
/// changed, and are drawn again.
const COVERED: &str = "\u{E000}";

/// Makes each stretch of right-to-left text on screen one cell.
pub fn join(screen: &mut Buffer) {
    for row in screen.content.chunks_mut(usize::from(screen.area.width).max(1)) {
        let mut x = 0;
        while x < row.len() {
            let start = x;
            x += 1;
            if !is_rtl(first(&row[start])) {
                continue;
            }
            x = end(row, start);
            let text: String = row[start..x].iter().map(Cell::symbol).collect();
            // One cell has one look: that of most of its letters (a search colours a few).
            let alike = |cell: &Cell| row[start..x].iter().filter(|other| other.fg == cell.fg).count();
            let most = row[start..x].iter().max_by_key(|cell| alike(cell)).unwrap_or(&row[start]);
            (row[start].fg, row[start].modifier) = (most.fg, most.modifier);
            row[start].set_symbol(&text).diff_option =
                NonZeroU16::new((x - start) as u16).map_or(CellDiffOption::None, CellDiffOption::ForcedWidth);
            for covered in &mut row[start + 1..x] {
                covered.set_symbol(COVERED);
            }
        }
    }
}

/// Where the stretch from `start` ends: after its last letter and what belongs to it. A
/// bracket that closes one of its own, a number (`88` in "קול 88", but not in "קול 88 FM"),
/// and the "…" of a name cut short: those read from the right too. Spaces and signs
/// between its letters are part of it, but not two spaces: that's another column.
fn end(row: &[Cell], start: usize) -> usize {
    let (mut end, mut number, mut open) = (start + 1, None, 0);
    for i in start + 1..row.len() {
        // In another colour, it's something else: a count, a country.
        let same = row[i].fg == row[end - 1].fg;
        match first(&row[i]) {
            letter if is_rtl(letter) => (end, number) = (i + 1, None),
            '…' => return i + 1,
            '(' | '[' => open += 1,
            ')' | ']' if open > 0 => (end, number, open) = (i + 1, None, open - 1),
            digit if digit.is_ascii_digit() && same => number = Some(i + 1),
            letter if letter.is_alphabetic() && same => return end,
            ' ' if first(&row[i - 1]) == ' ' => break,
            sign if sign == ' ' || sign.is_ascii_punctuation() => {}
            _ => break,
        }
    }
    number.unwrap_or(end)
}

fn first(cell: &Cell) -> char {
    cell.symbol().chars().next().unwrap_or(' ')
}

/// Hebrew, Arabic and its relatives, their joined forms, and the old and the African
/// scripts further on in Unicode.
fn is_rtl(letter: char) -> bool {
    matches!(letter, '\u{590}'..='\u{8FF}' | '\u{FB1D}'..='\u{FDFF}' | '\u{FE70}'..='\u{FEFC}'
        | '\u{10800}'..='\u{10FFF}' | '\u{1E800}'..='\u{1EFFF}')
}

#[cfg(test)]
mod tests {
    use ratatui::style::{Color, Modifier, Stylize};
    use ratatui::text::Line;
    use ratatui::widgets::Widget;

    use super::*;

    /// The stretches found in a row, and how many cells each takes.
    fn stretches(text: impl Into<Line<'static>>) -> Vec<(String, u16)> {
        let line = text.into();
        let mut screen = Buffer::empty(ratatui::layout::Rect::new(0, 0, line.width() as u16 + 2, 1));
        let area = screen.area;
        line.render(area, &mut screen);
        join(&mut screen);
        let wide = |cell: &Cell| match cell.diff_option {
            CellDiffOption::ForcedWidth(width) => Some((cell.symbol().to_string(), width.get())),
            _ => None,
        };
        screen.content.iter().filter_map(wide).collect()
    }

    fn texts(text: &'static str) -> Vec<String> {
        stretches(text).into_iter().map(|(text, _)| text).collect()
    }

    #[test]
    fn finds_right_to_left_stretches() {
        assert!(stretches("Radio 1 · Радио").is_empty());
        assert_eq!(stretches("Radio راديو صنعاء FM"), [("راديو صنعاء".into(), 11)], "with the space between");
        assert_eq!(texts("راديو طيف - صدى السوريين"), ["راديو طيف - صدى السوريين"], "and the signs");
        assert_eq!(texts("قرآن · موسيقى"), ["قرآن", "موسيقى"], "two tags, each a button");
        assert_eq!(texts("פופ  רוק"), ["פופ", "רוק"], "two columns");
    }

    #[test]
    fn looks_like_most_of_its_letters() {
        let found = Line::from(vec!["רדי".yellow().bold(), "ו חיפה".red()]);
        let mut screen = Buffer::with_lines([found]);
        join(&mut screen);
        let look = (screen[(0, 0)].fg, screen[(0, 0)].modifier);
        assert_eq!(look, (Color::Red, Modifier::empty()), "not like the few a search found");
    }

    #[test]
    fn takes_what_belongs_to_them() {
        assert_eq!(texts("إذاعة (مكة) FM"), ["إذاعة (مكة)"], "its own bracket");
        assert_eq!(texts("Radio (راديو)"), ["راديو"], "not another's");
        assert_eq!(texts("رائدة الص… LB"), ["رائدة الص…"], "cut short: that's its end");
        assert_eq!(texts("קול 88"), ["קול 88"]);
        assert_eq!(texts("קול 88 FM"), ["קול"], "the number is FM's");
        let count = Line::from(vec!["קול".red(), " 12".blue()]);
        assert_eq!(stretches(count), [("קול".into(), 3)], "a count beside it, in another colour");
    }
}
