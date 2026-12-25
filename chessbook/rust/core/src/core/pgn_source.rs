//! PGN as it sits in an editor: where a game begins and ends, and what each
//! stretch of a line is.
//!
//! The editor counts in UTF-16 units and asks on every caret move and for every
//! line it paints, so these work on its buffer as it is, without a copy.

use crate::pystr;

const fn unit(c: char) -> u16 {
    c as u16
}

/// A unit as a character. Half of a surrogate pair is no character that PGN
/// gives a meaning to.
fn char_of(unit: u16) -> char {
    char::from_u32(u32::from(unit)).unwrap_or(char::REPLACEMENT_CHARACTER)
}

fn is_space(unit: u16) -> bool {
    char_of(unit).is_whitespace()
}

/// Start and end of the game at `offset`.
///
/// A game starts at a tag line with nothing but blank lines above it, the only
/// place outside a comment where PGN lets a line begin with `[`. The search
/// goes out from the caret, because the file may be megabytes long.
pub fn game_at(text: &[u16], offset: usize) -> (usize, usize) {
    let offset = offset.min(text.len());
    let start = (1..offset).rev().find(|&at| is_game_start(text, at)).unwrap_or(0);
    let end = (start + 1..text.len()).find(|&at| is_game_start(text, at)).unwrap_or(text.len());
    (start, end)
}

/// Whether the unit at `index` is a `[` that opens a game's tag section.
fn is_game_start(text: &[u16], index: usize) -> bool {
    if text[index] != unit('[') {
        return false;
    }
    let without_blanks = |mut text: &'_ [u16]| {
        while let [rest @ .., last] = text
            && [unit(' '), unit('\t')].contains(last)
        {
            text = rest;
        }
        text.len()
    };
    let above = &text[..without_blanks(&text[..index])];
    let [above @ .., newline] = above else { return false };
    if *newline != unit('\n') {
        return false;
    }
    let above = above.strip_suffix(&[unit('\r')]).unwrap_or(above);
    let above = &above[..without_blanks(above)];
    above.last().is_none_or(|last| *last == unit('\n'))
}

/// What a stretch of a line is. The numbers are part of the C interface.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum Kind {
    Comment = 0,
    /// Brackets, and the result that ends a game.
    Structure = 1,
    TagName = 2,
    TagValue = 3,
    MoveNumber = 4,
    Move = 5,
    Nag = 6,
}

/// Names the parts of one line, in order, as start and length.
///
/// `in_comment` says that a brace comment was open when the line began; the
/// answer says whether one is open at its end. Whether a move is legal is not
/// asked: that takes a board, and belongs to the validator.
pub fn highlight(line: &[u16], in_comment: bool, mut mark: impl FnMut(usize, usize, Kind)) -> bool {
    let mut at = 0;
    let mut open = in_comment;
    while at < line.len() {
        let first = line[at];
        if open || first == unit('{') {
            let close = line[at..].iter().position(|&c| c == unit('}'));
            let length = close.map_or(line.len() - at, |close| close + 1);
            mark(at, length, Kind::Comment);
            open = close.is_none();
            at += length;
        } else if is_space(first) {
            at += 1;
        } else if first == unit(';') || (first == unit('%') && at == 0) {
            // The rest of the line; `%` escapes one only in the first column.
            mark(at, line.len() - at, Kind::Comment);
            return false;
        } else if first == unit('[') {
            at = tag_pair(line, at, &mut mark);
        } else if first == unit('(') || first == unit(')') {
            mark(at, 1, Kind::Structure);
            at += 1;
        } else {
            let ends = |c: u16| is_space(c) || ['{', '(', ')', ';'].map(unit).contains(&c);
            let length = line[at..].iter().position(|&c| ends(c)).unwrap_or(line.len() - at);
            mark(at, length, token_kind(&line[at..at + length]));
            at += length;
        }
    }
    open
}

/// `[Name "value"]` from `start`; returns the index just past it.
fn tag_pair(line: &[u16], start: usize, mark: &mut impl FnMut(usize, usize, Kind)) -> usize {
    mark(start, 1, Kind::Structure);
    let name = start + 1;
    let is_name = |c: u16| c == unit('_') || pystr::is_alnum(char_of(c));
    let mut at = line[name..].iter().position(|&c| !is_name(c)).map_or(line.len(), |n| name + n);
    if at > name {
        mark(name, at - name, Kind::TagName);
    }
    while at < line.len() && line[at] != unit(']') {
        if line[at] != unit('"') {
            at += 1;
            continue;
        }
        // A value that lost its closing quote is marked to the end of the line:
        // it is a common defect, and has to look wrong.
        let quote = at;
        at += 1;
        while at < line.len() && line[at] != unit('"') {
            at += if line[at] == unit('\\') { 2 } else { 1 };
        }
        at = (at + 1).min(line.len());
        mark(quote, at - quote, Kind::TagValue);
    }
    if at < line.len() {
        mark(at, 1, Kind::Structure);
        at += 1;
    }
    at
}

