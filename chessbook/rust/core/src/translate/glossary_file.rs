//! Reading a glossary file: Python literals, which are never executed.
//!
//! ```text
//! escopo = 'pt'
//! substituicoes = [
//!     ('rook', 'torre'),   # a comment
//! ]
//! ```
//!
//! Only assignments at the start of a line count, and of those only the ones to
//! a name this file knows. Anything else a file may hold is passed over.

use std::collections::HashMap;
use std::ops::Range;
use std::path::Path;
use std::str::Chars;

use unicode_normalization::UnicodeNormalization;

use super::glossary::{Rule, format_rule};
use crate::error::{Error, Result};
use crate::json::{self, Value, json};

/// The accented spelling is the one older files have.
const RULES_NAMES: [&str; 3] = ["substituicoes", "substituições", "rules"];
const SCOPE_NAMES: [&str; 4] = ["escopo", "escopo_padrao", "scope", "default_scope"];

/// The file a first run writes, for the user to edit.
pub const TEMPLATE: &str = include_str!("glossary_template.txt");

/// How deep brackets may nest, which is also Python's limit.
const MAX_DEPTH: usize = 200;

/// Reads the rules of the file at `path`. A missing file has none.
pub fn load(path: &str, default_scope: &str) -> Result<Vec<Rule>> {
    let data = match std::fs::read(Path::new(path)) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        data => data?,
    };
    let text = String::from_utf8(data)
        .map_err(|error| Error::value(format!("o arquivo não está em UTF-8 ({error})")))?;
    parse(text.strip_prefix('\u{feff}').unwrap_or(&text), default_scope)
}

/// Reads the rules in `text`. `default_scope` is that of a file that names none.
///
/// Fails when there is no list at all. A malformed entry is skipped: one bad
/// line must not take the other thousand with it.
pub fn parse(text: &str, default_scope: &str) -> Result<Vec<Rule>> {
    let found = find(&one_kind_of_line(text), default_scope)?;
    Ok(found.entries.into_iter().filter_map(|(_, rule)| rule).collect())
}

fn one_kind_of_line(text: &str) -> String {
    text.replace("\r\n", "\n").replace('\r', "\n")
}

/// The rules of a file, and where in it they are.
struct Found {
    /// That of the rules that name none.
    scope: String,
    /// Every entry of the list. A malformed one is no rule.
    entries: Vec<(Range<usize>, Option<Rule>)>,
    /// Where the bracket that closes the list is, and whether a comma goes
    /// before it. A list without brackets has none.
    close: Option<(usize, bool)>,
}

fn find(text: &str, default_scope: &str) -> Result<Found> {
    let mut scope = default_scope.to_string();
    let mut entries = None;
    for statement in statements(text)? {
        let Some((names, value)) = assignment(&statement) else { continue };
        let is_one_of = |known: &[&str]| names.iter().any(|name| known.contains(&name.as_str()));
        let (is_scope, is_rules) = (is_one_of(&SCOPE_NAMES), is_one_of(&RULES_NAMES));
        if !is_scope && !is_rules {
            continue;
        }
        match Reader::new(value).whole() {
            Ok(Literal::Plain(value)) if is_scope => {
                scope = if json::truthy(&value) { json::text_of(&value) } else { String::new() };
            }
            // A scope that is no text says nothing about the rules.
            _ if is_scope => {}
            Ok(found) => entries = Some((found, places(value))),
            Err(error) => return Err(error),
        }
    }
    match entries {
        Some((Literal::Items(entries), (places, close))) => {
            let rule = |entry: &Literal| Rule::from_entry(&entry.fields()?, &scope);
            let entries = places.into_iter().zip(entries.iter().map(rule)).collect();
            Ok(Found { scope, entries, close })
        }
        Some(_) => Err(Error::value("`substituicoes` must be a list of tuples")),
        None => Err(Error::value("glossary has no `substituicoes = [...]` list")),
    }
}

