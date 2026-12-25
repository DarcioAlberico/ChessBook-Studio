//! Working out how a PGN file is encoded, and decoding it.
//!
//! PGN in the wild is UTF-8, UTF-8 with a BOM, or an eight-bit export from old
//! Windows software. Player names are exactly where this goes wrong.

use std::sync::LazyLock;

use regex::Regex;

/// 0x80..=0xBF of Windows-1251; the rest is the alphabet in order.
const CP1251_HIGH: [u16; 64] = [
    0x0402, 0x0403, 0x201A, 0x0453, 0x201E, 0x2026, 0x2020, 0x2021, 0x20AC, 0x2030, 0x0409, 0x2039,
    0x040A, 0x040C, 0x040B, 0x040F, 0x0452, 0x2018, 0x2019, 0x201C, 0x201D, 0x2022, 0x2013, 0x2014,
    0xFFFD, 0x2122, 0x0459, 0x203A, 0x045A, 0x045C, 0x045B, 0x045F, 0x00A0, 0x040E, 0x045E, 0x0408,
    0x00A4, 0x0490, 0x00A6, 0x00A7, 0x0401, 0x00A9, 0x0404, 0x00AB, 0x00AC, 0x00AD, 0x00AE, 0x0407,
    0x00B0, 0x00B1, 0x0406, 0x0456, 0x0491, 0x00B5, 0x00B6, 0x00B7, 0x0451, 0x2116, 0x0454, 0x00BB,
    0x0458, 0x0405, 0x0455, 0x0457,
];

/// 0x80..=0x9F of Windows-1252; the rest is Latin-1.
const CP1252_HIGH: [u16; 32] = [
    0x20AC, 0xFFFD, 0x201A, 0x0192, 0x201E, 0x2026, 0x2020, 0x2021, 0x02C6, 0x2030, 0x0160, 0x2039,
    0x0152, 0xFFFD, 0x017D, 0xFFFD, 0xFFFD, 0x2018, 0x2019, 0x201C, 0x201D, 0x2022, 0x2013, 0x2014,
    0x02DC, 0x2122, 0x0161, 0x203A, 0x0153, 0xFFFD, 0x017E, 0x0178,
];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Encoding {
    Utf8,
    Utf8Bom,
    Utf16,
    Cp1251,
    Cp1252,
}

impl Encoding {
    pub fn name(self) -> &'static str {
        match self {
            Encoding::Utf8 => "utf-8",
            Encoding::Utf8Bom => "utf-8-sig",
            Encoding::Utf16 => "utf-16",
            Encoding::Cp1251 => "cp1251",
            Encoding::Cp1252 => "cp1252",
        }
    }

    pub fn decode(self, data: &[u8]) -> String {
        match self {
            Encoding::Utf8 => String::from_utf8_lossy(data).into_owned(),
            Encoding::Utf8Bom => {
                let body = data.strip_prefix(b"\xef\xbb\xbf").unwrap_or(data);
                String::from_utf8_lossy(body).into_owned()
            }
            Encoding::Utf16 => utf16(data),
            Encoding::Cp1251 => data.iter().map(|&byte| cp1251(byte)).collect(),
            Encoding::Cp1252 => data.iter().map(|&byte| cp1252(byte)).collect(),
        }
    }
}

fn from_table(code: u16) -> char {
    char::from_u32(u32::from(code)).unwrap_or(char::REPLACEMENT_CHARACTER)
}

pub fn cp1251(byte: u8) -> char {
    match byte {
        0..=0x7f => byte as char,
        0x80..=0xbf => from_table(CP1251_HIGH[usize::from(byte - 0x80)]),
        _ => from_table(0x0410 + u16::from(byte - 0xc0)),
    }
}

fn cp1252(byte: u8) -> char {
    match byte {
        0x80..=0x9f => from_table(CP1252_HIGH[usize::from(byte - 0x80)]),
        _ => byte as char,
    }
}

fn utf16(data: &[u8]) -> String {
    let little = !data.starts_with(b"\xfe\xff");
    let has_mark = data.starts_with(b"\xff\xfe") || !little;
    let (pairs, rest) = data[if has_mark { 2 } else { 0 }..].as_chunks::<2>();
    let units = pairs
        .iter()
        .map(|&pair| if little { u16::from_le_bytes(pair) } else { u16::from_be_bytes(pair) });
    let mut text: String =
        char::decode_utf16(units).map(|unit| unit.unwrap_or(char::REPLACEMENT_CHARACTER)).collect();
    if !rest.is_empty() {
        text.push(char::REPLACEMENT_CHARACTER);
    }
    text
}

/// Byte-order marks win outright, then valid UTF-8, which is almost never
/// accidental. The fallback is what ChessBase wrote on Windows; it decodes
/// every byte, so nothing is lost outright.
pub fn detect(data: &[u8]) -> Encoding {
    if data.starts_with(b"\xef\xbb\xbf") {
        Encoding::Utf8Bom
    } else if data.starts_with(b"\xff\xfe") || data.starts_with(b"\xfe\xff") {
        Encoding::Utf16
    } else if std::str::from_utf8(data).is_ok() {
        Encoding::Utf8
    } else if reads_as_cyrillic(data) {
        Encoding::Cp1251
    } else {
        Encoding::Cp1252
    }
}

/// True when the bytes, read as Windows-1251, are made of Russian words.
///
/// Counting Cyrillic letters cannot decide this: every accented letter of a
/// Western file is one in CP1251. Where they sit does. An accented letter lands
/// inside a Latin word, while Russian words are Cyrillic from end to end.
/// One-letter words say nothing either way.
fn reads_as_cyrillic(data: &[u8]) -> bool {
    static WORD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[^\W\d_]+").unwrap());
    let text = Encoding::Cp1251.decode(data);
    let (mut russian, mut mixed) = (0, 0);
    for word in WORD.find_iter(&text) {
        let letters = word.as_str().chars().count();
        let cyrillic =
            word.as_str().chars().filter(|c| ('\u{400}'..='\u{52f}').contains(c)).count();
        if letters < 2 || cyrillic == 0 {
            continue;
        }
        if cyrillic == letters {
            russian += 1;
        } else {
            mixed += 1;
        }
    }
    russian > mixed
}
