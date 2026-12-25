//! Side to move, read out of the words printed beside a diagram.
//!
//! A picture holds the pieces and nothing else (chessbook/SPEC.md section 6.3),
//! but books say whose move it is, so the caption is the primary source here
//! and not a fallback. A caption that does not say gives nothing: presenting
//! White as though it had been found in the book is the failure to avoid.

use std::sync::LazyLock;

use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::canonical_combining_class;

use crate::board::Color;
use crate::pystr;

/// Side to move, and the words that said so.
#[derive(Clone, Debug, PartialEq)]
pub struct CaptionReading {
    pub side: Color,
    pub evidence: String,
}

const WHITE: &[&str] = &[
    "white",
    "brancas",
    "branco",
    "blancas",
    "blanc",
    "blancs",
    "les blancs",
    "weiss",
    "weiß",
    "wit",
    "bianco",
    "il bianco",
    "biały",
    "bialy",
    "vit",
    "hvid",
    "valkea",
    "белые",
];

const BLACK: &[&str] = &[
    "black",
    "pretas",
    "preto",
    "negras",
    "negro",
    "noir",
    "noirs",
    "les noirs",
    "schwarz",
    "zwart",
    "nero",
    "il nero",
    "czarny",
    "svart",
    "sort",
    "musta",
    "чёрные",
    "черные",
];

/// Verbs of moving, never of winning: "White wins" names who won the game,
/// which is often not who is to move. Arrows, filled squares and bare results
/// are not read either, as only the book's own key says what they mean.
const TO_MOVE: &[&str] = &[
    "to move",
    "to play",
    "on move",
    "moves",
    "plays",
    "jogam",
    "joga",
    "a jogar",
    "no lance",
    "juegan",
    "juega",
    "mueven",
    "mueve",
    "al juego",
    "au trait",
    "joue",
    "jouent",
    "am zug",
    "zieht",
    "ziehen",
    "aan zet",
    "muove",
    "al tratto",
    "na posunie",
    "vid draget",
    "trekket",
    "siirtää",
    "ход",
];

/// Finds who is to move, or nothing if the caption does not say. The earliest
/// statement counts.
pub fn side_to_move(caption: &str) -> Option<CaptionReading> {
    static WORDS: LazyLock<[Vec<String>; 3]> = LazyLock::new(|| {
        [WHITE, BLACK, TO_MOVE].map(|words| words.iter().map(|w| flatten(w)).collect())
    });
    let text = flatten(caption);
    let [white, black, to_move] = &*WORDS;
    let mut best: Option<(usize, CaptionReading)> = None;
    for (side, names) in [(Color::White, white), (Color::Black, black)] {
        for (who, what) in names.iter().flat_map(|who| to_move.iter().map(move |what| (who, what)))
        {
            if let Some((place, evidence)) = find_phrase(&text, who, what)
                && best.as_ref().is_none_or(|(earliest, _)| place < *earliest)
            {
                best = Some((place, CaptionReading { side, evidence: evidence.into() }));
            }
        }
    }
    best.map(|(_, reading)| reading)
}

fn is_word(c: char) -> bool {
    c == '_' || pystr::is_alnum(c)
}

/// Lower case without accents, everything between words made a single space.
/// Many books, and many typists, leave the accents out.
fn flatten(caption: &str) -> String {
    let mut out = String::with_capacity(caption.len());
    let decomposed = caption.to_lowercase();
    for c in decomposed.nfkd().filter(|&c| canonical_combining_class(c) == 0) {
        if is_word(c) || ('\u{400}'..='\u{4ff}').contains(&c) {
            out.push(c);
        } else if !out.ends_with(' ') {
            out.push(' ');
        }
    }
    pystr::strip(&out).to_string()
}

/// Finds "<who> ... <what>" with at most three words in between: "White to
/// move" and "White is to move" are the same statement, but further apart the
/// two halves are probably about different things.
fn find_phrase<'a>(text: &'a str, who: &str, what: &str) -> Option<(usize, &'a str)> {
    let ends_word = |rest: &str| !rest.starts_with(is_word);
    text.match_indices(who).find_map(|(start, _)| {
        let mut end = start + who.len();
        if text[..start].ends_with(is_word) || !ends_word(&text[end..]) {
            return None;
        }
        for _ in 0..=3 {
            let rest = text[end..].strip_prefix(' ')?;
            if let Some(after) = rest.strip_prefix(what)
                && ends_word(after)
            {
                return Some((start, &text[start..text.len() - after.len()]));
            }
            let word = rest.find(|c| !is_word(c)).unwrap_or(rest.len());
            if word == 0 {
                return None;
            }
            end += 1 + word;
        }
        None
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_side_to_move_is_read_in_many_languages() {
        for (caption, side, evidence) in [
            ("Diagram 14. White to play and win", Color::White, "white to play"),
            ("Les noirs jouent et gagnent", Color::Black, "les noirs jouent"),
            ("Weiß, am Zug", Color::White, "weiß am zug"),
            ("Ход: чёрные ... ход!", Color::Black, "черные ход"),
            (
                "Black, who is lost, to move; White to move",
                Color::Black,
                "black who is lost to move",
            ),
        ] {
            let reading = side_to_move(caption).unwrap_or_else(|| panic!("{caption}"));
            assert_eq!((reading.side, reading.evidence.as_str()), (side, evidence));
        }
    }

    #[test]
    fn a_silent_caption_gives_nothing() {
        for caption in
            ["", "Position after 24...Rxf2", "1-0", "White wins the game after a long endgame"]
        {
            assert_eq!(side_to_move(caption), None, "{caption}");
        }
    }
}
