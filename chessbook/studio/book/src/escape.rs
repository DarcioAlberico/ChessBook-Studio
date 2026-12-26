//! How text is written in markup, and read from it.

use std::borrow::Cow;

/// The entities of the letters from U+00A0 to U+00FF, in their order.
const LATIN: &str = "nbsp iexcl cent pound curren yen brvbar sect uml copy ordf laquo not shy reg \
    macr deg plusmn sup2 sup3 acute micro para middot cedil sup1 ordm raquo frac14 frac12 frac34 \
    iquest Agrave Aacute Acirc Atilde Auml Aring AElig Ccedil Egrave Eacute Ecirc Euml Igrave \
    Iacute Icirc Iuml ETH Ntilde Ograve Oacute Ocirc Otilde Ouml times Oslash Ugrave Uacute Ucirc \
    Uuml Yacute THORN szlig agrave aacute acirc atilde auml aring aelig ccedil egrave eacute ecirc \
    euml igrave iacute icirc iuml eth ntilde ograve oacute ocirc otilde ouml divide oslash ugrave \
    uacute ucirc uuml yacute thorn yuml";

const OTHERS: [(&str, char); 26] = [
    ("amp", '&'),
    ("lt", '<'),
    ("gt", '>'),
    ("quot", '"'),
    ("apos", '\''),
    ("ndash", '–'),
    ("mdash", '—'),
    ("lsquo", '‘'),
    ("rsquo", '’'),
    ("sbquo", '‚'),
    ("ldquo", '“'),
    ("rdquo", '”'),
    ("bdquo", '„'),
    ("lsaquo", '‹'),
    ("rsaquo", '›'),
    ("hellip", '…'),
    ("bull", '•'),
    ("dagger", '†'),
    ("Dagger", '‡'),
    ("euro", '€'),
    ("trade", '™'),
    ("OElig", 'Œ'),
    ("oelig", 'œ'),
    ("ensp", '\u{2002}'),
    ("emsp", '\u{2003}'),
    ("thinsp", '\u{2009}'),
];

pub(crate) fn escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// Undoes [`escape`] and whatever else a book may have. What is not an escape
/// stays.
pub(crate) fn unescape(text: &str) -> Cow<'_, str> {
    if !text.contains('&') {
        return text.into();
    }
    let mut plain = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        plain.push_str(&rest[..at]);
        rest = &rest[at..];
        let end = rest.find(';').unwrap_or(0);
        let letter = letter(rest.get(1..end.max(1)).unwrap_or_default());
        plain.push(letter.unwrap_or('&'));
        rest = &rest[if letter.is_some() { end + 1 } else { 1 }..];
    }
    plain.push_str(rest);
    plain.into()
}

fn letter(name: &str) -> Option<char> {
    if let Some(code) = name.strip_prefix('#') {
        let code = match code.strip_prefix(['x', 'X']) {
            Some(code) => u32::from_str_radix(code, 16),
            None => code.parse(),
        };
        return char::from_u32(code.ok()?);
    }
    if let Some((_, letter)) = OTHERS.iter().find(|(other, _)| *other == name) {
        return Some(*letter);
    }
    let place = LATIN.split_whitespace().position(|other| other == name)?;
    char::from_u32(0xA0 + u32::try_from(place).ok()?)
}

/// `text` in lower case and without the marks of its letters, to put words in
/// order.
pub(crate) fn plain(text: &str) -> String {
    let bare = |letter: char| {
        let place = u32::from(letter).checked_sub(0xA0).and_then(|it| usize::try_from(it).ok());
        let name = place.filter(|it| *it >= 32).and_then(|it| LATIN.split_whitespace().nth(it));
        let marks = ["grave", "acute", "circ", "tilde", "uml", "ring", "cedil", "slash"];
        let letters = name.and_then(|name| marks.iter().find_map(|mark| name.strip_suffix(mark)));
        letters.and_then(|letters| letters.chars().next()).unwrap_or(letter)
    };
    text.to_lowercase().chars().map(bare).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_looks_like_an_escape_and_is_none_stays() {
        assert_eq!(unescape("a&b&;&#x41;&#zz;&nada;&"), "a&b&;A&#zz;&nada;&");
    }

    #[test]
    fn the_letters_with_names_are_read() {
        assert_eq!(unescape("&nbsp;cap&iacute;tulo &yuml;&divide;&mdash;"), "\u{A0}capítulo ÿ÷—");
        let text = "<a title=\"x & y\">";
        assert_eq!(unescape(&escape(text)), text);
    }

    #[test]
    fn letters_lose_their_marks_for_the_order_of_words() {
        assert_eq!(plain("Ação ÇÀ Ñandú × øl"), "acao ca nandu × ol");
    }
}
