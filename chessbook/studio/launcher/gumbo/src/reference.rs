//! Character references: `&amp;`, `&#38;`, `&#x26;`.

use crate::entities::ENTITIES;
use crate::input::{ErrorKind, Input, REPLACEMENT, is_forbidden};

/// The characters that a reference stands for, if it is one, and whether it is
/// written as it should.
pub struct Reference {
    pub characters: Option<(char, Option<char>)>,
    pub is_correct: bool,
}

impl Reference {
    fn none(is_correct: bool) -> Self {
        Reference { characters: None, is_correct }
    }
}

/// Reads a reference. The input is at the `&`, and stays there when what
/// follows is not a reference; otherwise it goes to what comes after it.
pub fn read(input: &mut Input, ends_value: char, is_in_attribute: bool) -> Reference {
    input.mark();
    input.next();
    match input.current {
        Some('#') => numeric(input),
        Some(character) if character == ends_value => {
            input.reset();
            Reference::none(true)
        }
        None | Some('\t' | '\n' | '\x0c' | ' ' | '<' | '&') => {
            input.reset();
            Reference::none(true)
        }
        Some(_) => named(input, is_in_attribute),
    }
}

/// What the numbers of Windows-1252, and two more, stand for.
fn replaced(code: u32) -> Option<char> {
    const FROM_128: [char; 32] = [
        '\u{20ac}', '\u{81}', '\u{201a}', '\u{192}', '\u{201e}', '\u{2026}', '\u{2020}',
        '\u{2021}', '\u{2c6}', '\u{2030}', '\u{160}', '\u{2039}', '\u{152}', '\u{8d}', '\u{17d}',
        '\u{8f}', '\u{90}', '\u{2018}', '\u{2019}', '\u{201c}', '\u{201d}', '\u{2022}', '\u{2013}',
        '\u{2014}', '\u{2dc}', '\u{2122}', '\u{161}', '\u{203a}', '\u{153}', '\u{9d}', '\u{17e}',
        '\u{178}',
    ];
    match code {
        0 => Some(REPLACEMENT),
        0x0d => Some('\r'),
        0x80..=0x9f => Some(FROM_128[code as usize - 0x80]),
        _ => None,
    }
}

fn numeric(input: &mut Input) -> Reference {
    input.next();
    let mut radix = 10;
    if let Some('x' | 'X') = input.current {
        radix = 16;
        input.next();
    }
    let digit = |input: &Input| input.current.and_then(|character| character.to_digit(radix));
    let Some(mut next) = digit(input) else {
        input.error_at_mark(ErrorKind::NumericReferenceWithoutDigits);
        input.reset();
        return Reference::none(false);
    };
    let mut code = 0;
    loop {
        if code <= 0x10ffff {
            code = code * radix + next;
        }
        input.next();
        match digit(input) {
            Some(digit) => next = digit,
            None => break,
        }
    }
    let mut is_correct = true;
    if input.current == Some(';') {
        input.next();
    } else {
        input.error_at_mark(ErrorKind::NumericReferenceWithoutSemicolon);
        is_correct = false;
    }
    let wrong = replaced(code).or_else(|| match char::from_u32(code) {
        None => Some(REPLACEMENT),
        Some(character) => is_forbidden(character).then_some(character),
    });
    if wrong.is_some() {
        input.error_at_mark(ErrorKind::NumericReferenceInvalid);
        is_correct = false;
    }
    let character = wrong.or(char::from_u32(code)).unwrap_or(REPLACEMENT);
    Reference { characters: Some((character, None)), is_correct }
}

/// The longest name that begins this text.
fn longest(text: &[u8]) -> Option<&'static (&'static str, char, Option<char>)> {
    let mut candidates = ENTITIES;
    let mut found = None;
    for (index, &byte) in text.iter().enumerate() {
        // All of them begin with what was read until now, and they are in order.
        let letter = |entry: &(&str, char, Option<char>)| entry.0.as_bytes().get(index).copied();
        let first = candidates.partition_point(|entry| letter(entry) < Some(byte));
        let after = candidates.partition_point(|entry| letter(entry) <= Some(byte));
        candidates = &candidates[first..after];
        match candidates.first() {
            None => break,
            Some(entry) if entry.0.len() == index + 1 => found = Some(entry),
            Some(_) => {}
        }
    }
    found
}

fn named(input: &mut Input, is_in_attribute: bool) -> Reference {
    let bytes = input.bytes;
    let text = &bytes[input.at..];
    let Some(&(name, first, second)) = longest(text) else {
        while input.current.is_some_and(|character| character.is_ascii_alphanumeric()) {
            input.next();
        }
        let is_invalid = input.current == Some(';');
        if is_invalid {
            input.error_at_mark(ErrorKind::NamedReferenceInvalid);
        }
        input.reset();
        return Reference::none(!is_invalid);
    };
    let is_correct = name.ends_with(';');
    if !is_correct {
        let next = text.get(name.len());
        if is_in_attribute && next.is_some_and(|&byte| byte == b'=' || byte.is_ascii_alphanumeric())
        {
            // An address such as `?a=1&copy=2`, and not a reference.
            input.reset();
            return Reference::none(true);
        }
        input.error_at_mark(ErrorKind::NamedReferenceWithoutSemicolon);
    }
    input.consume(name.as_bytes(), true);
    Reference { characters: Some((first, second)), is_correct }
}