/// Where the values of a list are, and its closing bracket with whether there is
/// a comma before it.
fn places(list: &[Placed]) -> (Vec<Range<usize>>, Option<(usize, bool)>) {
    let (mut places, mut depth) = (Vec::new(), 0);
    let mut present: Option<Range<usize>> = None;
    let has_brackets = matches!(list, [first, .., last]
        if matches!(first.token, Token::Sign('(' | '['))
            && matches!(last.token, Token::Sign(')' | ']'))
            && closes(list) == list.len() - 1);
    let inside = if has_brackets { &list[1..list.len() - 1] } else { list };
    for Placed { token, place, .. } in inside {
        if depth == 0 && *token == Token::Sign(',') {
            places.extend(present.take());
            continue;
        }
        match token {
            Token::Sign('(' | '[' | '{') => depth += 1,
            Token::Sign(')' | ']' | '}') => depth -= 1,
            _ => {}
        }
        present.get_or_insert(place.clone()).end = place.end;
    }
    let has_comma = present.is_none();
    places.extend(present);
    let close = list.last().filter(|_| has_brackets).map(|last| (last.place.start, has_comma));
    (places, close)
}

/// Which token closes the bracket that the first one opens.
fn closes(list: &[Placed]) -> usize {
    let mut depth = 0;
    let end = list.iter().position(|placed| {
        match placed.token {
            Token::Sign('(' | '[' | '{') => depth += 1,
            Token::Sign(')' | ']' | '}') => depth -= 1,
            _ => {}
        }
        depth == 0
    });
    end.unwrap_or(list.len())
}

/// A file whose rules are changed while the rest of it, such as the comments of
/// whoever wrote it, stays as it is.
pub struct GlossaryFile {
    text: String,
    /// How the file ends its lines.
    has_returns: bool,
    scope: String,
    rules: Vec<(Range<usize>, Rule)>,
    close: Option<(usize, bool)>,
}

impl GlossaryFile {
    pub fn read(text: &str) -> Result<GlossaryFile> {
        let has_returns = text.contains("\r\n");
        let text = one_kind_of_line(text);
        let Found { scope, entries, close } = find(&text, "")?;
        let rules = entries.into_iter().filter_map(|(place, rule)| Some((place, rule?))).collect();
        Ok(GlossaryFile { text, has_returns, scope, rules, close })
    }

    /// The scope of a rule that names none.
    pub fn scope(&self) -> &str {
        &self.scope
    }

    pub fn rules(&self) -> impl Iterator<Item = &Rule> {
        self.rules.iter().map(|(_, rule)| rule)
    }

    /// The text of the file with `rules` in it, each with which one of
    /// [`GlossaryFile::rules`] it was, or `None` for a new one. Those that are
    /// not among them are gone.
    pub fn with(&self, rules: &[(Option<usize>, Rule)]) -> Result<String> {
        let kept: HashMap<usize, &Rule> =
            rules.iter().filter_map(|(was, rule)| Some(((*was)?, rule))).collect();
        let mut changes: Vec<(Range<usize>, String)> = Vec::new();
        for (index, (place, rule)) in self.rules.iter().enumerate() {
            match kept.get(&index) {
                Some(new) if *new == rule => {}
                Some(new) => changes.push((place.clone(), format_rule(new, &self.scope))),
                None => changes.push((self.whole_of(place), String::new())),
            }
        }
        let new: Vec<&Rule> =
            rules.iter().filter(|(was, _)| was.is_none()).map(|(_, rule)| rule).collect();
        let refused = || Error::value("the list of rules is not written as `[...]`");
        if !new.is_empty() {
            let (close, has_comma) = self.close.ok_or_else(refused)?;
            let lines: String = new
                .iter()
                .map(|rule| format!("    {},\n", format_rule(rule, &self.scope)))
                .collect();
            let line = self.text[..close].rfind('\n').map_or(0, |end| end + 1);
            let is_alone = self.text[line..close].trim().is_empty() && line > 0;
            let (at, lines) = if is_alone { (line, lines) } else { (close, format!("\n{lines}")) };
            // After the last entry, and not after a comment that follows it. One that
            // goes needs none.
            let end = self.last_entry_end(close);
            let goes =
                changes.iter().any(|(place, new)| new.is_empty() && place.contains(&(end - 1)));
            if !has_comma && !goes {
                changes.push((end..end, ",".into()));
            }
            changes.push((at..at, lines));
        }
        changes.sort_by_key(|(place, _)| (place.start, place.end));
        let (mut text, mut done) = (String::with_capacity(self.text.len()), 0);
        for (place, new) in changes {
            // Two that are taken out may have a comment in common.
            if place.start > done {
                text += &self.text[done..place.start];
            }
            text += &new;
            done = done.max(place.end);
        }
        text += &self.text[done..];
        // Nothing of the user's is to be lost to a file written in an odd way.
        let mut wanted: Vec<&Rule> = rules.iter().map(|(_, rule)| rule).collect();
        let read = parse(&text, "")?;
        let mut read: Vec<&Rule> = read.iter().collect();
        let key = |rule: &&Rule| format!("{rule:?}");
        wanted.sort_by_key(key);
        read.sort_by_key(key);
        if wanted != read {
            return Err(refused());
        }
        Ok(if self.has_returns { text.replace('\n', "\r\n") } else { text })
    }

