//! What to look for in a text, and what to put in its place, as in Sigil.

use std::ops::Range;

use fancy_regex::{Captures, Regex, RegexBuilder, escape};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Mode {
    /// The words as they are, in capitals or not.
    #[default]
    Normal,
    CaseSensitive,
    Regex,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Query {
    pub text: String,
    pub mode: Mode,
    /// Whether a dot of the expression stands for a line end too.
    pub dot_all: bool,
    /// Whether the expression takes as little as it can.
    pub minimal: bool,
    /// Whether nothing is found that begins inside a tag.
    pub text_only: bool,
}

pub struct Finder {
    regex: Regex,
    text_only: bool,
}

/// A text with everything found in it replaced.
#[derive(Debug, PartialEq)]
pub struct Replaced {
    /// From the first thing found to the last, and what is there now.
    pub range: Range<usize>,
    pub new: String,
    pub count: usize,
    /// Where the place asked for went.
    pub place: usize,
}

impl Query {
    /// The query for a stretch of a text, whatever its signs mean.
    pub fn quote(&self, text: &str) -> String {
        if self.mode != Mode::Regex {
            return text.to_string();
        }
        let (mut quoted, mut blank) = (String::new(), String::new());
        for letter in text.chars().map(Some).chain([None]) {
            match letter {
                Some(letter) if letter.is_whitespace() => blank.push(letter),
                _ => {
                    // Where a line breaks is seldom what the user is after.
                    let single = matches!(blank.as_str(), "" | " ");
                    quoted += if single { blank.as_str() } else { r"\s+" };
                    blank.clear();
                    if let Some(letter) = letter {
                        quoted += &escape(letter.encode_utf8(&mut [0; 4]));
                    }
                }
            }
        }
        quoted
    }

    pub fn compile(&self) -> Result<Finder, String> {
        let is_regex = self.mode == Mode::Regex;
        let pattern = if is_regex {
            format!("{}{}", if self.minimal { "(?U)" } else { "" }, self.text)
        } else {
            escape(&self.text).into_owned()
        };
        RegexBuilder::new(&pattern)
            .multi_line(true)
            .case_insensitive(self.mode == Mode::Normal)
            .dot_matches_new_line(is_regex && self.dot_all)
            .build()
            .map(|regex| Finder { regex, text_only: self.text_only })
            .map_err(|error| error.to_string())
    }
}

impl Finder {
    /// What is found in `within`, one after the other. What comes before it is
    /// seen by the expression, and what comes after is not.
    fn all<'a>(
        &'a self,
        text: &'a str,
        within: Range<usize>,
    ) -> impl Iterator<Item = Result<Captures<'a, str>, String>> {
        let text = &text[..within.end];
        let mut at = Some(within.start);
        std::iter::from_fn(move || {
            loop {
                let found = match self.regex.captures_from_pos(text, at?) {
                    Ok(found) => found?,
                    Err(error) => {
                        at = None;
                        return Some(Err(error.to_string()));
                    }
                };
                let range = found.get(0)?.range();
                if range.is_empty() {
                    at = text[range.end..].chars().next().map(|next| range.end + next.len_utf8());
                } else if let Some(end) =
                    self.text_only.then(|| tag_around(text, range.start)).flatten()
                {
                    at = Some(end);
                } else {
                    at = Some(range.end);
                    return Some(Ok(found));
                }
            }
        })
    }

    pub fn first(&self, text: &str, within: Range<usize>) -> Result<Option<Range<usize>>, String> {
        self.all(text, within).next().map(range).transpose()
    }

    pub fn last(&self, text: &str, within: Range<usize>) -> Result<Option<Range<usize>>, String> {
        self.all(text, within).last().map(range).transpose()
    }

    pub fn count(&self, text: &str, within: Range<usize>) -> Result<usize, String> {
        self.all(text, within).try_fold(0, |count, found| found.map(|_| count + 1))
    }

    /// What is in `range`, if it is something this finds.
    fn at<'a>(
        &'a self,
        text: &'a str,
        range: &Range<usize>,
    ) -> Result<Option<Captures<'a, str>>, String> {
        // It may have been found with an end put to the text.
        for end in [text.len(), range.end] {
            if let Some(found) = self.all(text, range.start..end).next().transpose()?
                && found.get(0).is_some_and(|whole| whole.range() == *range)
            {
                return Ok(Some(found));
            }
        }
        Ok(None)
    }

    /// What goes in the place of `range`, if it is something this finds.
    pub fn replace(
        &self,
        text: &str,
        range: Range<usize>,
        replacement: &str,
    ) -> Result<Option<String>, String> {
        Ok(self.at(text, &range)?.map(|found| expand(&found, replacement)))
    }

    /// The groups of what is in `range`, if it is something this finds.
    pub fn groups_at(&self, text: &str, range: &Range<usize>) -> Result<Option<Groups>, String> {
        Ok(self.at(text, range)?.map(|found| groups(&found)))
    }

    /// The groups of everything found in `within`.
    pub fn found(&self, text: &str, within: Range<usize>) -> Result<Vec<Groups>, String> {
        self.all(text, within).map(|found| Ok(groups(&found?))).collect()
    }

    /// The name of each group, for the ones with one.
    pub fn names(&self) -> Vec<Option<String>> {
        self.regex.capture_names().map(|name| name.map(str::to_string)).collect()
    }

    /// Everything found in `within`, and what goes in the place of each.
    pub fn changes(
        &self,
        text: &str,
        within: Range<usize>,
        replacement: &str,
    ) -> Result<Vec<Change>, String> {
        let change = |found: Result<Captures<str>, String>| {
            let found = found?;
            let range = found.get(0).map_or(0..0, |whole| whole.range());
            Ok((range, expand(&found, replacement)))
        };
        self.all(text, within).map(change).collect()
    }
}

