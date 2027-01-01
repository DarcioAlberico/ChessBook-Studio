//! The changes to the whole book that can be taken back: the files that were
//! deleted, renamed, merged or written anew by a command, all at once.

use std::collections::BTreeMap;

use eframe::egui::Context;
use studio_book::{Book, Turn};

use crate::editor::Former;
use crate::open::Open;
use crate::{Question, Studio};

/// How many of them can be.
const KEPT: usize = 30;

/// The new path of each file that went to another.
pub type Moves = BTreeMap<String, String>;

/// What there was to undo in the texts that are no longer as they were, by the
/// paths they had.
pub type Formers = BTreeMap<String, Former>;

pub struct Step {
    pub turn: Turn,
    pub moves: Moves,
    /// Of the texts as they were before it, and as they were after.
    pub formers: [Formers; 2],
}

/// A change that the present frame may not be done with.
struct Begun {
    before: Box<Book>,
    moves: Moves,
    formers: Formers,
    /// Whether nothing but the texts of files changed, which each editor can
    /// undo by itself.
    is_of_texts: bool,
}

#[derive(Default)]
pub struct Turns {
    done: Vec<Step>,
    undone: Vec<Step>,
    begun: Option<Begun>,
}

impl Turns {
    /// Has what follows be one change, with whatever else this frame does.
    pub fn begin(&mut self, before: impl FnOnce() -> Book) {
        self.begun.get_or_insert_with(|| Begun {
            before: Box::new(before()),
            moves: Moves::new(),
            formers: Formers::new(),
            is_of_texts: true,
        });
    }

    pub fn has_begun(&self) -> bool {
        self.begun.is_some()
    }

    /// Adds to the change that was begun what was done to the files.
    pub fn go_on(&mut self, moves: &Moves, formers: Formers) {
        let Some(begun) = &mut self.begun else { return };
        begun.is_of_texts = false;
        let back = reversed(&begun.moves);
        for (path, former) in formers {
            let first = back.get(&path).cloned().unwrap_or(path);
            begun.formers.entry(first).or_insert(former);
        }
        for path in begun.moves.values_mut() {
            if let Some(new) = moves.get(path) {
                path.clone_from(new);
            }
        }
        for (path, new) in moves.iter().filter(|(path, _)| !back.contains_key(*path)) {
            begun.moves.insert(path.clone(), new.clone());
        }
    }

    /// Ends the change that was begun, which can be taken back from now on.
    pub fn finish(&mut self, now: &Book) {
        let Some(Begun { before, moves, formers, is_of_texts }) = self.begun.take() else { return };
        let Some(turn) = Turn::between(&before, now) else { return };
        if is_of_texts && turn.is_small() {
            return;
        }
        self.undone.clear();
        self.done.push(Step { turn, moves, formers: [formers, Formers::new()] });
        if self.done.len() > KEPT {
            self.done.remove(0);
        }
    }

    pub fn forget(&mut self) {
        *self = Turns::default();
    }

    fn side(&mut self, is_back: bool) -> &mut Vec<Step> {
        if is_back { &mut self.done } else { &mut self.undone }
    }

    pub fn can(&self, is_back: bool) -> bool {
        self.begun.is_none() && !if is_back { &self.done } else { &self.undone }.is_empty()
    }

    /// The next one to take. The ones that other ways took already are let go.
    pub fn next(&mut self, book: &Book, is_back: bool) -> Option<&Step> {
        let steps = self.side(is_back);
        while steps.pop_if(|step| book.is_turned(&step.turn, is_back)).is_some() {}
        steps.last()
    }

    pub fn take(&mut self, is_back: bool) -> Option<Step> {
        self.side(is_back).pop()
    }

    /// Keeps one that was taken, to go the other way.
    pub fn keep(&mut self, step: Step, is_back: bool) {
        self.side(!is_back).push(step);
    }
}

pub fn reversed(moves: &Moves) -> Moves {
    moves.iter().map(|(old, new)| (new.clone(), old.clone())).collect()
}