    /// Where the last entry before `close` ends, be it a rule or not.
    fn last_entry_end(&self, close: usize) -> usize {
        let found = find(&self.text, "").map(|found| found.entries).unwrap_or_default();
        found.last().map_or(close, |(place, _)| place.end)
    }

    /// An entry with its comma, and with the whole line when nothing else but a
    /// comment is in it.
    fn whole_of(&self, place: &Range<usize>) -> Range<usize> {
        let text = &self.text;
        let after = &text[place.end..];
        let blank = after.len() - after.trim_start_matches([' ', '\t']).len();
        let end = place.end + if after[blank..].starts_with(',') { blank + 1 } else { 0 };
        let line = text[..place.start].rfind('\n').map_or(0, |end| end + 1);
        let rest = text[end..].split('\n').next().unwrap_or_default();
        let is_alone = text[line..place.start].trim().is_empty()
            && (rest.trim().is_empty() || rest.trim_start().starts_with('#'));
        if is_alone { line..(end + rest.len() + 1).min(text.len()) } else { place.start..end }
    }
}

/// A value of the file.
#[derive(Clone, Debug, PartialEq)]
enum Literal {
    Plain(Value),
    /// A list or a tuple.
    Items(Vec<Literal>),
    /// Something else Python can write down, which no rule has a use for.
    Other,
}

impl Literal {
    /// The fields of an entry, as `Rule::from_entry` takes them.
    fn fields(&self) -> Option<Value> {
        let Literal::Items(items) = self else { return None };
        let plain = |item: &Literal| match item {
            Literal::Plain(value) => Some(value.clone()),
            _ => None,
        };
        items.iter().map(plain).collect()
    }
}

#[derive(Clone, Debug, PartialEq)]
enum Token {
    Name(String),
    Text(String),
    Number(String),
    /// Bytes and formatted strings.
    OddText,
    Sign(char),
}

struct Placed {
    token: Token,
    line: usize,
    /// Where in the text it is.
    place: Range<usize>,
}

fn unreadable(line: usize, problem: &str) -> Error {
    Error::value(format!("glossary, line {line}: {problem}"))
}

/// The names an `a = b = value` statement assigns to, and the value's tokens.
fn assignment(statement: &[Placed]) -> Option<(Vec<String>, &[Placed])> {
    let mut names = Vec::new();
    let mut rest = statement;
    while let [name, equals, after @ ..] = rest
        && let Token::Name(name) = &name.token
        && equals.token == Token::Sign('=')
    {
        names.push(name.clone());
        rest = after;
    }
    (!names.is_empty() && !rest.is_empty()).then_some((names, rest))
}

