//! The lists of entries Sigil keeps in its `.ini` files, as Qt writes them.

use std::collections::HashMap;
use std::fmt::Write as _;

/// An entry: its values by their names.
pub type Values = HashMap<String, String>;

/// The entries of a section, in their order.
pub fn read(text: &str, section: &str) -> Vec<Values> {
    let mut entries: HashMap<usize, Values> = HashMap::new();
    let mut size = 0;
    for (line, _) in lines(text).filter(|(_, own)| *own == section) {
        let Some((key, value)) = line.split_once('=') else { continue };
        if key.trim() == "size" {
            size = value.trim().parse().unwrap_or(size);
        } else if let Some((number, name)) = key.trim().split_once('\\')
            && let Ok(number) = number.parse()
        {
            entries
                .entry(number)
                .or_default()
                .insert(name.to_string(), plain(value.trim_matches([' ', '\t'])));
        }
    }
    (1..=size.min(entries.keys().max().copied().unwrap_or(0)))
        .filter_map(|number| entries.remove(&number))
        .collect()
}

/// One value of a section.
pub fn value(text: &str, section: &str, name: &str) -> Option<String> {
    lines(text).filter(|(_, own)| *own == section).find_map(|(line, _)| {
        let (key, value) = line.split_once('=')?;
        (key.trim() == name).then(|| plain(value.trim()))
    })
}

/// A list of texts with a name of its own, in whatever section it is.
pub fn list(text: &str, name: &str) -> Vec<String> {
    let line = lines(text).find_map(|(line, _)| {
        let (key, value) = line.split_once('=')?;
        (key.trim() == name).then_some(value)
    });
    let mut items = vec![String::new()];
    let (mut is_quoted, mut is_escaped) = (false, false);
    for letter in line.unwrap_or_default().chars() {
        if letter == ',' && !is_quoted {
            items.push(String::new());
            continue;
        }
        is_quoted ^= letter == '"' && !is_escaped;
        is_escaped = letter == '\\' && !is_escaped;
        if let Some(item) = items.last_mut() {
            item.push(letter);
        }
    }
    items.iter().map(|item| plain(item.trim())).collect()
}

/// `text` with these for the entries of a section. The other sections stay.
pub fn write(text: &str, section: &str, entries: &[Vec<(&str, &str)>]) -> String {
    let mut new = String::new();
    for (line, _) in lines(text).filter(|(_, own)| *own != section && !own.is_empty()) {
        new.push_str(line);
        new.push('\n');
    }
    if !new.is_empty() {
        new.push('\n');
    }
    let _ = write!(new, "[{section}]\nsize={}\n", entries.len());
    for (index, entry) in entries.iter().enumerate() {
        for (name, value) in entry {
            let _ = writeln!(new, "{}\\{name}={}", index + 1, coded(value));
        }
    }
    new
}

/// A section with nothing but a list of texts, as [`list`] reads it.
pub fn write_list(section: &str, name: &str, items: &[String]) -> String {
    let items: Vec<String> = items.iter().map(|item| coded(item)).collect();
    format!("[{section}]\n{name}={}\n", items.join(", "))
}

/// The lines that say something, with the section each is in.
fn lines(text: &str) -> impl Iterator<Item = (&str, &str)> {
    let mut section = "";
    text.trim_start_matches('\u{FEFF}').lines().filter_map(move |line| {
        let bare = line.trim();
        if let Some(name) = bare.strip_prefix('[').and_then(|name| name.strip_suffix(']')) {
            section = name;
        }
        (!bare.is_empty() && !bare.starts_with(';')).then_some((line, section))
    })
}

/// The signs with a letter of their own after a backslash.
const SIGNS: [(char, char); 10] = [
    ('0', '\0'),
    ('a', '\u{7}'),
    ('b', '\u{8}'),
    ('f', '\u{c}'),
    ('n', '\n'),
    ('r', '\r'),
    ('t', '\t'),
    ('v', '\u{b}'),
    ('"', '"'),
    ('\\', '\\'),
];

