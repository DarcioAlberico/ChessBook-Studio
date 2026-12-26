//! The bytes of a text file and its text.

use encoding_rs::{Encoding, UTF_8, UTF_16BE, UTF_16LE};

/// The text with `\n` line ends, or `None` when the bytes are not text.
///
/// A byte order mark decides the encoding, then being valid UTF-8, then what
/// the file declares.
pub fn decode(data: &[u8]) -> Option<String> {
    let (encoding, data) = match Encoding::for_bom(data) {
        Some((encoding, mark)) => (encoding, &data[mark..]),
        None if data.starts_with(b"<\0") => (UTF_16LE, data),
        None if data.starts_with(b"\0<") => (UTF_16BE, data),
        None if std::str::from_utf8(data).is_ok() => (UTF_8, data),
        None => (declared(data)?, data),
    };
    let text = encoding.decode_without_bom_handling_and_without_replacement(data)?;
    Some(if text.contains('\r') {
        text.replace("\r\n", "\n").replace('\r', "\n")
    } else {
        text.into_owned()
    })
}

/// `text` in UTF-8, declared as such where it declared something else.
pub fn encode(text: &str) -> Vec<u8> {
    match declaration(text) {
        Some((start, end)) if !text[start..end].eq_ignore_ascii_case("utf-8") => {
            [&text[..start], "utf-8", &text[end..]].concat().into_bytes()
        }
        _ => text.as_bytes().to_vec(),
    }
}

fn declared(data: &[u8]) -> Option<&'static Encoding> {
    let head: String = data.iter().take(1024).map(|byte| char::from(*byte)).collect();
    let (start, end) = declaration(&head)?;
    Encoding::for_label(&head.as_bytes()[start..end])
}

/// Where an XML declaration or a style sheet's `@charset` names the encoding.
fn declaration(text: &str) -> Option<(usize, usize)> {
    let start = if text.starts_with("@charset ") {
        "@charset ".len()
    } else if text.starts_with("<?xml") {
        let head = &text[..text.find("?>")?];
        let after = head.find("encoding")? + "encoding".len();
        let equals = after + head[after..].find('=')? + 1;
        equals + head[equals..].find(['"', '\''])?
    } else {
        return None;
    };
    let quote = text[start..].chars().next().filter(|quote| "\"'".contains(*quote))?;
    let length = text[start + 1..].find(quote)?;
    Some((start + 1, start + 1 + length))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_encoding_is_read() {
        let text = "<?xml version='1.0' encoding='windows-1252'?><p>peão</p>";
        let (latin, _, _) = encoding_rs::WINDOWS_1252.encode(text);
        assert_eq!(decode(&latin).unwrap(), text);
        let wide: Vec<u8> = "<p>ã".encode_utf16().flat_map(u16::to_le_bytes).collect();
        assert_eq!(decode(&wide).unwrap(), "<p>ã");
        assert_eq!(decode(&[b"\xFF\xFE", &wide[..]].concat()).unwrap(), "<p>ã");
        assert_eq!(decode(b"\xEF\xBB\xBFa\r\nb\rc").unwrap(), "a\nb\nc");
        assert_eq!(decode(b"@charset \"latin1\";/*\xE9*/").unwrap(), "@charset \"latin1\";/*é*/");
        assert_eq!(decode(b"\xFF\xD8\xFF\xE0"), None);
    }

    #[test]
    fn what_is_written_says_it_is_utf_8() {
        let written = |text| String::from_utf8(encode(text)).unwrap();
        assert_eq!(
            written("<?xml version=\"1.0\" encoding=\"latin1\"?><p>ã</p>"),
            "<?xml version=\"1.0\" encoding=\"utf-8\"?><p>ã</p>"
        );
        assert_eq!(written("@charset 'latin1';"), "@charset 'utf-8';");
        for same in
            ["<?xml encoding='UTF-8'?>", "<?xml version='1.0'?>", "encoding='x'", "@charset"]
        {
            assert_eq!(written(same), same);
        }
    }
}