/// Splits a file into statements. Indented ones belong to something this file
/// format does not have, and are left out.
/// The lines of `text` end in one letter.
fn statements(text: &str) -> Result<Vec<Vec<Placed>>> {
    let mut lexer = Lexer { chars: Letters(text.chars()), line: 1 };
    let place = |lexer: &Lexer| text.len() - lexer.chars.0.as_str().len();
    let mut done = Vec::new();
    let mut current: Vec<Placed> = Vec::new();
    let mut open: Vec<(char, usize)> = Vec::new();
    let (mut at_line_start, mut indented) = (true, false);
    loop {
        let start = place(&lexer);
        let Some(c) = lexer.chars.next() else { break };
        let line = lexer.line;
        let started = std::mem::take(&mut at_line_start);
        let token = match c {
            '\n' => {
                lexer.line += 1;
                if open.is_empty() {
                    at_line_start = true;
                    let statement = std::mem::take(&mut current);
                    if !std::mem::take(&mut indented) {
                        done.push(statement);
                    }
                }
                continue;
            }
            ' ' | '\t' | '\x0c' => {
                indented |= started && open.is_empty();
                continue;
            }
            '#' => {
                while lexer.chars.next_if(|&c| c != '\n').is_some() {}
                continue;
            }
            '\\' if lexer.chars.next_if(|c| *c == '\n').is_some() => {
                lexer.line += 1;
                continue;
            }
            ';' if open.is_empty() => {
                let statement = std::mem::take(&mut current);
                if !indented {
                    done.push(statement);
                }
                continue;
            }
            '\'' | '"' => Token::Text(lexer.string(c, false)?),
            '0'..='9' => Token::Number(lexer.number(c)),
            '.' if lexer.chars.peek().is_some_and(|c| c.is_ascii_digit()) => {
                Token::Number(lexer.number(c))
            }
            _ if c == '_' || c.is_alphabetic() => lexer.name(c)?,
            _ => {
                match c {
                    '(' | '[' | '{' => open.push((c, line)),
                    ')' | ']' | '}' => {
                        let opened = open.pop().map(|(opened, _)| opened);
                        if !matches!(
                            (opened, c),
                            (Some('('), ')') | (Some('['), ']') | (Some('{'), '}')
                        ) {
                            return Err(unreadable(line, &format!("'{c}' closes nothing")));
                        }
                    }
                    _ => {}
                }
                Token::Sign(c)
            }
        };
        current.push(Placed { token, line, place: start..place(&lexer) });
    }
    if let Some((opened, line)) = open.pop() {
        return Err(unreadable(line, &format!("'{opened}' was never closed")));
    }
    if !indented {
        done.push(current);
    }
    Ok(done)
}

/// The letters still to be read.
struct Letters<'t>(Chars<'t>);

impl Letters<'_> {
    fn next(&mut self) -> Option<char> {
        self.0.next()
    }

    fn peek(&self) -> Option<char> {
        self.0.clone().next()
    }

    fn next_if(&mut self, is_wanted: impl FnOnce(&char) -> bool) -> Option<char> {
        self.peek().filter(is_wanted)?;
        self.0.next()
    }
}

struct Lexer<'t> {
    chars: Letters<'t>,
    line: usize,
}

