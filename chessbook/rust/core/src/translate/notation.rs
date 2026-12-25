//! Chess notation in prose, as a book in a given language prints it.

use std::cmp::Reverse;
use std::ops::Range;
use std::sync::{LazyLock, OnceLock};

use regex::Regex;

use super::sentinel;
use crate::core::san::{self, FIGURINES, PIECE_LETTERS, PIECES, Target};
use crate::pystr;
use crate::regexes::{Lookaround, compile, replace};

/// `pt` for `pt-BR`.
fn main_language(code: &str) -> String {
    code.split('-').next().unwrap_or_default().to_lowercase()
}

/// The pattern itself, in the syntax Python's `re` and this crate share.
///
/// A Russian book's `Кf3` and `Крg1` are recognised as well as `Nf3`, and the
/// figurines everywhere. So are move numbers, castling, NAGs and `[%...]`
/// commands. Word boundaries know every script, so a Cyrillic word ending in
/// `К` does not start a move.
pub fn chess_token_source(language: &str) -> String {
    let mut letters: Vec<&str> = Vec::new();
    // An unknown language gives the English letters, which are there anyway.
    let books = [san::letters_for("en"), san::letters_for(&main_language(language))];
    let named = books.iter().flat_map(|book| &book[..PIECES.len() - 1]);
    for letter in named.chain(&FIGURINES) {
        if !letter.is_empty() && !letters.contains(letter) {
            letters.push(letter);
        }
    }
    letters.sort_by_key(|letter| Reverse(pystr::len(letter)));
    let pieces = letters.join("|");
    let suffix = format!("(?:=?(?:{pieces}))?[+#]*[!?]*");
    // A move number may be glued to the move ("12.Nf3", "14...Фxh7"), so it
    // alone does without the boundary at its end.
    [
        r"(?<!\w)(?:\d+\.(?:\.\.)?|(?:",
        r"\[%[^\]]*\]|\$[0-9]+",
        r"|(?:O|0)-(?:O|0)(?:-(?:O|0))?[+#]*[!?]*",
        &format!("|(?:{pieces})[a-h]?[1-8]?[x×:]?[a-h][1-8]{suffix}"),
        &format!("|[a-h][x×:][a-h][1-8]{suffix}"),
        &format!("|[a-h][1-8]{suffix}"),
        "|[a-h][1-8][a-h][1-8]",
        r")(?!\w))",
    ]
    .concat()
}

/// Finds the notation of one language, English included, in prose.
pub struct ChessTokens(Lookaround);

impl ChessTokens {
    /// Byte ranges of the tokens of `text`, in order.
    pub fn find_iter<'t>(&'t self, text: &'t str) -> impl Iterator<Item = Range<usize>> + 't {
        self.0.find_iter(text)
    }

    pub fn replace(&self, text: &str, with: impl FnMut(&str) -> String) -> String {
        replace(text, self.find_iter(text), with)
    }
}

/// The matcher for the notation a `language` book prints; compiled once.
pub fn chess_token_pattern(language: &str) -> &'static ChessTokens {
    static PATTERNS: [OnceLock<ChessTokens>; PIECE_LETTERS.len()] =
        [const { OnceLock::new() }; PIECE_LETTERS.len()];
    let language = main_language(language);
    let index = PIECE_LETTERS.iter().position(|(code, _)| *code == language).unwrap_or(0);
    PATTERNS[index].get_or_init(|| ChessTokens(Lookaround::compile(&chess_token_source(&language))))
}

/// Rewrites the piece letters of one token from one language into another.
///
/// Only the letters change: evaluation marks stay, `0-0` keeps its zeros, and
/// a token that is not understood comes back untouched. So does one whose
/// letters do not belong to `source`: in a Russian book an `Nf3` is most
/// likely a letter drawn by a chess font, and must keep its glyph.
pub fn convert_notation(token: &str, source: &str, target: &str) -> String {
    static MOVE_NUMBER: LazyLock<Regex> = LazyLock::new(|| compile(r"^\d+\.(?:\.\.)?\n?$"));

    let unchanged = || token.to_string();
    let core = token.trim_end_matches(['!', '?']);
    let is_castling = core.replace('0', "O").starts_with("O-O");
    let known = PIECE_LETTERS.iter().find(|(code, _)| *code == source);
    let (Some(first), Some((_, letters))) = (core.chars().next(), known) else {
        return unchanged();
    };
    if source == target
        || token.starts_with("[%")
        || token.starts_with('$')
        || is_castling
        || MOVE_NUMBER.is_match(token)
        || !core.chars().any(|c| pystr::is_alpha(c) && !matches!(c, 'a'..='h' | 'x'))
    {
        return unchanged();
    }
    let names_a_piece = || letters[..PIECES.len() - 1].iter().any(|name| core.starts_with(name));
    if !matches!(first, 'a'..='h') && !names_a_piece() {
        return unchanged();
    }
    let converted = san::translate_san(core, source, Target::language(target));
    if converted.is_empty() || converted == core {
        return unchanged();
    }
    converted + &token[core.len()..]
}

