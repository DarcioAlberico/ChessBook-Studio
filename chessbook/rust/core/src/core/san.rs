//! Move notation: languages, figurines and formatting.
//!
//! A book in Portuguese prints `Cf3`, a German source arrives as `Sf3`. Both
//! round-trip through English SAN, the notation PGN itself mandates. Only the
//! piece letters differ between languages; squares, captures, checks and
//! castling do not.

use super::nag::split_suffix;
use crate::pystr;

pub const DEFAULT_LANGUAGE: &str = "en";

/// The English keys, in the order every row below follows.
pub const PIECES: [char; 6] = ['K', 'Q', 'R', 'B', 'N', 'P'];

/// A language's letters, in the order of [`PIECES`].
pub type Letters = [&'static str; 6];

pub const PIECE_LETTERS: [(&str, Letters); 15] = [
    ("en", ["K", "Q", "R", "B", "N", "P"]),
    ("pt", ["R", "D", "T", "B", "C", "P"]),
    ("es", ["R", "D", "T", "A", "C", "P"]),
    ("de", ["K", "D", "T", "L", "S", "B"]),
    ("fr", ["R", "D", "T", "F", "C", "P"]),
    ("it", ["R", "D", "T", "A", "C", "P"]),
    ("nl", ["K", "D", "T", "L", "P", ""]),
    ("pl", ["K", "H", "W", "G", "S", "P"]),
    ("ru", ["Кр", "Ф", "Л", "С", "К", "П"]),
    ("cs", ["K", "D", "V", "S", "J", "P"]),
    ("da", ["K", "D", "T", "L", "S", "B"]),
    ("sv", ["K", "D", "T", "L", "S", "B"]),
    ("hu", ["K", "V", "B", "F", "H", "G"]),
    ("ro", ["R", "D", "T", "N", "C", "P"]),
    ("fi", ["K", "D", "T", "L", "R", "P"]),
];

/// White glyphs are the convention in print, for both sides' moves.
pub const FIGURINES: Letters = ["♔", "♕", "♖", "♗", "♘", "♙"];

const PAWN: usize = 5;

/// A language's letters, or the English ones when it is unknown.
pub fn letters_for(language: &str) -> &'static Letters {
    PIECE_LETTERS
        .iter()
        .find(|(code, _)| *code == language)
        .map_or(&PIECE_LETTERS[0].1, |(_, letters)| letters)
}

/// The letter, or the figurine, for an English piece key.
pub fn letter(piece: char, language: &str, figurine: bool) -> &'static str {
    let set = if figurine { &FIGURINES } else { letters_for(language) };
    PIECES.iter().position(|&key| key == piece).map_or("", |index| set[index])
}

/// The single letters a language writes pieces with, each with its piece.
///
/// For a figurine font addressed by the letters the book prints. Russian's
/// two-letter king and Dutch's missing pawn cannot be addressed, so those
/// pieces simply stay letters.
pub fn figurine_letters(language: &str) -> Vec<(&'static str, char)> {
    let mut letters: Vec<(&str, char)> = Vec::new();
    for (letter, piece) in letters_for(language).iter().zip(PIECES) {
        if pystr::len(letter) == 1 && letters.iter().all(|(seen, _)| seen != letter) {
            letters.push((letter, piece));
        }
    }
    letters
}

const NULL_MOVES: [&str; 4] = ["--", "Z0", "@@@@", "0000"];

fn castling_prefix(body: &str) -> Option<&str> {
    ["O-O-O", "O-O", "0-0-0", "0-0"].into_iter().find(|castle| body.starts_with(castle))
}

/// Cyrillic letters that look like the Latin ones used for files and captures.
/// Russian sources and OCR mix them freely.
fn latin_lookalike(c: char) -> char {
    match c {
        'а' => 'a',
        'е' => 'e',
        'с' => 'c',
        'х' => 'x',
        'у' => 'y',
        other => other,
    }
}

/// A SAN move broken into the parts a typesetter cares about.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SanToken {
    /// The English letter; `None` for a pawn move or castling.
    pub piece: Option<char>,
    pub body: String,
    pub check: String,
    pub nags: Vec<i64>,
    pub castling: String,
    pub promotion: Option<char>,
    pub is_null: bool,
}

impl SanToken {
    pub fn is_castling(&self) -> bool {
        !self.castling.is_empty()
    }

    pub fn render(&self, language: &str, figurine: bool) -> String {
        if self.is_null {
            return self.body.clone();
        }
        if self.is_castling() {
            return format!("{}{}", self.castling, self.check);
        }
        let head = self.piece.map_or("", |piece| letter(piece, language, figurine));
        let mut text = format!("{head}{}", self.body);
        if let Some(piece) = self.promotion {
            text.push('=');
            text.push_str(letter(piece, language, figurine));
        }
        text.push_str(&self.check);
        text
    }
}