impl Lexer<'_> {
    /// A name, or the string it turns out to be the prefix of.
    fn name(&mut self, first: char) -> Result<Token> {
        let mut name = String::from(first);
        let is_mark = unicode_normalization::char::is_combining_mark;
        while let Some(c) = self.chars.next_if(|&c| c == '_' || c.is_alphanumeric() || is_mark(c)) {
            name.push(c);
        }
        let Some(quote) = self.chars.peek().filter(|&c| c == '\'' || c == '"') else {
            // Python takes the two ways to write an accent for the same name.
            return Ok(Token::Name(name.nfkc().collect()));
        };
        let prefix = name.to_ascii_lowercase();
        let (raw, plain) = match prefix.as_str() {
            "u" => (false, true),
            "r" => (true, true),
            "b" | "f" | "t" => (false, false),
            "br" | "rb" | "fr" | "rf" | "tr" | "rt" => (true, false),
            _ => return Ok(Token::Name(name)),
        };
        self.chars.next();
        let text = self.string(quote, raw)?;
        Ok(if plain { Token::Text(text) } else { Token::OddText })
    }

    fn number(&mut self, first: char) -> String {
        let mut number = String::from(first);
        loop {
            let exponent = number.ends_with(['e', 'E']) && !number.starts_with("0x");
            let is_part = |&c: &char| {
                c.is_ascii_alphanumeric() || c == '_' || c == '.' || exponent && "+-".contains(c)
            };
            match self.chars.next_if(is_part) {
                Some(c) => number.push(c),
                None => return number,
            }
        }
    }

    /// The text of a string whose opening `quote` was just read.
    fn string(&mut self, quote: char, raw: bool) -> Result<String> {
        let opened = self.line;
        let never_closed = || unreadable(opened, "a text was never closed");
        let mut long = false;
        if self.chars.next_if(|c| *c == quote).is_some() {
            if self.chars.next_if(|c| *c == quote).is_none() {
                return Ok(String::new());
            }
            long = true;
        }
        let mut text = String::new();
        let mut quotes = 0;
        loop {
            let c = self.chars.next().ok_or_else(never_closed)?;
            if c == quote {
                quotes += 1;
                if !long || quotes == 3 {
                    return Ok(text);
                }
                continue;
            }
            text.extend(std::iter::repeat_n(quote, std::mem::take(&mut quotes)));
            match c {
                '\n' if !long => return Err(never_closed()),
                '\\' if raw => {
                    let escaped = self.chars.next().ok_or_else(never_closed)?;
                    self.line += usize::from(escaped == '\n');
                    text.extend(['\\', escaped]);
                }
                '\\' => self.escape(&mut text)?,
                _ => {
                    self.line += usize::from(c == '\n');
                    text.push(c);
                }
            }
        }
    }

    /// What follows a backslash. One that means nothing stands for itself.
    fn escape(&mut self, text: &mut String) -> Result<()> {
        let line = self.line;
        let c = self.chars.next().ok_or_else(|| unreadable(line, "a text was never closed"))?;
        let meant = match c {
            '\n' => {
                self.line += 1;
                return Ok(());
            }
            '\\' | '\'' | '"' => c,
            'a' => '\x07',
            'b' => '\x08',
            'f' => '\x0c',
            'n' => '\n',
            'r' => '\r',
            't' => '\t',
            'v' => '\x0b',
            '0'..='7' => {
                let mut code = c.to_digit(8).unwrap_or(0);
                for _ in 0..2 {
                    let Some(digit) = self.chars.next_if(|c| c.is_digit(8)) else { break };
                    code = code * 8 + digit.to_digit(8).unwrap_or(0);
                }
                char::from_u32(code).unwrap_or(char::REPLACEMENT_CHARACTER)
            }
            'x' => self.code_point(2)?,
            'u' => self.code_point(4)?,
            'U' => self.code_point(8)?,
            'N' => return Err(unreadable(line, "\\N{...} is not supported; type the character")),
            _ => {
                text.push('\\');
                c
            }
        };
        text.push(meant);
        Ok(())
    }

    fn code_point(&mut self, digits: usize) -> Result<char> {
        let mut code = 0;
        for _ in 0..digits {
            let digit = self.chars.next_if(char::is_ascii_hexdigit).and_then(|c| c.to_digit(16));
            let digit = digit.ok_or_else(|| unreadable(self.line, "a character code is too short"));
            code = code * 16 + digit?;
        }
        char::from_u32(code).ok_or_else(|| unreadable(self.line, "a character code is not valid"))
    }
}

/// Reads one value from the tokens of a statement.
struct Reader<'t> {
    tokens: &'t [Placed],
    at: usize,
}

impl<'t> Reader<'t> {
    fn new(tokens: &'t [Placed]) -> Reader<'t> {
        Reader { tokens, at: 0 }
    }

    fn peek(&self) -> Option<&'t Token> {
        self.tokens.get(self.at).map(|placed| &placed.token)
    }

    fn skip(&mut self, sign: char) -> bool {
        let found = self.peek() == Some(&Token::Sign(sign));
        self.at += usize::from(found);
        found
    }

