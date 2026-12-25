//! Text on its way into XHTML, SVG or the package document.
//!
//! One escape for the whole crate: every value that came out of somebody's PGN
//! passes through here.

/// Escapes text for element content or a double-quoted attribute.
///
/// What XML 1.0 cannot carry at all is dropped. PGN files do contain such
/// characters -- a DOS end-of-file mark in a comment is enough -- and one of
/// them stops a whole chapter from parsing.
pub fn xml_escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '\0'..='\x08' | '\x0b' | '\x0c' | '\x0e'..='\x1f' | '\u{fffe}' | '\u{ffff}' => {}
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            _ => out.push(c),
        }
    }
    out
}