/// Where the whole of something found is, and then each group of it that has
/// anything.
pub type Groups = Vec<Option<Range<usize>>>;

/// A stretch of a text and what goes in its place.
pub type Change = (Range<usize>, String);

/// The changes as one, or nothing if there is none. They are in their order.
pub fn join(text: &str, changes: &[Change], place: usize) -> Option<Replaced> {
    let start = changes.first()?.0.start;
    let count = changes.len();
    let mut all = Replaced { range: start..start, new: String::new(), count, place };
    for (range, new) in changes {
        all.new += &text[all.range.end..range.start];
        if range.end <= place {
            all.place = all.place + new.len() - range.len();
        } else if range.start < place {
            all.place = all.range.start + all.new.len();
        }
        all.new += new;
        all.range.end = range.end;
    }
    Some(all)
}

/// A clip with what is selected where it says `\1`. With nothing selected the
/// rest of it is as it is written.
pub fn fill(clip: &str, selected: &str) -> String {
    let whole = Regex::new(r"(?s)\A(.*)\z");
    let found = whole.as_ref().ok().and_then(|whole| whole.captures(selected).ok().flatten());
    match found {
        Some(found) if !selected.is_empty() => expand(&found, clip),
        _ => clip.replace("\\1", ""),
    }
}

fn groups(found: &Captures<str>) -> Groups {
    (0..found.len()).map(|place| found.get(place).map(|group| group.range())).collect()
}

fn range(found: Result<Captures<str>, String>) -> Result<Range<usize>, String> {
    found.map(|found| found.get(0).map_or(0..0, |whole| whole.range()))
}

/// Where the tag that `at` is in ends.
fn tag_around(text: &str, at: usize) -> Option<usize> {
    let after = |start: usize| {
        let found = start + text[start..].find(['<', '>'])?;
        text[found..].starts_with('>').then_some(found + 1)
    };
    if text[at..].starts_with('<') {
        return after(at + 1);
    }
    let before = text[..at].rfind(['<', '>'])?;
    if text[before..].starts_with('<') { after(at) } else { None }
}

/// The case the letters of the replacement are put in.
#[derive(Clone, Copy, PartialEq)]
enum Case {
    Same,
    Lower,
    Upper,
    NextLower,
    NextUpper,
}

struct Expansion {
    text: String,
    case: Case,
}

impl Expansion {
    fn push(&mut self, text: &str) {
        let mut letters = text.chars();
        match self.case {
            Case::Same => self.text += text,
            Case::Lower => self.text += &text.to_lowercase(),
            Case::Upper => self.text += &text.to_uppercase(),
            Case::NextLower | Case::NextUpper => {
                let Some(first) = letters.next() else { return };
                if self.case == Case::NextLower {
                    self.text.extend(first.to_lowercase());
                } else {
                    self.text.extend(first.to_uppercase());
                }
                self.text += letters.as_str();
                self.case = Case::Same;
            }
        }
    }

    /// One change of case does not begin inside another.
    fn turn(&mut self, case: Case) {
        if self.case == Case::Same {
            self.case = case;
        }
    }
}

