//! The words of a chapter, for their spelling to be checked: where each one is
//! and in what language.

use std::ops::Range;

use crate::links::splice;
use crate::markup::{Kind, attribute, parts};

/// Of a letter that only says where a word may be cut.
const SOFT_HYPHEN: char = '\u{AD}';

/// A word longer than this is none.
const LONGEST: usize = 90;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Spelled<'a> {
    pub range: Range<usize>,
    /// The one the chapter says, or the one of the book.
    pub language: &'a str,
}

/// The words between the tags. `joints` gives what a language has inside words
/// besides letters. Digits are letters too when `has_digits`.
pub fn words<'a>(
    text: &'a str,
    language: &'a str,
    has_digits: bool,
    joints: impl Fn(&str) -> &'a str,
) -> Vec<Spelled<'a>> {
    let mut words = Vec::new();
    // The open elements, with the language of what is in each.
    let mut open: Vec<(&str, &str)> = Vec::new();
    // The element whose content is no text, while inside it.
    let mut raw = "";
    for part in parts(text) {
        if !raw.is_empty() && !(part.kind == Kind::Close && part.name == raw) {
            continue;
        }
        raw = "";
        let present = open.last().map_or(language, |(_, language)| language);
        match part.kind {
            Kind::Open => {
                let tag = &text[part.range];
                let said = attribute(tag, "xml:lang").or_else(|| attribute(tag, "lang"));
                open.push((part.name, said.unwrap_or(present)));
                if matches!(part.name, "script" | "style") {
                    raw = part.name;
                }
            }
            Kind::Close => {
                if let Some(found) = open.iter().rposition(|(name, _)| *name == part.name) {
                    open.truncate(found);
                }
            }
            Kind::Text => {
                let start = part.range.start;
                let found = in_text(&text[part.range], has_digits, joints(present)).into_iter();
                words.extend(found.map(|word| Spelled {
                    range: start + word.start..start + word.end,
                    language: present,
                }));
            }
            _ => {}
        }
    }
    words
}

fn in_text(text: &str, has_digits: bool, joints: &str) -> Vec<Range<usize>> {
    let is_letter = |letter: char| letter.is_alphabetic() || has_digits && letter.is_numeric();
    let mut words = Vec::new();
    let mut start = 0;
    let mut previous = ' ';
    let mut letters = text.char_indices().peekable();
    let mut take = |start: usize, end: usize| {
        // Of an entity only what is around it is text.
        let is_entity = text[..start].ends_with(['&', '#'])
            && text[end..].starts_with(|letter: char| ";0123456789".contains(letter));
        if start < end && !is_entity && text[start..end].chars().count() <= LONGEST {
            words.push(start..end);
        }
    };
    while let Some((at, letter)) = letters.next() {
        let next = letters.peek().map_or(' ', |(_, next)| *next);
        let joins = "-'\u{2012}\u{2019}".contains(letter)
            || letter == SOFT_HYPHEN
            || joints.contains(letter);
        // A dot may end a word: "etc.".
        let is_inside =
            is_letter(letter) || joins && (letter == '.' || is_letter(previous) && is_letter(next));
        if !is_inside {
            take(start, at);
            start = at + letter.len_utf8();
        }
        previous = letter;
    }
    take(start, text.len());
    words
}

/// The text with `new` in place of each of the words that `is_it` says, or
/// `None` when it says none.
pub fn respell<'a>(
    text: &'a str,
    words: &[Spelled<'a>],
    new: &str,
    is_it: impl Fn(&str, &str) -> bool,
) -> Option<String> {
    let wanted = words.iter().filter(|word| is_it(&text[word.range.clone()], word.language));
    let changes: Vec<_> = wanted.map(|word| (word.range.clone(), new.to_string())).collect();
    (!changes.is_empty()).then(|| splice(text, changes))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found<'a>(text: &'a str, joints: &'a str) -> Vec<&'a str> {
        let words = words(text, "pt", false, |_| joints);
        words.into_iter().map(|word| &text[word.range]).collect()
    }

    #[test]
    fn a_word_is_told_from_what_is_around_it() {
        for (text, expected) in [
            (
                "O 'peão' d'água, guarda-chuva -x- 1.e4",
                &["O", "peão", "d'água", "guarda-chuva", "x", "e"][..],
            ),
            ("a<b>b</b>c<!-- d --><br/>e", &["a", "b", "c", "e"]),
            ("a&nbsp;b &#233; c &amp d", &["a", "b", "c", "amp", "d"]),
            ("<style>p{}</style><script>var a;</script>x", &["x"]),
            ("ca\u{AD}sa don\u{2019}t", &["ca\u{AD}sa", "don\u{2019}t"]),
            ("<p title='não'", &[]),
        ] {
            assert_eq!(found(text, ""), expected, "{text}");
        }
        assert_eq!(found("etc. a.b", "."), ["etc.", "a.b"]);
        assert_eq!(found(&format!("a {}", "x".repeat(91)), ""), ["a"]);
        let text = "o 2o lance: 1.e4 &#233; &nbsp;d5";
        let words = words(text, "pt", true, |_| "").into_iter();
        let words: Vec<_> = words.map(|word| &text[word.range]).collect();
        assert_eq!(words, ["o", "2o", "lance", "1", "e4", "d5"]);
    }

    #[test]
    fn each_word_has_the_language_of_its_element() {
        let text = "um<p lang='en'>two<i xml:lang='fr'>trois</i><br/>four</p>cinco";
        let words = words(text, "pt", false, |_| "");
        let languages: Vec<_> = words.iter().map(|word| word.language).collect();
        assert_eq!(languages, ["pt", "en", "fr", "en", "pt"]);
        let new = respell(text, &words, "x", |_, language| language == "en").unwrap();
        assert_eq!(new, "um<p lang='en'>x<i xml:lang='fr'>trois</i><br/>x</p>cinco");
        assert_eq!(respell(text, &words, "x", |word, _| word == "nada"), None);
    }
}
