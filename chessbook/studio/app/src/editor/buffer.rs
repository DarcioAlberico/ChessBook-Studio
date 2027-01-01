//! The text being edited, where its cursor is, and how to take a change back.

use std::ops::Range;

use unicode_segmentation::{GraphemeCursor, UnicodeSegmentation};

/// The selection: where it began and where the cursor is, in bytes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Cursor {
    pub anchor: usize,
    pub head: usize,
}

impl Cursor {
    pub fn at(place: usize) -> Cursor {
        Cursor { anchor: place, head: place }
    }

    pub fn range(self) -> Range<usize> {
        self.anchor.min(self.head)..self.anchor.max(self.head)
    }

    pub fn is_empty(self) -> bool {
        self.anchor == self.head
    }
}

/// What a change is, for the ones that make a single one to undo.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    Type,
    Erase,
    /// What an input method shows while a letter is being composed.
    Compose,
    /// Always undone by itself.
    Other,
}

struct Step {
    at: usize,
    old: String,
    new: String,
    before: Cursor,
    after: Cursor,
}

/// What there is to undo in a text and to do again.
#[derive(Default)]
pub struct Past {
    undo: Vec<Step>,
    redo: Vec<Step>,
}

#[derive(Default)]
pub struct Buffer {
    text: String,
    /// Where each line after the first begins.
    breaks: Vec<usize>,
    cursor: Cursor,
    undo: Vec<Step>,
    redo: Vec<Step>,
    /// What the last step to undo may still be joined by.
    act: Option<Act>,
    revision: u64,
}

impl Buffer {
    pub fn new(text: String) -> Buffer {
        let breaks = breaks(&text, 0).collect();
        Buffer { text, breaks, ..Buffer::default() }
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    /// Changes with the text.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn cursor(&self) -> Cursor {
        self.cursor
    }

    pub fn selected(&self) -> &str {
        &self.text[self.cursor.range()]
    }

    /// Moves the cursor, and so ends what was being typed.
    pub fn select(&mut self, cursor: Cursor) {
        let cursor = Cursor { anchor: self.settle(cursor.anchor), head: self.settle(cursor.head) };
        if self.cursor != cursor {
            self.cursor = cursor;
            self.act = None;
        }
    }

    /// The nearest place at or before `at` that is one.
    fn settle(&self, at: usize) -> usize {
        self.text.floor_char_boundary(at)
    }

    pub fn line_count(&self) -> usize {
        self.breaks.len() + 1
    }

    pub fn line_at(&self, place: usize) -> usize {
        self.breaks.partition_point(|start| *start <= place)
    }

    /// Where a line is, without its line end.
    pub fn line(&self, line: usize) -> Range<usize> {
        let start = if line == 0 { 0 } else { self.breaks[line - 1] };
        let end = self.breaks.get(line).map_or(self.text.len(), |next| next - 1);
        start..end
    }

    /// Puts `new` in place of `range` and the cursor after it.
    pub fn replace(&mut self, range: Range<usize>, new: &str, act: Act) {
        let after = Cursor::at(range.start + new.len());
        self.replace_and_select(range, new, act, after);
    }

    pub fn replace_and_select(&mut self, range: Range<usize>, new: &str, act: Act, after: Cursor) {
        if range.is_empty() && new.is_empty() {
            return;
        }
        let step = Step {
            at: range.start,
            old: self.text[range.clone()].to_string(),
            new: new.to_string(),
            before: self.cursor,
            after,
        };
        self.splice(range, new);
        self.cursor = after;
        self.redo.clear();
        let joins = act != Act::Other && self.act == Some(act);
        match self.undo.last_mut() {
            Some(last) if joins && last.touches(&step) && !last.ends_word(&step, act) => {
                last.join(step);
            }
            _ => self.undo.push(step),
        }
        self.act = Some(act);
    }

    /// Has nothing before now undone, and gives what there was.
    pub fn forget(&mut self) -> Past {
        self.act = None;
        Past { undo: std::mem::take(&mut self.undo), redo: std::mem::take(&mut self.redo) }
    }

    /// Takes back what was given by [`Buffer::forget`] of this very text.
    pub fn recall(&mut self, past: Past) {
        (self.undo, self.redo, self.act) = (past.undo, past.redo, None);
    }

    /// Has the next change undone apart from the last.
    pub fn finish(&mut self) {
        self.act = None;
    }

