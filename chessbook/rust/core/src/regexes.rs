//! Regular expressions that mean what they mean to Python's `re`.

use std::ops::Range;

use regex::Regex;

/// Python counts four control characters as white space, and takes a letter or
/// any number, but no combining mark, for a word character.
fn python_classes(pattern: &str) -> String {
    pattern.replace(r"\w", r"[\p{L}\p{N}_]").replace(r"\s", r"[\s\x1c-\x1f]")
}

/// Compiles a pattern of this crate's own; one that is wrong is a bug.
pub fn compile(pattern: &str) -> Regex {
    Regex::new(&python_classes(pattern)).expect("a valid pattern")
}

/// A pattern that looks around the match.
pub struct Lookaround(fancy_regex::Regex);

impl Lookaround {
    pub fn compile(pattern: &str) -> Lookaround {
        // The limit counts steps over the whole text, not per match, and would
        // cut a long chapter short. None of the patterns here backtracks far.
        let regex = fancy_regex::RegexBuilder::new(&python_classes(pattern))
            .backtrack_limit(usize::MAX)
            .build();
        Lookaround(regex.expect("a valid pattern"))
    }

    pub fn find_iter<'t>(&'t self, text: &'t str) -> impl Iterator<Item = Range<usize>> + 't {
        self.0.find_iter(text).map_while(Result::ok).map(|found| found.range())
    }
}

/// `re.sub` over matches already found.
pub fn replace(
    text: &str,
    matches: impl Iterator<Item = Range<usize>>,
    mut with: impl FnMut(&str) -> String,
) -> String {
    let mut out = String::with_capacity(text.len());
    let mut done = 0;
    for found in matches {
        out.push_str(&text[done..found.start]);
        out.push_str(&with(&text[found.clone()]));
        done = found.end;
    }
    out + &text[done..]
}