fn token_kind(token: &[u16]) -> Kind {
    let is = |text: &str| text.encode_utf16().eq(token.iter().copied());
    if ["1-0", "0-1", "1/2-1/2", "*"].into_iter().any(is) {
        Kind::Structure
    } else if token[0] == unit('$') {
        Kind::Nag
    } else if pystr::is_decimal(char_of(token[0])) {
        Kind::MoveNumber
    } else {
        Kind::Move
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn units(text: &str) -> Vec<u16> {
        text.encode_utf16().collect()
    }

    fn game(text: &str, offset: usize) -> String {
        let text = units(text);
        let (start, end) = game_at(&text, offset);
        String::from_utf16(&text[start..end]).unwrap()
    }

    fn parts(line: &str, in_comment: bool) -> (Vec<(String, Kind)>, bool) {
        let line = units(line);
        let mut parts = Vec::new();
        let open = highlight(&line, in_comment, |start, length, kind| {
            parts.push((String::from_utf16(&line[start..start + length]).unwrap(), kind));
        });
        (parts, open)
    }

    #[test]
    fn a_game_runs_to_the_next_tag_section() {
        let first = "[Event \"é😀\"]\n[Site \"x\"]\n\n1. e4 { [not a tag] } *\n\n";
        let second = "[Event \"b\"]\n\n1. d4 *\n";
        let text = format!("{first}{second}");
        let border = units(first).len();
        assert_eq!(game(&text, 0), first);
        assert_eq!(game(&text, border - 1), first);
        assert_eq!(game(&text, border), first);
        assert_eq!(game(&text, border + 1), second);
        assert_eq!(game(&text, usize::MAX), second);
    }

    #[test]
    fn blanks_and_carriage_returns_separate_games_too() {
        let text = "[A \"1\"]\r\n\r\n1. e4 *\r\n \t\r\n  [A \"2\"]\r\n\r\n*";
        let second = text.rfind('[').unwrap();
        assert_eq!(game(text, text.len()), text[second..]);
        assert_eq!(game(text, 3), text[..second]);
    }

    #[test]
    fn text_without_a_game_start_is_one_game() {
        assert_eq!(game("", 5), "");
        assert_eq!(game("1. e4 e5 [x]\n[y]", 14), "1. e4 e5 [x]\n[y]");
    }

    #[test]
    fn movetext_is_told_apart() {
        use Kind::*;
        let (found, open) = parts("12. Nf3!? $14 (12... c5) {good} 1/2-1/2", false);
        let expected = [
            ("12.", MoveNumber),
            ("Nf3!?", Move),
            ("$14", Nag),
            ("(", Structure),
            ("12...", MoveNumber),
            ("c5", Move),
            (")", Structure),
            ("{good}", Comment),
            ("1/2-1/2", Structure),
        ];
        assert_eq!(found, expected.map(|(text, kind)| (text.to_string(), kind)));
        assert!(!open);
    }

    #[test]
    fn a_tag_pair_shows_a_lost_quote() {
        use Kind::*;
        let named = |parts: &[(&str, Kind)]| -> Vec<(String, Kind)> {
            parts.iter().map(|(text, kind)| (text.to_string(), *kind)).collect()
        };
        assert_eq!(
            parts(r#"[White "O\"Kelly"] x"#, false).0,
            named(&[
                ("[", Structure),
                ("White", TagName),
                (r#""O\"Kelly""#, TagValue),
                ("]", Structure),
                ("x", Move),
            ])
        );
        assert_eq!(
            parts(r#"[White "Tal]"#, false).0,
            named(&[("[", Structure), ("White", TagName), ("\"Tal]", TagValue)])
        );
        assert_eq!(parts("[A \"x\\", false).0.last().unwrap().0, "\"x\\");
    }

    #[test]
    fn comments_cross_lines() {
        assert_eq!(parts("open {here", false), {
            let parts = vec![("open".into(), Kind::Move), ("{here".into(), Kind::Comment)];
            (parts, true)
        });
        assert_eq!(parts("[no tag] 1.", true).0.len(), 1);
        assert!(parts("", true).1);
        assert_eq!(parts("end} e4", true).0.len(), 2);
        assert_eq!(parts("e4 ; {not open", false).0.len(), 2);
        assert!(!parts("% {escaped", false).1);
        assert_eq!(parts(" %x", false).0, [("%x".to_string(), Kind::Move)]);
    }
}