/// The replacement with what was found where it says so: `\1`, `\g{name}`,
/// `\x{2654}`, `\n`, and `\l \u \L \U \E` for the case. What is none of them
/// stays as it is written.
fn expand(found: &Captures<str>, replacement: &str) -> String {
    let mut out = Expansion { text: String::new(), case: Case::Same };
    let group = |number: usize| {
        (number < found.len()).then(|| found.get(number).map_or("", |group| group.as_str()))
    };
    let mut rest = replacement;
    while let Some(at) = rest.find('\\') {
        out.push(&rest[..at]);
        rest = &rest[at..];
        let Some(sign) = rest[1..].chars().next() else { break };
        let mut length = 1 + sign.len_utf8();
        match sign {
            'a' => out.push("\u{7}"),
            'b' => out.push("\u{8}"),
            'f' => out.push("\u{c}"),
            'n' => out.push("\n"),
            'r' => out.push("\r"),
            't' => out.push("\t"),
            'v' => out.push("\u{b}"),
            '\\' => out.push("\\"),
            'E' => out.case = Case::Same,
            'l' => out.turn(Case::NextLower),
            'L' => out.turn(Case::Lower),
            'u' => out.turn(Case::NextUpper),
            'U' => out.turn(Case::Upper),
            'g' => {
                let named = bracketed(&rest[2..], &[('{', '}'), ('<', '>')]);
                let text = named.and_then(|(name, _)| match name.parse() {
                    Ok(number) => group(number),
                    Err(_) => found.name(name).map(|group| group.as_str()),
                });
                length = named.map_or(length, |(_, end)| 2 + end);
                out.push(text.unwrap_or(&rest[..length]));
            }
            'x' => {
                let after = &rest[2..];
                let two = after.get(..2).map(|code| (code, 2));
                let letter = bracketed(after, &[('{', '}')]).or(two).and_then(|(code, end)| {
                    let is_hex = code.chars().all(|digit| digit.is_ascii_hexdigit());
                    let number = u32::from_str_radix(code, 16).ok().filter(|_| is_hex)?;
                    Some((char::from_u32(number)?, end))
                });
                if let Some((letter, end)) = letter {
                    length = 2 + end;
                    out.push(letter.encode_utf8(&mut [0; 4]));
                } else {
                    out.push(&rest[..length]);
                }
            }
            _ => {
                let number = sign.to_digit(10).and_then(|number| group(number as usize));
                out.push(number.unwrap_or(&rest[..length]));
            }
        }
        rest = &rest[length..];
    }
    out.push(rest);
    out.text
}

