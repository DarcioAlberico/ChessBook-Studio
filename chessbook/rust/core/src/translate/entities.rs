//! Character references, read as `html.unescape` reads them.

use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::LazyLock;

/// The names HTML5 defines, with their characters. Some work without the
/// closing semicolon, and are listed both ways.
static NAMES: LazyLock<HashMap<&str, String>> = LazyLock::new(|| {
    let characters = |codes: &str| -> String {
        let codes = codes.split(' ').filter_map(|code| u32::from_str_radix(code, 16).ok());
        codes.filter_map(char::from_u32).collect()
    };
    include_str!("html5_entities.txt")
        .lines()
        .filter_map(|line| line.split_once(' '))
        .map(|(name, codes)| (name, characters(codes)))
        .collect()
});

/// What a numeric reference from 0x80 to 0x9f means on the web: Windows-1252.
const WINDOWS_1252: [char; 32] = [
    '€', '\u{81}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{8d}', 'Ž', '\u{8f}',
    '\u{90}', '‘', '’', '“', '”', '•', '–', '—', '\u{2dc}', '™', 'š', '›', 'œ', '\u{9d}', 'ž', 'Ÿ',
];

/// The longest name a reference may have.
const NAME_LIMIT: usize = 32;

/// `html.escape(text, quote=False)`.
pub fn escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

pub fn unescape(text: &str) -> Cow<'_, str> {
    if !text.contains('&') {
        return Cow::Borrowed(text);
    }
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        rest = &rest[at + 1..];
        let used = match rest.strip_prefix('#') {
            Some(digits) => numeric(digits, &mut out).map(|used| used + 1),
            None => named(rest, &mut out),
        };
        match used {
            Some(used) => rest = &rest[used..],
            None => out.push('&'),
        }
    }
    out.push_str(rest);
    Cow::Owned(out)
}

/// Writes the character of a reference whose digits start `text`; returns how
/// much of `text` belongs to it.
fn numeric(text: &str, out: &mut String) -> Option<usize> {
    let (prefix, radix) = if text.starts_with(['x', 'X']) { (1, 16) } else { (0, 10) };
    let digits = text[prefix..].bytes().take_while(|c| char::from(*c).is_digit(radix)).count();
    if digits == 0 {
        return None;
    }
    let end = prefix + digits;
    let code = text[prefix..end]
        .chars()
        .filter_map(|c| c.to_digit(radix))
        .fold(0u32, |code, c| code.saturating_mul(radix).saturating_add(c));
    match code {
        0 => out.push('\u{fffd}'),
        0x0d => out.push('\r'),
        0x80..=0x9f => out.push(WINDOWS_1252[code as usize - 0x80]),
        0x01..=0x08 | 0x0b | 0x0e..=0x1f | 0x7f | 0xfdd0..=0xfdef => {}
        _ if code <= 0x10_ffff && code & 0xfffe == 0xfffe => {}
        _ => out.push(char::from_u32(code).unwrap_or('\u{fffd}')),
    }
    Some(end + usize::from(text[end..].starts_with(';')))
}

/// As `numeric`, for a reference by name: the longest known name counts, and
/// what follows it stays as text.
fn named(text: &str, out: &mut String) -> Option<usize> {
    let ends_name = |c| matches!(c, '\t' | '\n' | '\x0c' | ' ' | '<' | '&' | '#' | ';');
    let name = text.find(ends_name).map_or(text, |end| &text[..end]);
    let end = name.char_indices().nth(NAME_LIMIT).map_or(name.len(), |(at, _)| at);
    let whole = end + usize::from(end > 0 && text[end..].starts_with(';'));
    // One letter is never a name, not even with a semicolon.
    let known = (2..=whole)
        .rev()
        .filter_map(|end| text.get(..end))
        .find_map(|name| NAMES.get(name).map(|characters| (name.len(), characters)));
    let (used, characters) = known?;
    out.push_str(characters);
    Some(used)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn references_are_read_as_browsers_read_them() {
        for (text, expected) in [
            ("a &amp; b &lt; c", "a & b < c"),
            ("&notit; &amp &nosuch; & &;", "¬it; & &nosuch; & &;"),
            ("&#8201;&#x2009;&#X2009", "\u{2009}\u{2009}\u{2009}"),
            ("&#0;&#x80;&#xd800;&#1;&#99999999999;&#;", "\u{fffd}€\u{fffd}\u{fffd}&#;"),
            ("&NotEqualTilde;", "\u{2242}\u{338}"),
        ] {
            assert_eq!(unescape(text), expected, "{text}");
        }
    }
}
