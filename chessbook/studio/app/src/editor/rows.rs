//! How the lines of a text break to fit the window.
//!
//! The whole text is measured and only what is in sight is laid out, so the
//! height of the text is always known, even in a file that is a single line.

use std::collections::HashMap;
use std::ops::Range;

/// How wide each letter is, asked of the fonts only once.
pub struct Widths {
    plain: [Option<f32>; 128],
    others: HashMap<char, f32>,
}

impl Default for Widths {
    fn default() -> Widths {
        Widths { plain: [None; 128], others: HashMap::new() }
    }
}

impl Widths {
    fn get(&mut self, letter: char, measure: &mut impl FnMut(char) -> f32) -> f32 {
        match self.plain.get_mut(letter as usize) {
            Some(width) => *width.get_or_insert_with(|| measure(letter)),
            None => *self.others.entry(letter).or_insert_with(|| measure(letter)),
        }
    }
}

#[derive(Default)]
pub struct Rows {
    /// Where each row begins. There is always one.
    starts: Vec<usize>,
    end: usize,
    widest: f32,
}

impl Rows {
    /// Breaks `text` after a space where one is in reach. The spaces a row ends
    /// with may go past `width`.
    pub fn new(
        text: &str,
        width: f32,
        widths: &mut Widths,
        mut measure: impl FnMut(char) -> f32,
    ) -> Rows {
        let mut starts = vec![0];
        let mut widest: f32 = 0.0;
        let mut row = 0;
        // How far the present row goes, and where it may be broken: the place
        // and how far the row went until there.
        let (mut x, mut gap) = (0.0, None);
        for (at, letter) in text.char_indices() {
            if letter == '\n' {
                row = at + 1;
                starts.push(row);
                (x, gap) = (0.0, None);
                continue;
            }
            let wide = widths.get(letter, &mut measure);
            let is_space = letter.is_whitespace();
            if x + wide > width && !is_space && at > row {
                let (place, until) = gap.take().unwrap_or((at, x));
                row = place;
                starts.push(row);
                x -= until;
                // The word alone may still not fit.
                if x + wide > width && at > row {
                    row = at;
                    starts.push(row);
                    x = 0.0;
                }
            }
            x += wide;
            widest = widest.max(x);
            if is_space {
                gap = Some((at + letter.len_utf8(), x));
            }
        }
        Rows { starts, end: text.len(), widest }
    }

    /// How far the longest goes.
    pub fn widest(&self) -> f32 {
        self.widest
    }

    pub fn len(&self) -> usize {
        self.starts.len()
    }

    /// What a row holds, its line end with it.
    pub fn range(&self, row: usize) -> Range<usize> {
        self.starts[row]..self.starts.get(row + 1).copied().unwrap_or(self.end)
    }

    pub fn at(&self, place: usize) -> usize {
        self.starts.partition_point(|start| *start <= place).saturating_sub(1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows(text: &str, width: f32) -> Vec<&str> {
        let measure = |letter| match letter {
            '\u{303}' => 0.0,
            '国' => 2.0,
            _ => 1.0,
        };
        let rows = Rows::new(text, width, &mut Widths::default(), measure);
        (0..rows.len()).map(|row| &text[rows.range(row)]).collect()
    }

    #[test]
    fn a_line_breaks_after_its_last_space_that_fits() {
        assert_eq!(rows("o rei e a dama", 6.0), ["o rei ", "e a ", "dama"]);
        assert_eq!(rows("o rei    e", 5.0), ["o rei    ", "e"]);
        assert_eq!(rows("o\n\nrei\n", 5.0), ["o\n", "\n", "rei\n", ""]);
        assert_eq!(rows("", 5.0), [""]);
    }

    #[test]
    fn a_word_that_never_fits_is_cut() {
        assert_eq!(rows("a xadrezista b", 4.0), ["a ", "xadr", "ezis", "ta b"]);
        assert_eq!(rows("ab 国国国", 5.0), ["ab ", "国国", "国"]);
        // The accent stays with its letter, and even a letter wider than the
        // window has its row.
        assert_eq!(rows("aaa\u{303}aa", 3.0), ["aaa\u{303}", "aa"]);
        assert_eq!(rows("国国", 1.0), ["国", "国"]);
    }

    #[test]
    fn every_row_fits_and_none_is_lost() {
        let text = "<p>o  rei\tpreto 国 e a da\u{303}ma</p>\n\n xadrezista\n";
        for width in 1..40 {
            let found = rows(text, width as f32);
            assert_eq!(found.concat(), text);
            for row in found {
                let letters = row.trim_end().chars();
                let wide: usize = letters.map(|c| if c == '国' { 2 } else { 1 }).sum();
                let accents = row.matches('\u{303}').count();
                assert!(wide - accents <= width || row.trim_end().chars().count() == 1);
            }
        }
    }

    #[test]
    fn a_place_is_in_the_row_that_begins_before_it() {
        let text = "o rei\ne";
        let rows = Rows::new(text, 3.0, &mut Widths::default(), |_| 1.0);
        let found: Vec<usize> = (0..=text.len()).map(|at| rows.at(at)).collect();
        assert_eq!(found, [0, 0, 1, 1, 1, 1, 2, 2]);
    }
}