fn plain(value: &str) -> String {
    let mut plain = String::with_capacity(value.len());
    let mut units: Vec<u16> = Vec::new();
    let mut letters = value.chars().peekable();
    let settle = |units: &mut Vec<u16>, plain: &mut String| {
        plain.extend(char::decode_utf16(units.drain(..)).filter_map(Result::ok));
    };
    while let Some(letter) = letters.next() {
        if letter == '\\' {
            let sign = letters.next();
            if sign == Some('x') {
                let mut code = 0u32;
                while let Some(digit) = letters.peek().and_then(|digit| digit.to_digit(16)) {
                    code = code.wrapping_mul(16).wrapping_add(digit);
                    letters.next();
                }
                // A letter out of the basic plane is in two halves.
                units.push((code & 0xFFFF) as u16);
                continue;
            }
            settle(&mut units, &mut plain);
            plain.extend(SIGNS.iter().find(|(name, _)| Some(*name) == sign).map(|(_, it)| it));
        } else {
            settle(&mut units, &mut plain);
            if letter != '"' {
                plain.push(letter);
            }
        }
    }
    settle(&mut units, &mut plain);
    // "@" begins what is no text, and is doubled in what is.
    match plain.strip_prefix('@') {
        Some(rest) if rest.starts_with('@') => rest.to_string(),
        _ => plain,
    }
}

fn coded(value: &str) -> String {
    let mut coded = String::with_capacity(value.len() + 2);
    if value.starts_with('@') {
        coded.push('@');
    }
    let mut was_code = false;
    for letter in value.chars() {
        let sign = SIGNS.iter().find(|(_, sign)| *sign == letter);
        if let Some((name, _)) = sign.filter(|_| letter != '\0') {
            coded.push('\\');
            coded.push(*name);
            was_code = false;
        } else if letter < ' ' || was_code && letter.is_ascii_hexdigit() {
            // A digit after a code would be taken for part of it.
            let _ = write!(coded, "\\x{:x}", u32::from(letter));
            was_code = true;
        } else {
            coded.push(letter);
            was_code = false;
        }
    }
    let is_quoted =
        coded.contains([';', ',', '=']) || coded.starts_with(' ') || coded.ends_with(' ');
    if is_quoted { format!("\"{coded}\"") } else { coded }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_list_of_texts_is_read_as_qt_writes_it() {
        let text = "[a]\nx=1\n[b]\nnomes=, Um, \"Dois, tr\\xeas\", ";
        assert_eq!(list(text, "nomes"), ["", "Um", "Dois, três", ""]);
        assert_eq!(list(text, "nada"), [""]);
    }

    #[test]
    fn the_entries_come_back_as_they_went() {
        let texts = [
            "<p>\\1</p>",
            " a, b; c=\"d\"\n\t",
            "@Invalid()",
            "",
            "\u{2002}\u{1F600}é",
            "\u{1}f",
            "\0a1",
            "C:\\x41",
        ];
        let entries: Vec<_> =
            texts.iter().map(|text| vec![("Name", "a/b"), ("Text", text)]).collect();
        let written = write("", "clips", &entries);
        let read = read(&written, "clips");
        let back: Vec<_> = read.iter().map(|values| values["Text"].as_str()).collect();
        assert_eq!(back, texts);
        assert_eq!(read[0]["Name"], "a/b");
    }

    #[test]
    fn what_qt_writes_is_read() {
        let text = "[outra]\r\nx=1\r\n\r\n[clips]\r\n1\\Name=Um/dois\r\n\
            1\\Text=\"<a href=\\\"x\\\">\\\\1</a>\\n\"\r\n2\\Name=\\x201cz\\xd83d\\xde00\r\n\
            3\\Name=fora\r\nsize=2\r\n";
        let entries = read(text, "clips");
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0]["Text"], "<a href=\"x\">\\1</a>\n");
        assert_eq!(entries[1]["Name"], "\u{201c}z\u{1F600}");
        assert!(!entries[1].contains_key("Text"));
        // The other section stays.
        let new = write(text, "clips", &[vec![("Name", "a")]]);
        assert_eq!(new, "[outra]\nx=1\n\n[clips]\nsize=1\n1\\Name=a\n");
        assert_eq!(write(&new, "clips", &[vec![("Name", "a")]]), new);
    }
}