    fn unexpected(&self) -> Error {
        let placed = self.tokens.get(self.at).or(self.tokens.last());
        unreadable(
            placed.map_or(0, |placed| placed.line),
            "expected a text, a number or a list here (is a comma or a quote missing?)",
        )
    }

    /// The whole statement: one value, or a tuple without its parentheses.
    fn whole(mut self) -> Result<Literal> {
        let first = self.value(0)?;
        if self.at == self.tokens.len() {
            return Ok(first);
        }
        let mut items = vec![first];
        while self.skip(',') && self.at < self.tokens.len() {
            items.push(self.value(0)?);
        }
        if self.at < self.tokens.len() { Err(self.unexpected()) } else { Ok(Literal::Items(items)) }
    }

    fn value(&mut self, depth: usize) -> Result<Literal> {
        let token = self.peek().filter(|_| depth < MAX_DEPTH).ok_or_else(|| self.unexpected())?;
        let here = self.at;
        self.at += 1;
        let value = match token {
            Token::Text(_) | Token::OddText => {
                self.at = here;
                self.texts()
            }
            Token::Number(digits) => number(digits, false),
            Token::Sign(sign @ ('-' | '+')) => match self.peek() {
                Some(Token::Number(digits)) => {
                    self.at += 1;
                    number(digits, *sign == '-')
                }
                _ => None,
            },
            Token::Name(name) => match name.as_str() {
                "None" => Some(Literal::Plain(Value::Null)),
                "True" => Some(Literal::Plain(json!(true))),
                "False" => Some(Literal::Plain(json!(false))),
                _ => None,
            },
            Token::Sign('[') => return Ok(Literal::Items(self.items(']', depth)?.0)),
            Token::Sign('(') => {
                let (mut items, commas) = self.items(')', depth)?;
                // Parentheses around one value, without a comma, change nothing.
                return Ok(match items.pop() {
                    Some(only) if commas == 0 => only,
                    last => Literal::Items(items.into_iter().chain(last).collect()),
                });
            }
            Token::Sign('{') => {
                self.items('}', depth)?;
                Some(Literal::Other)
            }
            Token::Sign(_) => None,
        };
        value.ok_or_else(|| {
            self.at = here;
            self.unexpected()
        })
    }

    /// Strings written one after the other are one string.
    fn texts(&mut self) -> Option<Literal> {
        let mut text = Some(String::new());
        while let Some(token @ (Token::Text(_) | Token::OddText)) = self.peek() {
            self.at += 1;
            match (token, &mut text) {
                (Token::Text(more), Some(text)) => text.push_str(more),
                _ => text = None,
            }
        }
        Some(text.map_or(Literal::Other, |text| Literal::Plain(text.into())))
    }

    /// The values up to `close`, and how many commas there were.
    fn items(&mut self, close: char, depth: usize) -> Result<(Vec<Literal>, usize)> {
        let (mut items, mut commas) = (Vec::new(), 0);
        while !self.skip(close) {
            items.push(self.value(depth + 1)?);
            if self.skip(',') {
                commas += 1;
            } else if !(close == '}' && self.skip(':')) && self.peek() != Some(&Token::Sign(close))
            {
                return Err(self.unexpected());
            }
        }
        Ok((items, commas))
    }
}