    fn splice(&mut self, range: Range<usize>, new: &str) {
        let first = self.breaks.partition_point(|start| *start <= range.start);
        let last = self.breaks.partition_point(|start| *start <= range.end);
        for start in &mut self.breaks[last..] {
            *start = *start - range.len() + new.len();
        }
        self.breaks.splice(first..last, breaks(new, range.start));
        self.text.replace_range(range, new);
        self.revision += 1;
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    pub fn undo(&mut self) {
        let Some(step) = self.undo.pop() else { return };
        self.splice(step.at..step.at + step.new.len(), &step.old);
        (self.cursor, self.act) = (step.before, None);
        self.redo.push(step);
    }

    pub fn redo(&mut self) {
        let Some(step) = self.redo.pop() else { return };
        self.splice(step.at..step.at + step.old.len(), &step.new);
        (self.cursor, self.act) = (step.after, None);
        self.undo.push(step);
    }

    /// The place one letter, as the reader sees letters, after `at`.
    pub fn next_letter(&self, at: usize) -> usize {
        let found = GraphemeCursor::new(at, self.text.len(), true).next_boundary(&self.text, 0);
        found.ok().flatten().unwrap_or(self.text.len())
    }

    pub fn previous_letter(&self, at: usize) -> usize {
        let found = GraphemeCursor::new(at, self.text.len(), true).prev_boundary(&self.text, 0);
        found.ok().flatten().unwrap_or(0)
    }

    /// Where the word after `at` begins, or the line ends.
    pub fn next_word(&self, at: usize) -> usize {
        let line = self.line(self.line_at(at));
        if at == line.end {
            return self.next_letter(at);
        }
        let mut words = self.text[at..line.end].split_word_bound_indices().skip(1);
        words.find(|(_, word)| !word.trim().is_empty()).map_or(line.end, |(start, _)| at + start)
    }

    /// Where the word before `at` begins.
    pub fn previous_word(&self, at: usize) -> usize {
        let line = self.line(self.line_at(at));
        if at == line.start {
            return self.previous_letter(at);
        }
        let mut words = self.text[line.start..at].split_word_bound_indices().rev();
        let found = words.find(|(_, word)| !word.trim().is_empty());
        found.map_or(line.start, |(start, _)| line.start + start)
    }

    /// The word, the space or the sign at `at`.
    pub fn word(&self, at: usize) -> Range<usize> {
        let line = self.line(self.line_at(at));
        let place = at - line.start;
        self.text[line.clone()]
            .split_word_bound_indices()
            .map(|(start, word)| start..start + word.len())
            .find(|word| word.contains(&place))
            .map_or(at..at, |word| line.start + word.start..line.start + word.end)
    }
}

fn breaks(text: &str, at: usize) -> impl Iterator<Item = usize> {
    text.match_indices('\n').map(move |(found, _)| at + found + 1)
}

impl Step {
    /// Whether `next` changes what this one wrote, or what is beside it.
    fn touches(&self, next: &Step) -> bool {
        next.at <= self.at + self.new.len() && self.at <= next.at + next.old.len()
    }

    /// Whether `next` begins another word or line, to be undone apart.
    fn ends_word(&self, next: &Step, act: Act) -> bool {
        let spaced = |text: &str, last: bool| {
            let letter = if last { text.chars().next_back() } else { text.chars().next() };
            letter.is_some_and(char::is_whitespace)
        };
        act == Act::Type && spaced(&self.new, true) && !spaced(&next.new, false)
    }

