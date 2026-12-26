//! What each stretch of a source file is, for the editor to colour.

use std::ops::Range;

use sigil_chess::core::pgn_source::{self, Kind};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Token {
    Plain,
    Comment,
    /// A tag, or a CSS selector.
    Name,
    /// An attribute, or a CSS property.
    Key,
    Value,
    /// An entity, a processing instruction, a doctype or a CSS at-rule.
    Special,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Language {
    Xml,
    Css,
    Pgn,
    None,
}

pub type Span = (Range<usize>, Token);

/// The whole of `text` in order, without gaps, whatever is wrong with it.
pub fn spans(text: &str, language: Language) -> Vec<Span> {
    let mut spans = Spans { found: Vec::new(), text };
    match language {
        Language::Xml => xml(text, &mut spans),
        Language::Css => css(text, &mut spans),
        Language::Pgn => pgn(text, &mut spans),
        Language::None => spans.push(0..text.len(), Token::Plain),
    }
    spans.found
}

struct Spans<'a> {
    found: Vec<Span>,
    text: &'a str,
}

impl Spans<'_> {
    fn push(&mut self, range: Range<usize>, token: Token) {
        if range.is_empty() {
            return;
        }
        debug_assert!(self.text.get(range.clone()).is_some());
        match self.found.last_mut() {
            Some((last, kind)) if *kind == token && last.end == range.start => {
                last.end = range.end;
            }
            _ => self.found.push((range, token)),
        }
    }
}

/// The core reads a line at a time, in UTF-16, and says what stands out in it.
fn pgn(text: &str, spans: &mut Spans) {
    let (mut start, mut in_comment) = (0, false);
    for line in text.split_inclusive('\n') {
        let content = line.trim_end_matches(['\n', '\r']);
        let units: Vec<u16> = content.encode_utf16().collect();
        // Where each unit is. Only the first of a pair begins a letter, and no
        // stretch ends inside one.
        let mut places: Vec<usize> = Vec::with_capacity(units.len() + 1);
        for (at, letter) in content.char_indices() {
            places.extend(std::iter::repeat_n(at, letter.len_utf16()));
        }
        places.push(content.len());
        let mut done = 0;
        in_comment = pgn_source::highlight(&units, in_comment, |at, length, kind| {
            let (from, to) = (places[at].max(done), places[(at + length).min(units.len())]);
            if to <= from {
                return;
            }
            spans.push(start + done..start + from, Token::Plain);
            spans.push(start + from..start + to, token_of(kind));
            done = to;
        });
        spans.push(start + done..start + line.len(), Token::Plain);
        start += line.len();
    }
}

fn token_of(kind: Kind) -> Token {
    match kind {
        Kind::Comment => Token::Comment,
        Kind::TagName => Token::Key,
        Kind::TagValue => Token::Value,
        Kind::Move => Token::Name,
        Kind::MoveNumber => Token::Plain,
        Kind::Structure | Kind::Nag => Token::Special,
    }
}

/// Where `needle` ends at or after `from`, or the end of the text.
fn after(text: &str, from: usize, needle: &str) -> usize {
    text[from..].find(needle).map_or(text.len(), |at| from + at + needle.len())
}

fn while_true(text: &str, from: usize, accept: impl Fn(char) -> bool) -> usize {
    text[from..].find(|letter| !accept(letter)).map_or(text.len(), |at| from + at)
}

fn xml(text: &str, spans: &mut Spans) {
    let mut at = 0;
    while at < text.len() {
        let rest = &text[at..];
        if rest.starts_with("<!--") {
            let end = after(text, at + 4, "-->");
            spans.push(at..end, Token::Comment);
            at = end;
        } else if rest.starts_with("<![CDATA[") {
            let end = after(text, at, "]]>");
            spans.push(at..end, Token::Plain);
            at = end;
        } else if rest.starts_with("<?") || rest.starts_with("<!") {
            let end = after(text, at, ">");
            spans.push(at..end, Token::Special);
            at = end;
        } else if rest.starts_with('<') {
            at = tag(text, at, spans);
        } else if rest.starts_with('&') {
            let end = while_true(text, at + 1, |c| c.is_ascii_alphanumeric() || c == '#');
            if text[end..].starts_with(';') && end > at + 1 {
                spans.push(at..end + 1, Token::Special);
                at = end + 1;
            } else {
                spans.push(at..at + 1, Token::Plain);
                at += 1;
            }
        } else {
            let end = rest.find(['<', '&']).map_or(text.len(), |next| at + next);
            spans.push(at..end, Token::Plain);
            at = end;
        }
    }
}

/// Reads the tag that opens at `at` and gives where it ends. One that is never
/// closed ends where the next begins, so that what is being typed does not
/// colour the rest of the file.
fn tag(text: &str, at: usize, spans: &mut Spans) -> usize {
    let mut end = while_true(text, at + 1, |c| !c.is_whitespace() && !"<>\"'=".contains(c));
    spans.push(at..end, Token::Name);
    loop {
        let start = end;
        let Some(next) = text[start..].chars().next() else { return start };
        match next {
            '<' => return start,
            '>' => {
                spans.push(start..start + 1, Token::Name);
                return start + 1;
            }
            '"' | '\'' => {
                let close = text[start + 1..].find([next, '<']).map(|found| start + 1 + found);
                end = match close {
                    Some(close) if text[close..].starts_with(next) => close + 1,
                    Some(close) => close,
                    None => text.len(),
                };
                spans.push(start..end, Token::Value);
            }
            '/' | '=' => {
                end = start + 1;
                spans.push(start..end, Token::Name);
            }
            _ if next.is_whitespace() => {
                end = while_true(text, start, char::is_whitespace);
                spans.push(start..end, Token::Plain);
            }
            _ => {
                end = while_true(text, start, |c| !c.is_whitespace() && !"<>\"'=/".contains(c));
                spans.push(start..end, Token::Key);
            }
        }
    }
}