/// What is between the brackets `text` begins with, and where they end.
fn bracketed<'a>(text: &'a str, brackets: &[(char, char)]) -> Option<(&'a str, usize)> {
    let (_, close) = brackets.iter().find(|(open, _)| text.starts_with(*open))?;
    let end = text.find(*close)?;
    Some((&text[1..end], end + 1))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn regex(text: &str) -> Query {
        Query { text: text.into(), mode: Mode::Regex, ..Query::default() }
    }

    fn all<'a>(query: &Query, text: &'a str) -> Vec<&'a str> {
        let finder = query.compile().unwrap();
        finder.all(text, 0..text.len()).map(|found| &text[range(found).unwrap()]).collect()
    }

    fn replace_all(finder: &Finder, text: &str, new: &str, place: usize) -> Option<Replaced> {
        join(text, &finder.changes(text, 0..text.len(), new).unwrap(), place)
    }

    fn replaced(pattern: &str, text: &str, replacement: &str) -> String {
        let finder = regex(pattern).compile().unwrap();
        let done = replace_all(&finder, text, replacement, 0).unwrap();
        [&text[..done.range.start], &done.new, &text[done.range.end..]].concat()
    }

    #[test]
    fn the_words_are_found_as_the_mode_says() {
        let text = "Peão a.b PEÃO aXb";
        let normal = Query { text: "peão".into(), ..Query::default() };
        assert_eq!(all(&normal, text), ["Peão", "PEÃO"]);
        let exact = Query { text: "PEÃO".into(), mode: Mode::CaseSensitive, ..Query::default() };
        assert_eq!(all(&exact, text), ["PEÃO"]);
        assert_eq!(all(&Query { text: "a.b".into(), ..Query::default() }, text), ["a.b"]);
        assert_eq!(all(&regex("a.b"), text), ["a.b", "aXb"]);
        assert!(regex("a(").compile().is_err());
    }

    #[test]
    fn an_expression_means_what_it_means_in_sigil() {
        let text = "<b>um</b>\n<b>dois</b>";
        assert_eq!(all(&regex("<b>.*</b>$"), text).len(), 2);
        assert_eq!(all(&Query { dot_all: true, ..regex("<b>.*</b>") }, text), [text]);
        let minimal = Query { dot_all: true, minimal: true, ..regex("<b>.*</b>") };
        assert_eq!(all(&minimal, text), ["<b>um</b>", "<b>dois</b>"]);
        // Before and after, the same again, and nothing at all.
        assert_eq!(all(&regex(r"(?<=<b>)\w+(?=</b>)"), text), ["um", "dois"]);
        assert_eq!(all(&regex(r"(o)\1"), "boom"), ["oo"]);
        assert_eq!(all(&regex("o*"), "boé"), ["o"]);
        assert_eq!(all(&regex(r"^\w+"), text), [""; 0]);
    }

    #[test]
    fn what_begins_in_a_tag_is_left_alone_if_asked() {
        let text = "<p class='rei'>rei</p>rei > rei <rei";
        let query = Query { text: "rei".into(), text_only: true, ..Query::default() };
        let finder = query.compile().unwrap();
        let found: Vec<usize> =
            finder.all(text, 0..text.len()).map(|found| range(found).unwrap().start).collect();
        assert_eq!(found, [15, 22, 28, 33]);
        let query = Query { text_only: true, ..regex(r"i[^>]*>") };
        assert_eq!(all(&query, text), ["i</p>", "i >"]);
    }

    #[test]
    fn a_search_stays_where_it_is_told() {
        let finder = regex("a+").compile().unwrap();
        let text = "aa baa a";
        assert_eq!(finder.first(text, 1..8), Ok(Some(1..2)));
        assert_eq!(finder.first(text, 2..5), Ok(Some(4..5)));
        assert_eq!(finder.last(text, 0..7), Ok(Some(4..6)));
        assert_eq!(finder.last(text, 2..4), Ok(None));
        assert_eq!(finder.count(text, 0..8), Ok(3));
        let after = regex(r"(?<=b)a").compile().unwrap();
        assert_eq!(after.first(text, 4..8), Ok(Some(4..5)));
    }

    #[test]
    fn only_what_is_found_is_replaced() {
        let finder = regex(r"(\w)(\d)").compile().unwrap();
        assert_eq!(finder.replace("e4 d5", 3..5, r"\2\1"), Ok(Some("5d".into())));
        assert_eq!(finder.replace("e4 d5", 2..5, "x"), Ok(None));
        let all = replace_all(&finder, "x e4 d5 f6 y", r"\2", 9).unwrap();
        // The place was inside the last of them.
        assert_eq!(all, Replaced { range: 2..10, new: "4 5 6".into(), count: 3, place: 6 });
        let one = replace_all(&finder, "x e4 y", "Cavalo", 5).unwrap();
        assert_eq!(one.place, 9);
        assert_eq!(replace_all(&finder, "nada", "", 0), None);
    }

    #[test]
    fn the_replacement_reads_as_in_sigil() {
        let with = |replacement| replaced(r"(?<casa>[a-h])(\d)?(z)?", "e4", replacement);
        assert_eq!(with(r"\0:\1\2\g{2}\g<casa>\g{0}"), "e4:e44ee4");
        assert_eq!(with(r"\3|\7|\g{9}|\g{nada}|\gx|\g{"), r"|\7|\g{9}|\g{nada}|\gx|\g{");
        assert_eq!(with(r"\x{2654}\x41\x{1F600}\xZ\x"), "♔A\u{1F600}\\xZ\\x");
        assert_eq!(with(r"a\tb\\n\q\"), "a\tb\\n\\q\\");
        assert_eq!(with(r"\uéa\UéB\1\ERx\lABC\LAB\EC"), "ÉaÉBERxaBCabC");
        assert_eq!(with(r"\u\1x"), "Ex");
    }

    #[test]
    fn a_selection_is_looked_for_as_it_is() {
        let text = "a.b  (c)\n d";
        assert_eq!(Query::default().quote(text), text);
        let quoted = regex("").quote(text);
        assert_eq!(quoted, r"a\.b\s+\(c\)\s+d");
        assert_eq!(all(&regex(&quoted), text), [text]);
    }

    #[test]
    fn a_clip_takes_in_what_is_selected() {
        assert_eq!(fill(r"<p>\1</p>", "a\n$1\\1"), "<p>a\n$1\\1</p>");
        assert_eq!(fill(r"\U\1\E\n", "a"), "A\n");
        assert_eq!(fill(r"<p>\1</p>\n", ""), r"<p></p>\n");
    }
}
