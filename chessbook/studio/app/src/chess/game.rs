//! The game the cursor is in, in a PGN file of the book.

use std::ops::Range;

use sigil_chess::core::caret::resolve_caret;
use sigil_chess::core::desk::numbered;
use sigil_chess::core::game::Game;
use sigil_chess::core::pgn::{game_to_pgn, parse_pgn_text};
use sigil_chess::core::pgn_source::game_at;

use super::core::{byte_of, deep, unit_of, units};
use crate::editor::{Cursor, Editor};
use crate::lang::Words;

/// Where in the file a game is, and what was read of it.
#[derive(Clone)]
pub struct Source {
    pub path: String,
    pub range: Range<usize>,
    pub game: Game,
    /// Why the game is not to be written over, in English.
    pub hold: Option<&'static str>,
}

/// The position after the move the cursor is at.
pub struct Position {
    pub fen: String,
    pub caption: String,
}

pub fn is_pgn(path: &str) -> bool {
    path.rsplit_once('.').is_some_and(|(_, extension)| extension.eq_ignore_ascii_case("pgn"))
}

/// The stretch of `text` that holds the game at `at`.
pub fn range_at(text: &str, at: usize) -> Range<usize> {
    let units = units(text);
    let (start, end) = game_at(&units, unit_of(text, at));
    byte_of(text, start)..byte_of(text, end)
}

impl Source {
    pub fn read(path: &str, text: &str, range: Range<usize>) -> Option<Source> {
        let part = &text[range.clone()];
        let mut report = deep(|| parse_pgn_text(part, "")).ok()?;
        let hold = if report.games.len() > 1 {
            Some(
                "There is no blank line between this game and the next, so they cannot be told \
                 apart in the file. The first one will be analysed.",
            )
        } else if !report.lossless() {
            Some(
                "Part of this game could not be read, probably because of a mistyped or illegal \
                 move. It can be analysed as far as it was read.",
            )
        } else {
            None
        };
        if report.games.is_empty() {
            return None;
        }
        let game = report.games.swap_remove(0);
        (!game.moves.is_empty()).then(|| Source { path: path.into(), range, game, hold })
    }

    /// Writes the game as it now is in its place in the file.
    pub fn write(&mut self, editor: &mut Editor) -> Result<(), String> {
        let game = &self.game;
        let text = deep(|| game_to_pgn(game, 80))?;
        let text = format!("{}\n\n", text.trim());
        let cursor = Cursor::at(self.range.start);
        editor.replace_found(self.range.clone(), &text, cursor);
        self.range.end = self.range.start + text.len();
        Ok(())
    }
}

/// The position at `at`, a place in the game that `range` holds.
pub fn position_at(words: &Words, text: &str, range: &Range<usize>, at: usize) -> Position {
    let before = &text[range.start..at.max(range.start)];
    let found = resolve_caret(before, before.chars().count() as i64);
    let mut caption = if found.san.is_empty() {
        words.get("Start of game").to_string()
    } else {
        numbered(found.ply as i64, &found.san)
    };
    if found.in_variation {
        caption = format!("{caption} {}", words.get("(variation)"));
    }
    // A header that the cursor is in is no move that could not be read.
    if !found.unread_token.is_empty() && !found.unread_token.starts_with('[') {
        caption = format!("{caption} — {}", words.with("stopped at \"%1\"", &found.unread_token));
    }
    Position { fen: found.fen, caption }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TWO: &str =
        "[White \"São\"]\n\n1. e4 e5 (1... c5 2. Nf3) 2. Nf3 *\n\n[White \"B\"]\n\n1. d4 *\n";

    #[test]
    fn the_game_is_the_one_around_the_cursor() {
        let second = TWO.rfind("[White").unwrap();
        assert_eq!(range_at(TWO, 20), 0..second);
        assert_eq!(range_at(TWO, second), 0..second, "before its first letter");
        assert_eq!(range_at(TWO, second + 1), second..TWO.len());
    }

    #[test]
    fn the_position_is_the_one_after_the_move_before_the_cursor() {
        let words = Words::default();
        let range = range_at(TWO, 20);
        let said = |upto: &str| {
            let at = TWO.find(upto).unwrap() + upto.len();
            position_at(&words, TWO, &range, at).caption
        };
        assert_eq!(said("[White"), "Start of game");
        assert_eq!(said("1. e4"), "1. e4");
        assert_eq!(said("2. Nf3"), "2. Nf3 (variation)");
        assert_eq!(said(") 2. Nf3"), "2. Nf3");
    }

    #[test]
    fn a_game_that_was_not_read_whole_is_not_to_be_written_over() {
        let read = |text: &str| Source::read("a.pgn", text, 0..text.len());
        assert!(read("[White \"A\"]\n\n1. e4 e5 *\n").unwrap().hold.is_none());
        assert!(read("[White \"A\"]\n\n1. e4 Ke5 2. d4 *\n").unwrap().hold.is_some());
        assert!(read("nothing here").is_none());
    }
}