/// Whether anything is left to translate once the sentinels are taken out:
/// two letters in a row.
pub fn has_prose(protected: &str) -> bool {
    let is_letter = |c: &char| pystr::is_alnum(*c) && !pystr::is_decimal(*c);
    let text = sentinel::rewrite(protected, |_| " ".into());
    text.chars().zip(text.chars().skip(1)).any(|(a, b)| is_letter(&a) && is_letter(&b))
}

/// The letters of a language whose script tells it from a Latin one at a
/// glance, as inclusive ranges.
fn script(language: &str) -> Option<&'static [(char, char)]> {
    Some(match language {
        "ru" | "uk" | "be" | "bg" | "sr" | "mk" | "kk" | "ky" | "mn" => &[('\u{400}', '\u{4ff}')],
        "el" => &[('\u{370}', '\u{3ff}')],
        "he" => &[('\u{590}', '\u{5ff}')],
        "ar" | "fa" | "ur" => &[('\u{600}', '\u{6ff}')],
        "zh" | "ja" => &[('\u{3040}', '\u{30ff}'), ('\u{4e00}', '\u{9fff}')],
        "ko" => &[('\u{ac00}', '\u{d7af}')],
        _ => return None,
    })
}

/// Whether `text` has letters of the script `source` is written in.
///
/// A book "in Russian" that is half translated already carries Portuguese
/// paragraphs; sending those to the service as Russian would ruin them. Always
/// true for a Latin-script source, where nothing cheap tells one language from
/// another; the service is trusted there.
pub fn in_source_script(text: &str, source: &str) -> bool {
    script(&main_language(source)).is_none_or(|ranges| {
        text.chars().any(|c| ranges.iter().any(|&(low, high)| low <= c && c <= high))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tokens<'t>(text: &'t str, language: &str) -> Vec<&'t str> {
        chess_token_pattern(language).find_iter(text).map(|found| &text[found]).collect()
    }

    #[test]
    fn a_book_is_read_in_its_own_letters_and_in_english() {
        assert_eq!(
            tokens("После 14...Фxh7+ Крg1 и 0-0-0! слово Кf3.", "ru"),
            ["14...", "Фxh7+", "Крg1", "0-0-0!", "Кf3"]
        );
        assert_eq!(tokens("e8=Q# ♘f3 $14 [%eval 0.3] Sf3", "xx").len(), 4);
        assert_eq!(tokens("Cf3", "pt-BR"), ["Cf3"]);
    }

    #[test]
    fn only_piece_letters_are_converted() {
        for (token, expected) in
            [("Nf3!?", "Cf3!?"), ("e8=Q#", "e8=D#"), ("0-0", "0-0"), ("12.", "12."), ("!?", "!?")]
        {
            assert_eq!(convert_notation(token, "en", "pt"), expected);
        }
        assert_eq!(convert_notation("Nf3", "ru", "pt"), "Nf3");
        assert_eq!(convert_notation("Крg1", "ru", "pt"), "Rg1");
    }

    #[test]
    fn prose_is_two_letters_in_a_row() {
        assert!(has_prose("⟦0⟧ wins ⟦1⟧") && has_prose("слово"));
        assert!(!has_prose("⟦0⟧ 1-0 (D) ± a b") && !has_prose(""));
    }

    #[test]
    fn a_script_is_told_at_a_glance() {
        assert!(in_source_script("Привет", "ru-RU") && in_source_script("Olá", "en"));
        assert!(!in_source_script("Olá", "ru"));
    }
}
