//! Positions in a chapter as it sits in the editor.
//!
//! The markup contract writes the position after a move, and the one a diagram
//! shows, in `data-fen`. These run on every arrow key, on the editor's own
//! UTF-16 buffer, and read no more of it than they have to.

use crate::render::xmltext::xml_escape;
use crate::translate::entities::unescape;

const QUOTE: u16 = b'"' as u16;

fn units(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

/// The last position written at or before the caret, or nothing where there is
/// none, or its quote is still open because someone is typing it.
pub fn fen_at(text: &[u16], caret: usize) -> Option<String> {
    let attribute = units("data-fen=\"");
    let last = caret.min(text.len().checked_sub(attribute.len())?);
    let start = (0..=last).rev().find(|&at| text[at..].starts_with(&attribute))?;
    let value = &text[start + attribute.len()..];
    let value = &value[..value.iter().position(|&unit| unit == QUOTE)?];
    Some(unescape(&String::from_utf16_lossy(value)).into_owned()).filter(|fen| !fen.is_empty())
}

/// Where the chapter first writes `fen`.
pub fn find_fen(text: &[u16], fen: &str) -> Option<usize> {
    let attribute = units(&format!("data-fen=\"{}\"", xml_escape(fen)));
    text.windows(attribute.len()).position(|window| window == attribute)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_caret_sees_the_last_position_before_it() {
        let text =
            units("é♞ <a data-fen=\"one\">x</a> <b data-fen=\"t&amp;wo\">y</b> data-fen=\"op");
        let at = |caret| fen_at(&text, caret);
        let first = find_fen(&text, "one").unwrap();
        assert_eq!(at(first - 1), None);
        assert_eq!(at(first).as_deref(), Some("one"));
        assert_eq!(at(find_fen(&text, "t&wo").unwrap() - 1).as_deref(), Some("one"));
        assert_eq!(at(find_fen(&text, "t&wo").unwrap() + 5).as_deref(), Some("t&wo"));
        assert_eq!(at(9999), None);
        assert_eq!((fen_at(&[], 0), fen_at(&units("data-fen=\"\""), 3)), (None, None));
    }

    #[test]
    fn a_position_is_found_whole() {
        let text = units("data-fen=\"8/8 w - - 0 10\" data-fen=\"8/8 w - - 0 1\"");
        assert_eq!(find_fen(&text, "8/8 w - - 0 1"), Some(26));
        assert_eq!((find_fen(&text, "9"), find_fen(&[], "9")), (None, None));
    }
}