    /// Makes this step and `next`, which touches it, a single one.
    fn join(&mut self, next: Step) {
        let end = self.at + self.new.len();
        let next_end = next.at + next.old.len();
        // What `next` took from around what this step had written.
        let before = &next.old[..self.at.saturating_sub(next.at)];
        let after = &next.old[next.old.len() - next_end.saturating_sub(end)..];
        self.old = [before, &self.old, after].concat();
        let kept_before = &self.new[..next.at.saturating_sub(self.at)];
        let kept_after = &self.new[self.new.len() - end.saturating_sub(next_end)..];
        self.new = [kept_before, &next.new, kept_after].concat();
        self.at = self.at.min(next.at);
        self.after = next.after;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(buffer: &mut Buffer, text: &str) {
        for letter in text.split("").filter(|letter| !letter.is_empty()) {
            buffer.replace(buffer.cursor().range(), letter, Act::Type);
        }
    }

    fn erase(buffer: &mut Buffer) {
        let at = buffer.cursor().head;
        buffer.replace(buffer.previous_letter(at)..at, "", Act::Erase);
    }

    #[test]
    fn a_word_is_undone_at_once_and_comes_back() {
        let mut buffer = Buffer::new("<p></p>".into());
        buffer.select(Cursor::at(3));
        write(&mut buffer, "peão  dama");
        buffer.undo();
        assert_eq!((buffer.text(), buffer.cursor().head), ("<p>peão  </p>", 10));
        buffer.undo();
        assert_eq!((buffer.text(), buffer.can_undo()), ("<p></p>", false));
        buffer.redo();
        buffer.redo();
        assert_eq!((buffer.text(), buffer.can_redo()), ("<p>peão  dama</p>", false));
        // Moving the cursor away ends the word.
        write(&mut buffer, "s");
        buffer.select(Cursor::at(3));
        buffer.select(Cursor::at(15));
        write(&mut buffer, "!");
        buffer.undo();
        assert_eq!(buffer.text(), "<p>peão  damas</p>");
    }

    #[test]
    fn what_is_erased_one_by_one_is_undone_at_once() {
        let mut buffer = Buffer::new("um\ndois".into());
        buffer.select(Cursor::at(5));
        for _ in 0..4 {
            erase(&mut buffer);
        }
        // And forwards.
        buffer.replace(1..2, "", Act::Erase);
        assert_eq!((buffer.text(), buffer.line_count()), ("us", 1));
        buffer.undo();
        assert_eq!((buffer.text(), buffer.cursor().head), ("um\ndois", 5));
        assert_eq!((buffer.line_count(), buffer.can_undo()), (2, false));
    }

    #[test]
    fn any_two_changes_that_touch_join_into_one() {
        let start = "abcdefgh";
        for first in ranges(start.len()) {
            for second in ranges(start.len() - first.len() + 2) {
                let mut buffer = Buffer::new(start.into());
                buffer.replace(first.clone(), "XY", Act::Compose);
                buffer.replace(second.clone(), "Z", Act::Compose);
                let end = buffer.text().to_string();
                buffer.undo();
                let touch = second.start <= first.start + 2 && first.start <= second.end;
                assert_eq!(buffer.can_undo(), !touch, "{first:?} {second:?}");
                buffer.undo();
                assert_eq!(buffer.text(), start, "{first:?} {second:?}");
                buffer.redo();
                buffer.redo();
                assert_eq!(buffer.text(), end, "{first:?} {second:?}");
            }
        }
    }

    fn ranges(length: usize) -> Vec<Range<usize>> {
        (0..=length).flat_map(|start| (start..=length).map(move |end| start..end)).collect()
    }

    #[test]
    fn the_lines_follow_every_change() {
        for new in ["", "x", "\n", "x\n\ny"] {
            for range in ranges(7) {
                let mut buffer = Buffer::new("a\n\nbc\nd".into());
                buffer.replace(range.clone(), new, Act::Other);
                let lines: Vec<&str> = (0..buffer.line_count())
                    .map(|line| &buffer.text()[buffer.line(line)])
                    .collect();
                assert_eq!(lines, buffer.text().split('\n').collect::<Vec<_>>());
                for at in 0..=buffer.text().len() {
                    let line = buffer.line(buffer.line_at(at));
                    assert!(line.start <= at && at <= line.end);
                }
            }
        }
    }

    #[test]
    fn letters_and_words_are_the_readers() {
        // The accent and the skin of the hand are letters of their own to the
        // computer.
        let text = "o pea\u{303}o, 👍🏽.\n fim";
        let buffer = Buffer::new(text.into());
        let steps = |next: &dyn Fn(usize) -> usize, mut at: usize| {
            let mut found = Vec::new();
            loop {
                let to = next(at);
                if to == at {
                    return found;
                }
                found.push(to);
                at = to;
            }
        };
        let letters = steps(&|at| buffer.next_letter(at), 0);
        let mut back = steps(&|at| buffer.previous_letter(at), text.len());
        back.reverse();
        assert_eq!(letters.len(), 15);
        assert_eq!(letters[..14], back[1..]);
        let words: Vec<&str> = steps(&|at| buffer.next_word(at), 0)
            .windows(2)
            .map(|pair| &text[pair[0]..pair[1]])
            .collect();
        assert_eq!(words, ["pea\u{303}o", ", ", "👍🏽", ".", "\n", " ", "fim"]);
        assert_eq!(buffer.previous_word(text.len()), text.len() - 3);
        assert_eq!(buffer.previous_word(8), 2);
        assert_eq!(buffer.previous_word(2), 0);
        assert_eq!(&text[buffer.word(3)], "pea\u{303}o");
        assert_eq!(buffer.word(text.len()), text.len()..text.len());
    }
}
