//! Comments on their way through a service: protected, cut and batched.
//!
//! The notation inside a comment stays in English on purpose. Every SAN token
//! in the game model is English, and the book's layout is where a target
//! language is applied.

use std::sync::LazyLock;

use super::sentinel::sentinel;
use crate::pystr;
use crate::regexes::{Lookaround, replace};

/// Notation in an English comment: SAN, coordinates, castling, promotions,
/// NAGs, move numbers and `[%...]` commands. Deliberately conservative: an
/// ordinary word is never a token.
static TOKEN: LazyLock<Lookaround> = LazyLock::new(|| {
    Lookaround::compile(concat!(
        r"(?<![A-Za-z0-9])(?:",
        r"\[%[^\s\]]+[^\]]*\]",
        r"|\$[0-9]+",
        r"|(?:O|0)-(?:O|0)(?:-(?:O|0))?[+#=!?]*",
        r"|[KQRBN][a-h]?[1-8]?x?[a-h][1-8](?:=[QRBN])?[+#=!?]*",
        r"|[a-h]x[a-h][1-8](?:=?[QRBN])?[+#=!?]*",
        r"|[a-h][1-8](?:=?[QRBN])?[+#=!?]*",
        r"|[a-h][1-8][a-h][1-8]",
        r"|\d+\.(?:\.\.)?",
        r")(?![A-Za-z0-9])",
    ))
});

/// Between the comments of one batch. No chess comment contains it, and a
/// service leaves it alone but for the spaces.
pub const BATCH_SEPARATOR: &str = " ||| ";

/// Replaces the notation in `text` by sentinels; the second value is the
/// notation, by index.
pub fn protect_chess_text(text: &str) -> (String, Vec<String>) {
    let mut tokens = Vec::new();
    let protected = replace(text, TOKEN.find_iter(text), |token| {
        tokens.push(token.to_string());
        sentinel(tokens.len() - 1)
    });
    (protected, tokens)
}

/// White space of a source file. Non-breaking and thin spaces are not in it:
/// "10 000" and "Mr. Smith" carry them on purpose.
pub fn is_line_space(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\r' | '\n' | '\x0c')
}

/// Runs of white space become one space; the edges keep one if they had any.
pub fn collapse(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut spaced = false;
    for c in text.chars() {
        let space = is_line_space(c);
        if !space {
            out.push(c);
        } else if !spaced {
            out.push(' ');
        }
        spaced = space;
    }
    out
}

/// Cuts `text` at sentence ends so that no piece exceeds `max_chars`.
///
/// A sentence longer than the limit is cut between words; the pieces join
/// with a space, which is what either boundary was. Zero means no cutting.
pub fn split_long_text(text: &str, max_chars: usize) -> Vec<String> {
    if max_chars == 0 || pystr::len(text) <= max_chars {
        return vec![text.to_string()];
    }
    let mut pieces = Vec::new();
    let mut current = String::new();
    let mut length = 0;
    for sentence in sentences(text) {
        let size = pystr::len(sentence);
        if size > max_chars {
            if !current.is_empty() {
                pieces.push(std::mem::take(&mut current));
            }
            cut_sentence(sentence, max_chars, &mut pieces);
        } else if current.is_empty() {
            current.push_str(sentence);
            length = size;
        } else if length + 1 + size <= max_chars {
            current.push(' ');
            current.push_str(sentence);
            length += 1 + size;
        } else {
            pieces.push(std::mem::replace(&mut current, sentence.to_string()));
            length = size;
        }
    }
    if !current.is_empty() {
        pieces.push(current);
    }
    pieces
}

/// The parts of `text` between white space that follows a closing mark.
fn sentences(text: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut rest = text;
    let mut from = 0;
    while let Some(at) = rest[from..].find(['.', '!', '?', ';', ':']).map(|at| from + at + 1) {
        let after = rest[at..].trim_start_matches(is_line_space);
        if after.len() == rest.len() - at {
            from = at;
        } else {
            parts.push(&rest[..at]);
            rest = after;
            from = 0;
        }
    }
    parts.push(rest);
    parts.retain(|part| !part.is_empty());
    parts
}

