//! Reversible protection for PGN headers during online translation.
//!
//! This is obfuscation, not encryption: it keeps a service from rewriting the
//! names in a book, and the book can still be finalized afterwards.

use std::collections::BTreeMap;
use std::sync::LazyLock;

use regex::Regex;

use super::sentinel::ascii_digits;
use crate::base64;
use crate::core::game::Game;
use crate::json::{Dump, Value, json};
use crate::pystr;
use crate::regexes::compile;

const HEADER: &str = "CBH2_";
/// Headers were in Base64 once, which services damaged.
const LEGACY_HEADER: &str = "CBH1_";
const SNAPSHOT: &str = "CBS2_";

/// `text` as digits a translator leaves alone, with its length and checksum.
fn pack(marker: &str, text: &str) -> String {
    let codes: Vec<String> = text.chars().map(|c| (c as u32).to_string()).collect();
    format!("{marker}{}_{}_{}", codes.len(), crc32(text.as_bytes()), codes.join("_"))
}

/// The text `pack` was given, or `None` when the token was damaged.
fn unpack(token: &str) -> Option<String> {
    let number = |digits: &str| pystr::int(&ascii_digits(digits));
    let mut parts = token.splitn(3, '_');
    let (length, checksum) = (number(parts.next()?)?, number(parts.next()?)?);
    let codes = parts.next()?.split('_').filter(|code| !code.is_empty());
    let text: String = codes
        .map(|code| u32::try_from(number(code)?).ok().and_then(char::from_u32))
        .collect::<Option<_>>()?;
    let intact = usize::try_from(length) == Ok(pystr::len(&text))
        && checksum == i64::from(crc32(text.as_bytes()));
    intact.then_some(text)
}

/// The checksum of zlib and PNG.
fn crc32(data: &[u8]) -> u32 {
    !data.iter().fold(!0u32, |crc, &byte| {
        (0..8).fold(crc ^ u32::from(byte), |crc, _| {
            if crc & 1 == 1 { crc >> 1 ^ 0xedb8_8320 } else { crc >> 1 }
        })
    })
}

pub fn encode_header(value: &str) -> String {
    pack(HEADER, value)
}

/// Decodes a protected value. Ordinary text, and a token a translator or an
/// editor has touched, come back as they are: never destroy what is visible.
pub fn decode_header(value: &str) -> String {
    let decoded = if let Some(token) = value.strip_prefix(HEADER) {
        unpack(token)
    } else {
        value.strip_prefix(LEGACY_HEADER).and_then(decode_legacy)
    };
    decoded.unwrap_or_else(|| value.into())
}

/// A service can leave a partial token, or join two; those may still decode to
/// something. Only what encodes back to the same token is ours, and control
/// characters must not reach the XHTML.
fn decode_legacy(encoded: &str) -> Option<String> {
    let url_safe = |text: &str| text.replace('+', "-").replace('/', "_");
    let standard = encoded.replace('-', "+").replace('_', "/");
    let padding = "=".repeat(encoded.len().wrapping_neg() % 4);
    let text = String::from_utf8(base64::decode(&(standard + &padding)).ok()?).ok()?;
    let canonical = url_safe(base64::encode(text.as_bytes()).trim_end_matches('='));
    (canonical == encoded && !text.chars().any(|c| c < ' ')).then_some(text)
}

fn with_headers(game: &Game, change: impl Fn(&str) -> String) -> Game {
    let mut copy = game.clone();
    copy.headers.values_mut().for_each(|value| *value = change(value));
    copy
}

/// A copy whose header values cannot be translated by accident.
pub fn protect_game(game: &Game) -> Game {
    with_headers(
        game,
        |value| {
            if value.starts_with(HEADER) { value.into() } else { encode_header(value) }
        },
    )
}

/// A copy with any protected header value restored.
pub fn restore_game(game: &Game) -> Game {
    with_headers(game, decode_header)
}

/// Encodes the headers and the starting FEN in ASCII digits.
pub fn encode_snapshot(game: &Game) -> String {
    let headers: BTreeMap<_, _> = restore_game(game).headers.into_iter().collect();
    let payload = json!({"headers": headers, "start_fen": game.start_fen});
    pack(SNAPSHOT, &Dump { compact: true, ..Dump::default() }.write(&payload))
}

/// Checks and decodes a snapshot: `{"headers": {...}, "start_fen": ...}`.
pub fn decode_snapshot(token: &str) -> Option<Value> {
    let payload = unpack(token.strip_prefix(SNAPSHOT)?)?;
    let snapshot: Value = serde_json::from_str(&payload).ok()?;
    snapshot.get("headers").is_some_and(Value::is_object).then_some(snapshot)
}

/// A hidden, translator-resistant backup of a game's metadata, as SVG.
pub fn snapshot_svg(game: &Game) -> String {
    format!(
        "<h5 class=\"code\" aria-hidden=\"true\" style=\"display:none\">\
         <svg xmlns=\"http://www.w3.org/2000/svg\" width=\"0\" height=\"0\" \
         viewBox=\"0 0 1 1\"><metadata id=\"chessbook-snapshot\">{}</metadata></svg></h5>",
        encode_snapshot(game)
    )
}

/// The undamaged snapshots of an XHTML document.
pub fn extract_snapshots(text: &str) -> Vec<Value> {
    static METADATA: LazyLock<Regex> = LazyLock::new(|| {
        compile(concat!(
            r#"(?i)<metadata[^>]*id=["']chessbook-snapshot["'][^>]*>"#,
            "(CBS2_[0-9_]+)</metadata>"
        ))
    });
    METADATA.captures_iter(text).filter_map(|found| decode_snapshot(&found[1])).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_header_survives_and_a_damaged_one_is_left_alone() {
        let value = "Yusupov — Português / ção";
        assert_eq!(encode_header("Aé"), "CBH2_2_3250888996_65_233");
        assert_eq!(decode_header(&encode_header(value)), value);
        assert_eq!(decode_header("CBH1_TGnDp8OjbyAx"), "Lição 1");
        for damaged in
            ["CBH2_", "CBH2_x_1_65", "CBH2_1_1_65", "CBH2_1_1_99999999999", "CBH1_é", "CBH1_AQ"]
        {
            assert_eq!(decode_header(damaged), damaged);
        }
    }

    #[test]
    fn a_snapshot_is_found_in_the_book() {
        let mut game = Game::default();
        game.headers.insert("White".into(), "A & B".into());
        game.headers.insert("Event".into(), "Lição".into());
        let expected = json!({"headers": {"Event": "Lição", "White": "A & B"}, "start_fen": null});
        assert_eq!(extract_snapshots(&snapshot_svg(&protect_game(&game))), [expected]);
    }
}
