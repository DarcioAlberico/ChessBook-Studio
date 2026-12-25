//! Finding literal words the way Python's `re` finds them.
//!
//! Matching happens character by character on the original text, never on a
//! lower-cased copy: lower-casing does not preserve length in Unicode, and an
//! index taken from the copy lands in the wrong place on the real text.

use std::ops::Range;

use crate::pystr;

pub fn is_word_char(c: char) -> bool {
    c == '_' || pystr::is_alnum(c)
}

/// One character standing for all that `re.IGNORECASE` takes as the same.
fn fold(c: char) -> char {
    if c.is_ascii() {
        return c.to_ascii_lowercase();
    }
    match c.to_lowercase().next().unwrap_or(c) {
        'ı' => 'i',
        'ſ' => 's',
        'µ' => 'μ',
        '\u{345}' | '\u{1fbe}' => 'ι',
        '\u{1fd3}' => '\u{390}',
        '\u{1fe3}' => '\u{3b0}',
        'ϐ' => 'β',
        'ϵ' => 'ε',
        'ϑ' => 'θ',
        'ϰ' => 'κ',
        'ϖ' => 'π',
        'ϱ' => 'ρ',
        'ς' => 'σ',
        'ϕ' => 'φ',
        '\u{1c80}' => 'в',
        '\u{1c81}' => 'д',
        '\u{1c82}' => 'о',
        '\u{1c83}' => 'с',
        '\u{1c84}' | '\u{1c85}' => 'т',
        '\u{1c86}' => 'ъ',
        '\u{1c87}' => 'ѣ',
        '\u{1c88}' => '\u{a64b}',
        '\u{1e9b}' => '\u{1e61}',
        '\u{fb06}' => '\u{fb05}',
        other => other,
    }
}

/// A text ready to be searched many times.
pub struct Haystack {
    pub chars: Vec<char>,
    folded: Vec<char>,
}

impl Haystack {
    pub fn new(text: &str) -> Haystack {
        let chars: Vec<char> = text.chars().collect();
        Haystack { folded: chars.iter().copied().map(fold).collect(), chars }
    }

    /// Whether a word character stands at `at`; nothing does past the end.
    fn is_word(&self, at: usize, range: &Range<usize>) -> bool {
        range.contains(&at) && is_word_char(self.chars[at])
    }

    /// Disjoint, ordered spans in `range` where `needle` is a whole word.
    ///
    /// The ends of the range count as the ends of the text.
    pub fn find_words(&self, needle: &Needle, range: Range<usize>) -> Vec<Range<usize>> {
        let mut spans = Vec::new();
        let mut at = range.start;
        while let Some(found) = self.find(needle, at..range.end) {
            let inside = needle.starts_word && found > 0 && self.is_word(found - 1, &range)
                || needle.ends_word && self.is_word(found + needle.chars.len(), &range);
            if inside {
                at = found + 1;
            } else {
                at = found + needle.chars.len();
                spans.push(found..at);
            }
        }
        spans
    }

    fn find(&self, needle: &Needle, range: Range<usize>) -> Option<usize> {
        let text = if needle.ignore_case { &self.folded } else { &self.chars };
        let first = needle.chars.first()?;
        let last_start = range.end.checked_sub(needle.chars.len())?;
        (range.start..=last_start)
            .find(|&at| text[at] == *first && text[at..].starts_with(&needle.chars))
    }

    /// Whether `word` occurs from a word boundary on; its own end is up to
    /// `ends_well`, which is told where the word stops.
    fn has_word_start(&self, word: &Needle, ends_well: impl Fn(usize) -> bool) -> bool {
        let whole = 0..self.chars.len();
        let mut at = 0;
        while let Some(found) = self.find(word, at..whole.end) {
            if (found == 0 || !self.is_word(found - 1, &whole))
                && ends_well(found + word.chars.len())
            {
                return true;
            }
            at = found + 1;
        }
        false
    }

    /// Whether `word` occurs with any suffix.
    pub fn has_stem(&self, word: &Needle) -> bool {
        self.has_word_start(word, |_| true)
    }

    /// Whether `word` occurs, alone or with a plural `s`.
    pub fn has_noun(&self, word: &Needle) -> bool {
        let whole = 0..self.chars.len();
        self.has_word_start(word, |end| {
            !self.is_word(end, &whole) || self.folded[end] == 's' && !self.is_word(end + 1, &whole)
        })
    }
}

/// What is searched for. All in lower case, it matches in any case; a capital
/// makes it match exactly.
pub struct Needle {
    chars: Vec<char>,
    ignore_case: bool,
    starts_word: bool,
    ends_word: bool,
}

impl Needle {
    pub fn new(pattern: &str) -> Needle {
        let ignore_case = pattern == pattern.to_lowercase();
        Needle {
            chars: pattern.chars().map(|c| if ignore_case { fold(c) } else { c }).collect(),
            ignore_case,
            starts_word: pattern.chars().next().is_some_and(is_word_char),
            ends_word: pattern.chars().next_back().is_some_and(is_word_char),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(text: &str, pattern: &str) -> Vec<(usize, usize)> {
        let text = Haystack::new(text);
        let whole = 0..text.chars.len();
        let found = text.find_words(&Needle::new(pattern), whole);
        found.into_iter().map(|span| (span.start, span.end)).collect()
    }

    #[test]
    fn a_word_is_not_found_inside_another() {
        assert_eq!(words("a pin, opinion, PIN!", "pin"), [(2, 5), (16, 19)]);
        assert_eq!(words("Rook and rook", "Rook"), [(0, 4)]);
        assert_eq!(words("(D) and (D)", "(D)"), [(0, 3), (8, 11)]);
        assert_eq!(words("de de de", "de de"), [(0, 5)]);
        assert_eq!(words("İstanbul rook", "rook"), [(9, 13)]);
        assert!(words("", "x").is_empty() && words("x", "").is_empty());
    }

    #[test]
    fn a_noun_takes_a_plural_and_a_stem_anything() {
        let text = Haystack::new("Temporary checks");
        assert!(!text.has_noun(&Needle::new("tempo")) && text.has_stem(&Needle::new("tempo")));
        assert!(text.has_noun(&Needle::new("check")));
    }
}