/// A number as Python writes them. One too large for a priority stays a text,
/// which is how it would print.
fn number(digits: &str, negative: bool) -> Option<Literal> {
    let digits = digits.replace('_', "").to_ascii_lowercase();
    let sign = if negative { "-" } else { "" };
    let radix = [("0x", 16), ("0o", 8), ("0b", 2)]
        .into_iter()
        .find_map(|(prefix, radix)| Some((digits.strip_prefix(prefix)?, radix)));
    if let Some((digits, radix)) = radix {
        let value = i64::from_str_radix(digits, radix).ok()?;
        return Some(Literal::Plain(json!(if negative { -value } else { value })));
    }
    if digits.ends_with('j') {
        return Some(Literal::Other);
    }
    let text = format!("{sign}{digits}");
    if digits.bytes().all(|digit| digit.is_ascii_digit()) {
        return Some(Literal::Plain(text.parse::<i64>().map_or(json!(text), Value::from)));
    }
    text.parse::<f64>().ok().map(|value| Literal::Plain(json!(value)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_file_a_first_run_writes_can_be_read() {
        let rules = parse(TEMPLATE, "").unwrap();
        assert_eq!(
            rules.iter().map(|rule| rule.pattern.as_str()).collect::<Vec<_>>(),
            ["(D)", "×"]
        );
    }

    fn patterns(text: &str) -> Vec<String> {
        parse(text, "").unwrap().into_iter().map(|rule| rule.pattern).collect()
    }

    fn problem(text: &str) -> String {
        parse(text, "").unwrap_err().message
    }

    #[test]
    fn a_file_has_rules_a_scope_and_comments() {
        let text = "# -*- coding: utf-8 -*-\r\nimport os\r\nrules = [\r\n  ('a', 'b'),  # ('x', 'y')\r\n\
                    \r\n  ['c', 'd', 'auto', -1, '*'],\r\n]\r\nescopo = 'pt'\r\n";
        let rules = parse(text, "it").unwrap();
        assert_eq!((rules[0].pattern.as_str(), rules[0].scope.as_str()), ("a", "pt"));
        assert_eq!((rules[1].priority, rules[1].scope.as_str()), (-1, "*"));
        assert_eq!(rules.len(), 2);
        assert_eq!(parse("rules = [('a', 'b')]", "it").unwrap()[0].scope, "it");
        assert_eq!(patterns("substituic\u{327}o\u{303}es = [('a', 'b')]"), ["a"]);
    }

    #[test]
    fn strings_are_pythons() {
        let text = r#"rules = [
            ('it\'s', ''), ("a\tb\x41\u00e9\101", ''), (r'\d', ''), ('\d', ''), ('a' "b", ''),
            ('''l"1''
2''', ''), ("", ''), (u'u', ''), ('a\
b', ''),
        ]"#;
        assert_eq!(patterns(text), ["it's", "a\tbAéA", r"\d", r"\d", "ab", "l\"1''\n2", "u", "ab"]);
    }

    #[test]
    fn a_malformed_entry_is_skipped() {
        let text = "rules = (('a', 'b'), 'text', 3, ('only',), ('c', 'd', {'k': 1}), (b'x', 'y'), \
                    (('a', 'b'), 'c'), ('e', None), ('f', 'g', None, 1e1))";
        assert_eq!(patterns(text), ["a", "e", "f"]);
        assert_eq!(patterns("rules = ('a', 'b'), ('c', 'd')"), ["a", "c"]);
        assert!(patterns("rules = []").is_empty());
    }

    #[test]
    fn a_file_without_a_list_says_so() {
        for text in ["", "x = 1", "rules: list = []", "rules += [('a', 'b')]", "  rules = []"] {
            assert!(problem(text).contains("no `substituicoes"), "{text}");
        }
        assert!(problem("rules = 'a'").contains("list of tuples"));
        assert!(problem("rules = ('a')").contains("list of tuples"));
    }

    #[test]
    fn a_mistake_is_reported_with_its_line() {
        for (text, line) in [
            ("\nrules = [\n('a', 'b'),\n('c' 3),\n]", 4),
            ("\nrules = [('a', 'b')", 2),
            ("rules = [\n('a, 'b'),\n]", 2),
            ("rules = open('x').read()", 1),
            ("rules = [\n(a, 'b')]", 2),
            ("rules = [\n('a', 'b')\n('c', 'd')]", 3),
            ("rules = [)", 1),
            ("rules = '''a\n", 1),
        ] {
            assert!(problem(text).contains(&format!("line {line}:")), "{text}: {}", problem(text));
        }
        assert!(parse(&format!("rules = {}{}", "[".repeat(5000), "]".repeat(5000)), "").is_err());
    }

    #[test]
    fn what_is_written_is_read_back() {
        let rules =
            parse("rules = [('it\\'s \"é\"\\n', '\\\\', 'cleanup', 2, 'en>pt')]", "").unwrap();
        let text = super::super::glossary::format_rules(&rules, "pt");
        assert_eq!(parse(&text, "").unwrap(), rules);
    }

    fn rule(pattern: &str, replacement: &str) -> Rule {
        let entry = json!([pattern, replacement]);
        Rule::from_entry(&entry, "pt").unwrap()
    }

    /// The file after `change` was made to its rules.
    fn changed(text: &str, change: impl FnOnce(&mut Vec<(Option<usize>, Rule)>)) -> String {
        let file = GlossaryFile::read(text).unwrap();
        let mut rules: Vec<_> =
            file.rules().cloned().enumerate().map(|(index, rule)| (Some(index), rule)).collect();
        change(&mut rules);
        file.with(&rules).unwrap()
    }

    const OWN: &str = "# meu\nescopo = 'pt'\nrules = [\n    # torres\n    ('rook', 'torre'),  # a \
                       torre\n    ('only',),\n    ('file', 'coluna'), ('rank', 'fileira')  # os \
                       dois\n]\nx = 1\n";

    #[test]
    fn a_file_that_does_not_change_stays_as_it_is() {
        for text in [OWN, TEMPLATE, "rules = ('a', 'b'), ('c', 'd')", "rules = []"] {
            assert_eq!(changed(text, |_| ()), text);
        }
        let windows = OWN.replace('\n', "\r\n");
        assert_eq!(changed(&windows, |_| ()), windows);
    }

    #[test]
    fn a_rule_changes_where_it_is() {
        let new = changed(OWN, |rules| rules[1].1.replacement = "col.".into());
        assert_eq!(new, OWN.replace("'coluna'", "'col.'"));
        let new = changed(OWN, |rules| {
            rules[2].1.scope = "es".into();
        });
        assert_eq!(new, OWN.replace("'fileira')", "'fileira', 'suggestion', 0, 'es')"));
    }

    #[test]
    fn a_rule_goes_with_its_line_and_its_comment() {
        let new = changed(OWN, |rules| drop(rules.remove(0)));
        assert_eq!(new, OWN.replace("    ('rook', 'torre'),  # a torre\n", ""));
        let new = changed(OWN, |rules| drop(rules.remove(1)));
        assert_eq!(new, OWN.replace("('file', 'coluna'),", ""));
        let new = changed(OWN, Vec::clear);
        assert!(new.contains("('only',)") && new.contains("# torres") && new.contains("x = 1"));
        assert_eq!(changed("rules = [('a', 'b')]", Vec::clear), "rules = []");
    }

    #[test]
    fn a_new_rule_goes_to_the_end_of_the_list() {
        let new = changed(OWN, |rules| rules.push((None, rule("knight", "cavalo"))));
        let end = "('rank', 'fileira'),  # os dois\n    ('knight', 'cavalo'),\n]\nx = 1\n";
        assert!(new.ends_with(end), "{new}");
        let add = |rules: &mut Vec<_>| {
            let own = |rule: Rule| Rule { scope: String::new(), ..rule };
            rules.push((None, own(rule("it's", "é"))));
        };
        for text in ["rules = []", "rules = [('a', 'b')]", "rules = [('a', 'b'),]", "rules = ()"] {
            let new = changed(text, add);
            assert_eq!(patterns(&new).last().unwrap(), "it's", "{new}");
        }
        // And while the last one is taken out.
        let new = changed("rules = [('a', 'b')]", |rules| {
            rules.clear();
            add(rules);
        });
        assert_eq!(patterns(&new), ["it's"]);
    }

    #[test]
    fn a_list_without_brackets_takes_no_new_rule() {
        let file = GlossaryFile::read("rules = ('a', 'b'), ('c', 'd')").unwrap();
        assert!(file.with(&[(None, rule("x", "y"))]).is_err());
        // What is left would be a rule, and not a list of them.
        let file = GlossaryFile::read("rules = (('a', 'b'), ('c', 'd'))").unwrap();
        let first = file.rules().next().unwrap().clone();
        assert!(file.with(&[(Some(0), first)]).is_ok());
    }
}