impl Studio {
    /// Takes the last change of the book back, or does it again, asking first
    /// when that would lose what was written since.
    pub(crate) fn turn_book(&mut self, ctx: &Context, is_back: bool) {
        self.settle(ctx);
        let Some(open) = &mut self.open else { return };
        let Some(step) = open.turns.next(&open.book, is_back) else {
            return self.say(if is_back {
                "There is no change of the book to undo."
            } else {
                "There is no change of the book to do again."
            });
        };
        let changed = open.book.changed_since(&step.turn, is_back);
        if changed.is_empty() {
            return self.take_turn(ctx, is_back);
        }
        let text = self.words.get(
            "These files were changed since then, and will lose what was changed in them. \
             Do you want to go on?",
        );
        let text = format!("{text}\n{}", crate::browser::list(&changed));
        self.question = Some(Question::Turn { is_back, text });
    }

    pub(crate) fn take_turn(&mut self, ctx: &Context, is_back: bool) {
        let Some(count) = self.open.as_mut().and_then(|open| open.take_turn(ctx, is_back)) else {
            return;
        };
        let said = if is_back {
            "The last change of the book was undone. Files: %1"
        } else {
            "The change of the book was done again. Files: %1"
        };
        self.status = self.words.with(said, &count.to_string());
    }
}

impl Open {
    fn take_turn(&mut self, ctx: &Context, is_back: bool) -> Option<usize> {
        let Step { turn, moves, mut formers } = self.turns.take(is_back)?;
        let before = self.book.clone();
        let onward = if is_back { reversed(&moves) } else { moves.clone() };
        self.book.take_turn(&turn, is_back);
        self.reach(&onward);
        let (from, to) = (usize::from(is_back), usize::from(!is_back));
        formers[from] = self.carry(ctx, &onward);
        for (path, former) in std::mem::take(&mut formers[to]) {
            self.recall(&path, former);
        }
        // Nobody is typing: the page need not wait.
        self.changed_at = f64::NEG_INFINITY;
        let known: Vec<&str> = before.paths().collect();
        let new = self.book.paths().filter(|path| known.binary_search(path).is_err());
        let new: Vec<String> = new.map(str::to_string).collect();
        if !new.is_empty() {
            self.reveal(new);
        }
        let count = turn.paths().count();
        // With what was written since, which going the other way brings back.
        let sides = if is_back { (&self.book, &before) } else { (&before, &self.book) };
        if let Some(turn) = Turn::between(sides.0, sides.1) {
            self.turns.keep(Step { turn, moves, formers }, is_back);
        }
        Some(count)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn blank() -> Book {
        Book::new([("l.opf".to_string(), b"<package/>".to_vec())].into())
    }

    fn moves(pairs: &[(&str, &str)]) -> Moves {
        pairs.iter().map(|(old, new)| (old.to_string(), new.to_string())).collect()
    }

    fn begun(turns: &Turns) -> &Moves {
        &turns.begun.as_ref().unwrap().moves
    }

    #[test]
    fn files_that_move_twice_in_a_change_went_from_the_first_place_to_the_last() {
        let mut turns = Turns::default();
        turns.begin(blank);
        turns.go_on(&moves(&[("a", "b"), ("b", "a")]), Formers::new());
        turns.go_on(&moves(&[("b", "c"), ("d", "e")]), Formers::new());
        assert_eq!(*begun(&turns), moves(&[("a", "c"), ("b", "a"), ("d", "e")]));
    }

    #[test]
    fn only_the_last_changes_are_kept_and_a_new_one_ends_what_was_undone() {
        let mut turns = Turns::default();
        let mut book = blank();
        let opf = book.opf().unwrap().to_string();
        for round in 0..KEPT + 5 {
            let before = book.clone();
            turns.begin(|| before);
            turns.go_on(&Moves::new(), Formers::new());
            book.set_text(&opf, &format!("<package id='{round}'/>"));
            turns.finish(&book);
        }
        assert_eq!(turns.done.len(), KEPT);
        let step = turns.take(true).unwrap();
        turns.keep(step, true);
        assert!(turns.can(false));
        // What changes nothing is no change.
        let same = book.clone();
        turns.begin(|| same);
        turns.go_on(&Moves::new(), Formers::new());
        turns.finish(&book);
        assert!(turns.can(false) && turns.done.len() == KEPT - 1);
        let before = book.clone();
        turns.begin(|| before);
        turns.go_on(&Moves::new(), Formers::new());
        book.set_text(&opf, "<package/>");
        turns.finish(&book);
        assert!(!turns.can(false));
        // The text of one file is undone where it is written.
        let before = book.clone();
        turns.begin(|| before);
        book.set_text(&opf, "<package id='x'/>");
        turns.finish(&book);
        assert_eq!(turns.done.len(), KEPT);
    }
}
