//! A list whose rows may be under one another, and what is done to one of them.

use std::ops::Range;

/// A row, under the last one before it that is less deep.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Row<T> {
    pub depth: usize,
    pub item: T,
}

pub trait Item: Clone + Default {
    /// Whether others may be under it.
    fn can_hold(&self) -> bool {
        true
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Outline<T> {
    pub rows: Vec<Row<T>>,
    pub selected: usize,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Act {
    Left,
    Right,
    Up,
    Down,
    AddAbove,
    AddBelow,
    Delete,
}

impl<T: Item> Outline<T> {
    pub fn new(rows: Vec<Row<T>>) -> Outline<T> {
        Outline { rows, selected: 0 }
    }

    pub fn selected(&mut self) -> Option<&mut T> {
        self.rows.get_mut(self.selected).map(|row| &mut row.item)
    }

    /// A row and what is under it.
    pub fn branch(&self, at: usize) -> Range<usize> {
        branch(&self.rows, at)
    }

    /// Whether something can be done to the selected row.
    pub fn can(&self, act: Act) -> bool {
        self.clone().act(act)
    }

    /// Does something to the selected row, or gives `false` when it cannot be
    /// done. What is under the row goes with it.
    pub fn act(&mut self, act: Act) -> bool {
        let at = self.selected;
        let Some(depth) = self.rows.get(at).map(|row| row.depth) else {
            let adds = matches!(act, Act::AddAbove | Act::AddBelow);
            if adds {
                self.rows.push(Row::default());
            }
            return adds;
        };
        let own = self.branch(at);
        match act {
            Act::Left if depth > 0 => {
                self.rows[own.clone()].iter_mut().for_each(|row| row.depth -= 1);
                if !self.rows[at].item.can_hold() {
                    // The ones after it would be under it.
                    let others = self.rows[own.end..].iter();
                    let others = others.take_while(|row| row.depth >= depth).count();
                    self.rows[at..own.end + others].rotate_left(own.len());
                    self.selected += others;
                }
            }
            Act::Right => {
                let before = self.rows[..at].iter().rfind(|row| row.depth <= depth);
                if !before.is_some_and(|it| it.depth == depth && it.item.can_hold()) {
                    return false;
                }
                self.rows[own].iter_mut().for_each(|row| row.depth += 1);
            }
            Act::Up => {
                let before = self.rows[..at].iter().rposition(|row| row.depth <= depth);
                let Some(before) = before.filter(|it| self.rows[*it].depth == depth) else {
                    return false;
                };
                self.rows[before..own.end].rotate_left(at - before);
                self.selected = before;
            }
            Act::Down => {
                let next = own.end;
                if self.rows.get(next).is_none_or(|row| row.depth != depth) {
                    return false;
                }
                let end = self.branch(next).end;
                self.rows[at..end].rotate_left(own.len());
                self.selected = at + end - next;
            }
            Act::AddAbove => self.rows.insert(at, Row { depth, ..Row::default() }),
            Act::AddBelow => {
                self.rows.insert(own.end, Row { depth, ..Row::default() });
                self.selected = own.end;
            }
            Act::Delete => {
                self.rows.drain(own);
                self.selected = at.min(self.rows.len().saturating_sub(1));
            }
            Act::Left => return false,
        }
        true
    }
}

pub fn branch<T>(rows: &[Row<T>], at: usize) -> Range<usize> {
    let under = rows[at + 1..].iter().take_while(|row| row.depth > rows[at].depth).count();
    at..at + 1 + under
}

#[cfg(test)]
mod tests {
    use super::*;

    impl Item for &str {
        /// The ones with a capital do.
        fn can_hold(&self) -> bool {
            self.starts_with(char::is_uppercase)
        }
    }

    /// `A`, with `B` and under it `C`, then `D`, is `A .B ..C D`.
    fn outline(rows: &'static str) -> Outline<&'static str> {
        let row = |text: &'static str| {
            let item = text.trim_start_matches('.');
            Row { depth: text.len() - item.len(), item }
        };
        Outline::new(rows.split_whitespace().map(row).collect())
    }

    fn text(outline: &Outline<&str>) -> String {
        let row = |row: &Row<&str>| format!("{}{}", ".".repeat(row.depth), row.item);
        outline.rows.iter().map(row).collect::<Vec<_>>().join(" ")
    }

    fn check(start: &'static str, cases: &[(usize, Act, &str, usize)]) {
        for (at, act, expected, selected) in cases {
            let mut outline = outline(start);
            outline.selected = *at;
            let is_done = outline.act(*act);
            assert_eq!(is_done, !expected.is_empty(), "{at} {act:?}");
            let expected = if is_done { expected } else { start };
            assert_eq!((text(&outline).as_str(), outline.selected), (expected, *selected));
        }
    }

    #[test]
    fn a_row_moves_with_what_is_under_it() {
        check(
            "A .B ..C D",
            &[
                (1, Act::Left, "A B .C D", 1),
                (1, Act::Up, "", 1),
                (1, Act::Down, "", 1),
                (3, Act::Up, "D A .B ..C", 0),
                (0, Act::Down, "D A .B ..C", 1),
                (3, Act::Right, "A .B ..C .D", 3),
                (1, Act::Right, "", 1),
                (0, Act::Left, "", 0),
                (0, Act::Delete, "D", 0),
                (3, Act::Delete, "A .B ..C", 2),
                (1, Act::AddAbove, "A . .B ..C D", 1),
                (1, Act::AddBelow, "A .B ..C . D", 3),
            ],
        );
        let mut none = outline("");
        assert!(!none.act(Act::Up) && none.act(Act::AddBelow));
        assert_eq!(none.rows.len(), 1);
    }

    #[test]
    fn nothing_goes_under_a_row_that_holds_nothing() {
        check(
            "A .b .c D e",
            &[
                (1, Act::Left, "A .c b D e", 2),
                (2, Act::Right, "", 2),
                (4, Act::Right, "A .b .c D .e", 4),
                (3, Act::Right, "A .b .c .D e", 3),
            ],
        );
    }
}