fn css(text: &str, spans: &mut Spans) {
    // Whether each open block holds rules (`@media`) or declarations.
    let mut blocks: Vec<bool> = Vec::new();
    let (mut in_value, mut holds_rules) = (false, false);
    let mut at = 0;
    while let Some(next) = text[at..].chars().next() {
        let declarations = blocks.last() == Some(&false);
        let word = match (declarations, in_value) {
            (true, true) => Token::Value,
            (true, false) => Token::Key,
            (false, _) => Token::Name,
        };
        let (end, token) = match next {
            '/' if text[at..].starts_with("/*") => (after(text, at + 2, "*/"), Token::Comment),
            '"' | '\'' => {
                let close = text[at + 1..].find([next, '\n']).map(|found| at + 1 + found);
                let closed = close.is_some_and(|close| text[close..].starts_with(next));
                (close.map_or(text.len(), |close| close + usize::from(closed)), Token::Value)
            }
            '@' => {
                let end = while_true(text, at + 1, |c| c.is_alphanumeric() || c == '-');
                holds_rules = ["@media", "@supports", "@layer", "@container"]
                    .contains(&text[at..end].to_ascii_lowercase().as_str());
                (end, Token::Special)
            }
            '{' => {
                blocks.push(holds_rules);
                (holds_rules, in_value) = (false, false);
                (at + 1, Token::Plain)
            }
            '}' => {
                blocks.pop();
                in_value = false;
                (at + 1, Token::Plain)
            }
            ':' if declarations => {
                in_value = true;
                (at + 1, Token::Plain)
            }
            ';' => {
                in_value = false;
                (at + 1, Token::Plain)
            }
            _ if next.is_whitespace() => (while_true(text, at, char::is_whitespace), Token::Plain),
            _ => {
                let end = at + next.len_utf8();
                (while_true(text, end, |c| !c.is_whitespace() && !"/\"'@{}:;".contains(c)), word)
            }
        };
        spans.push(at..end, token);
        at = end;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(text: &str, language: Language) -> Vec<(&str, Token)> {
        spans(text, language)
            .into_iter()
            .map(|(range, token)| (&text[range], token))
            .filter(|(text, _)| !text.trim().is_empty())
            .collect()
    }

    #[test]
    fn markup_is_told_from_text() {
        use Token::{Comment, Key, Name, Plain, Special, Value};
        let text = "<?xml?><p class='a>b'>Nf3&nbsp;&amp <br/><!-- <i> --></p>";
        let expected = [
            ("<?xml?>", Special),
            ("<p", Name),
            ("class", Key),
            ("=", Name),
            ("'a>b'", Value),
            (">", Name),
            ("Nf3", Plain),
            ("&nbsp;", Special),
            ("&amp ", Plain),
            ("<br/>", Name),
            ("<!-- <i> -->", Comment),
            ("</p>", Name),
        ];
        assert_eq!(read(text, Language::Xml), expected);
    }

    #[test]
    fn an_open_tag_or_quote_stops_at_the_next_tag() {
        let found = read("<p class=\"a <b>x</b>", Language::Xml);
        assert_eq!(found[3], ("\"a ", Token::Value));
        assert_eq!(found[4], ("<b>", Token::Name));
    }

    #[test]
    fn a_style_sheet_is_read_by_its_blocks() {
        use Token::{Comment, Key, Name, Plain, Special, Value};
        let text = "/*x*/@media print{p:hover{color:red;}}@font-face{src:url(\"a;b\")}";
        let expected = [
            ("/*x*/", Comment),
            ("@media", Special),
            ("print", Name),
            ("{", Plain),
            ("p:hover", Name),
            ("{", Plain),
            ("color", Key),
            (":", Plain),
            ("red", Value),
            (";}}", Plain),
            ("@font-face", Special),
            ("{", Plain),
            ("src", Key),
            (":", Plain),
            ("url(\"a;b\")", Value),
            ("}", Plain),
        ];
        assert_eq!(read(text, Language::Css), expected);
    }

    #[test]
    fn nothing_is_lost_however_the_file_is_cut() {
        let text = "é<p a=\"ç\" b='<i>&x;&;</p><!-- ü<![CDATA[ş]]><?ñ @a{b:c/*ö*/;'ü'\n}}{";
        for language in [Language::Xml, Language::Css, Language::None] {
            for (cut, _) in text.char_indices() {
                for part in [&text[cut..], &text[..cut]] {
                    let mut end = 0;
                    for (range, _) in spans(part, language) {
                        assert_eq!(range.start, end);
                        end = range.end;
                    }
                    assert_eq!(end, part.len());
                }
            }
        }
    }
}