/// Cuts one over-long sentence between words, else between sentinels.
fn cut_sentence(sentence: &str, max_chars: usize, pieces: &mut Vec<String>) {
    let chars: Vec<char> = sentence.chars().collect();
    let mut rest = &chars[..];
    while rest.len() > max_chars {
        let window = &rest[..=max_chars];
        let last = |wanted: char| window.iter().rposition(|&c| c == wanted).filter(|&at| at > 0);
        let cut = last(' ')
            .or_else(|| last('⟦').filter(|&at| !window[at..max_chars].contains(&'⟧')))
            .unwrap_or(max_chars);
        pieces.push(rest[..cut].iter().collect());
        rest = &rest[cut..];
        let spaces = rest.iter().take_while(|&&c| c == ' ').count();
        rest = &rest[spaces..];
    }
    if !rest.is_empty() {
        pieces.push(rest.iter().collect());
    }
}

/// Groups texts, given by their lengths, so that each joined batch stays
/// within `max_chars`.
///
/// A text longer than the limit travels alone. Zero disables batching.
pub fn batch_groups(sizes: &[usize], max_chars: usize) -> Vec<Vec<usize>> {
    let mut groups: Vec<Vec<usize>> = Vec::new();
    let mut length = None;
    for (index, &size) in sizes.iter().enumerate() {
        let joined = length.map(|length: usize| length + BATCH_SEPARATOR.len() + size);
        match (joined.filter(|&joined| joined <= max_chars), groups.last_mut()) {
            (Some(joined), Some(group)) => {
                group.push(index);
                length = Some(joined);
            }
            _ => {
                groups.push(vec![index]);
                length = (size <= max_chars && max_chars > 0).then_some(size);
            }
        }
    }
    groups
}

/// Splits a batch's answer back; `None` when it does not line up.
///
/// Nothing blank is ever sent, so a blank part means the service moved its
/// text into a neighbour, which is as misaligned as a wrong count.
pub fn split_batch(answer: &str, expected: usize) -> Option<Vec<&str>> {
    if expected == 1 {
        return Some(vec![pystr::strip(answer)]);
    }
    let parts: Vec<&str> = answer.split(BATCH_SEPARATOR.trim()).map(pystr::strip).collect();
    (parts.len() == expected && parts.iter().all(|part| !part.is_empty())).then_some(parts)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notation_is_hidden_and_words_are_not() {
        let (text, tokens) = protect_chess_text("12. Nf3!? then e8Q or a4a5, Bach at 3pm $14");
        assert_eq!(text, "⟦0⟧ ⟦1⟧ then ⟦2⟧ or ⟦3⟧, Bach at 3pm ⟦4⟧");
        assert_eq!(tokens, ["12.", "Nf3!?", "e8Q", "a4a5", "$14"]);
    }

    #[test]
    fn long_text_is_cut_where_it_reads_best() {
        assert_eq!(split_long_text("One. Two. Three", 9), ["One. Two.", "Three"]);
        assert_eq!(split_long_text("alpha beta gamma", 10), ["alpha beta", "gamma"]);
        assert_eq!(split_long_text("ab⟦0⟧⟦1⟧cd", 6), ["ab⟦0⟧", "⟦1⟧cd"]);
        assert_eq!(split_long_text("ab", 1), ["a", "b"]);
    }

    #[test]
    fn batches_fill_up_and_split_back() {
        assert_eq!(batch_groups(&[4, 4, 30, 2, 2], 13), [vec![0, 1], vec![2], vec![3, 4]]);
        assert_eq!(batch_groups(&[0, 0], 0), [[0], [1]]);
        assert_eq!(split_batch("um|||dois |||  três ", 3), Some(vec!["um", "dois", "três"]));
        assert_eq!(split_batch("um ||| ", 2), None);
    }
}
