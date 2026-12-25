//! The book's notation, inside the annotator's prose.
//!
//! Comments are written in English SAN, like the rest of a PGN. A Portuguese
//! book prints `Cf3` in its movetext, so it has to print `Cf3` in the sentence
//! about that move too.

use crate::core::pgn::comment_paragraphs;
use crate::core::san::{letters_for, parse_san};
use crate::render::xmltext::xml_escape;
use crate::translate::notation::{ChessTokens, chess_token_pattern};

const MARKS: [char; 2] = ['!', '?'];

/// How to turn the paragraphs of one comment into markup.
pub struct Prose {
    /// The moves to rewrite; nothing when the comment is only to be escaped.
    moves: Option<&'static ChessTokens>,
}

impl Prose {
    /// A comment already written in the book's language is left alone: `R` is a
    /// rook in English and a king in Portuguese, so converting it again would
    /// turn a king move into a rook move.
    pub fn new(comment: &str, language: &str, figurine: bool) -> Prose {
        let is_plain = (language == "en" && !figurine) || is_written_in(comment, language);
        Prose { moves: (!is_plain).then(|| chess_token_pattern("en")) }
    }

    /// `show` takes one English move and returns it as the movetext prints it.
    pub fn render(&self, text: &str, show: impl Fn(&str) -> String) -> String {
        let mut out = String::new();
        let mut done = 0;
        for found in self.moves.into_iter().flat_map(|moves| moves.find_iter(text)) {
            let token = text[found.clone()].trim_end_matches(MARKS);
            let parsed = parse_san(token, "en");
            if parsed.piece.is_none() && parsed.promotion.is_none() {
                continue;
            }
            out += &xml_escape(&text[done..found.start]);
            out += &show(token);
            done = found.start + token.len();
        }
        out + &xml_escape(&text[done..])
    }

    /// One `<p class="cb-comment">` for each paragraph of the comment. Printing
    /// it all in one would fold a preface back into a single block.
    pub fn blocks(&self, comment: &str, show: impl Fn(&str) -> String) -> String {
        comment_paragraphs(comment)
            .into_iter()
            .map(|part| format!(r#"<p class="cb-comment">{}</p>"#, self.render(part, &show)))
            .collect::<Vec<_>>()
            .join("\n")
    }
}

/// Whether a move in the comment uses a letter English does not have.
fn is_written_in(comment: &str, language: &str) -> bool {
    // The pawn's letter comes last, and moves are not written with it.
    let [officers @ .., _] = letters_for(language);
    let foreign: Vec<&str> = officers
        .iter()
        .copied()
        .filter(|letter| !letter.is_empty() && !letters_for("en").contains(letter))
        .collect();
    if foreign.is_empty() {
        return false;
    }
    chess_token_pattern(language).find_iter(comment).any(|found| {
        let token = &comment[found];
        let bare = token.trim_end_matches(['+', '#', '!', '?']);
        foreign.iter().any(|letter| token.starts_with(letter) || bare.ends_with(letter))
    })
}