/// Breaks a SAN token written in `language` into its parts.
pub fn parse_san(san: &str, language: &str) -> SanToken {
    let (body, nags) = split_suffix(pystr::strip(san));
    if NULL_MOVES.contains(&body) {
        return SanToken { body: body.into(), nags, is_null: true, ..SanToken::default() };
    }

    let bare = body.trim_end_matches(['+', '#']);
    let check = body[bare.len()..].to_string();
    if let Some(castle) = castling_prefix(bare) {
        return SanToken { check, nags, castling: castle.replace('0', "O"), ..SanToken::default() };
    }

    let mut body = bare;
    let piece = match_piece_letter(body, language);
    if let Some(index) = piece {
        let prefix = letters_for(language)[index];
        body = match body.strip_prefix(prefix) {
            Some(rest) => rest,
            None => body.strip_prefix(FIGURINES[index]).unwrap_or(body),
        };
    }
    let (body, promotion) = split_promotion(body, language);
    SanToken {
        piece: piece.map(|index| PIECES[index]),
        body: body.chars().map(latin_lookalike).collect(),
        check,
        nags,
        promotion: promotion.map(|index| PIECES[index]),
        ..SanToken::default()
    }
}

/// How to write a token out.
#[derive(Clone, Copy)]
pub struct Target<'a> {
    pub language: &'a str,
    pub figurine: bool,
    /// House style for castling: `O-O`, or `0-0` with the digit zero.
    pub castling: &'a str,
}

impl<'a> Target<'a> {
    pub fn language(language: &'a str) -> Target<'a> {
        Target { language, figurine: false, castling: "O-O" }
    }
}

/// Rewrites one SAN token. Trailing `!` and `?` marks are carried over.
pub fn translate_san(san: &str, source: &str, target: Target) -> String {
    let token = parse_san(san, source);
    let mut rendered = token.render(target.language, target.figurine);
    if token.is_castling() && target.castling.starts_with('0') {
        rendered = rendered.replace('O', "0");
    }
    let text = pystr::strip(san);
    rendered + &text[split_suffix(text).0.len()..]
}

pub fn to_english(san: &str, source: &str) -> String {
    translate_san(san, source, Target::language(DEFAULT_LANGUAGE))
}

pub fn to_figurine(san: &str, source: &str) -> String {
    translate_san(san, source, Target { figurine: true, ..Target::language(source) })
}

/// Guesses the language of a run of tokens; English on a tie, because that is
/// what PGN specifies, and when there is no piece move to judge by.
pub fn detect_language<S: AsRef<str>>(tokens: &[S]) -> &'static str {
    let mut seen: Vec<String> = Vec::new();
    for raw in tokens {
        let (body, _) = split_suffix(pystr::strip(raw.as_ref()));
        if body.is_empty() || NULL_MOVES.contains(&body) || castling_prefix(body).is_some() {
            continue;
        }
        let head = leading_letters(body);
        if !head.is_empty() && !seen.contains(&head) {
            seen.push(head);
        }
    }
    let mut best = (DEFAULT_LANGUAGE, 0);
    for (code, letters) in &PIECE_LETTERS {
        let score = seen.iter().filter(|head| letters[..PAWN].contains(&head.as_str())).count();
        if score > best.1 {
            best = (code, score);
        }
    }
    best.0
}

/// Piece letters, longest first, so Russian `Кр` is not read as `К`. No pawns.
fn candidates(language: &str) -> Vec<(usize, &'static str)> {
    let mut letters: Vec<_> = letters_for(language)[..PAWN].iter().copied().enumerate().collect();
    letters.sort_by_key(|(_, letter)| std::cmp::Reverse(pystr::len(letter)));
    letters.extend(FIGURINES[..PAWN].iter().copied().enumerate());
    letters
}

fn match_piece_letter(body: &str, language: &str) -> Option<usize> {
    candidates(language)
        .into_iter()
        .find(|(_, letter)| body.starts_with(letter))
        .map(|(index, _)| index)
}

/// Peels `e8=Q`, `e8/Q` or `e8Q`. A digit must come before the promotion,
/// which keeps `Nbd7` from being mistaken for one.
fn split_promotion<'a>(body: &'a str, language: &str) -> (&'a str, Option<usize>) {
    let candidates = candidates(language);
    for separator in ["=", "/", ""] {
        for (index, letter) in &candidates {
            let head = body
                .strip_suffix(letter)
                .and_then(|head| head.strip_suffix(separator))
                .filter(|head| head.chars().next_back().is_some_and(pystr::is_digit));
            if let Some(head) = head {
                return (head, Some(*index));
            }
        }
    }
    (body, None)
}

/// `N` from `Nf3`, `Кр` from `Кре2`, nothing from `exd5`.
fn leading_letters(body: &str) -> String {
    body.chars()
        .take_while(|&c| {
            pystr::is_alpha(c)
                && !matches!(c, 'x' | 'х')
                && (c.is_uppercase() || !('a'..='h').contains(&c))
        })
        .collect()
}
