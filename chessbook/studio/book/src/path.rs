//! Paths inside the book, which are `/`-separated and start at its root.

/// The folder of `path` with its final `/`, or nothing at the root.
pub fn folder(path: &str) -> &str {
    path.rfind('/').map_or("", |at| &path[..=at])
}

pub fn name(path: &str) -> &str {
    path.rfind('/').map_or(path, |at| &path[at + 1..])
}

/// The file a link in `folder` leads to, or `None` when it leaves the book.
pub fn resolve(folder: &str, link: &str) -> Option<String> {
    let link = link.split(['#', '?']).next().unwrap_or_default();
    let scheme = link.split_once(':').is_some_and(|(scheme, _)| !scheme.contains('/'));
    if link.is_empty() || scheme || link.starts_with("//") {
        return None;
    }
    let from = if link.starts_with('/') { "" } else { folder };
    let link = decode(link);
    let mut parts: Vec<&str> = Vec::new();
    for part in from.split('/').chain(link.split('/')) {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            _ => parts.push(part),
        }
    }
    Some(parts.join("/"))
}

/// The way from a folder to a file, not yet as an address.
pub fn relative(folder: &str, path: &str) -> String {
    let mut from = folder.split_inclusive('/').peekable();
    let mut rest = path;
    while let Some(after) = from.peek().and_then(|part| rest.strip_prefix(part)) {
        rest = after;
        from.next();
    }
    "../".repeat(from.count()) + rest
}

/// `path` as the path of an address.
pub fn encode(path: &str) -> String {
    let mut encoded = String::with_capacity(path.len());
    for byte in path.bytes() {
        if byte.is_ascii_alphanumeric() || b"/-._~".contains(&byte) {
            encoded.push(byte.into());
        } else {
            encoded.push_str(&format!("%{byte:02X}"));
        }
    }
    encoded
}

/// Undoes [`encode`]. What is not an escape stays, and so does the whole when
/// the escapes are not UTF-8.
pub fn decode(path: &str) -> String {
    let bytes = path.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        let escape = (bytes[at] == b'%')
            .then(|| path.get(at + 1..at + 3))
            .flatten()
            .filter(|digits| digits.bytes().all(|digit| digit.is_ascii_hexdigit()))
            .and_then(|digits| u8::from_str_radix(digits, 16).ok());
        decoded.push(escape.unwrap_or(bytes[at]));
        at += if escape.is_some() { 3 } else { 1 };
    }
    String::from_utf8(decoded).unwrap_or_else(|_| path.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_link_is_followed_from_its_folder() {
        let to = |link| resolve("O/Texto/", link);
        assert_eq!(to("../Fig/a%20b.png#x").unwrap(), "O/Fig/a b.png");
        assert_eq!(to("./c.xhtml?q").unwrap(), "O/Texto/c.xhtml");
        assert_eq!(to("/raiz.css").unwrap(), "raiz.css");
        for outside in ["#nota", "http://a/b", "mailto:x", "//a/b", "../../../a"] {
            assert_eq!(to(outside), None, "{outside}");
        }
    }

    #[test]
    fn the_way_to_a_file_leads_to_it() {
        for (folder, path, way) in [
            ("O/Texto/", "O/Fig/a.png", "../Fig/a.png"),
            ("O/Texto/", "O/Texto/a.xhtml", "a.xhtml"),
            ("O/", "O/Texto/a.xhtml", "Texto/a.xhtml"),
            ("O/T/", "O/Texto/T/a", "../Texto/T/a"),
            ("a/b/", "c", "../../c"),
            ("", "a/b", "a/b"),
        ] {
            assert_eq!(relative(folder, path), way);
            assert_eq!(resolve(folder, way).unwrap(), path);
        }
    }

    #[test]
    fn an_escape_goes_and_comes_back() {
        let path = "Seção 1/100% + é#?.xhtml";
        assert_eq!(decode(&encode(path)), path);
        assert_eq!(decode("100%+%zz%é%ff"), "100%+%zz%é%ff");
    }

    #[test]
    fn a_path_is_split_at_its_last_folder() {
        assert_eq!((folder("a/b/c"), name("a/b/c")), ("a/b/", "c"));
        assert_eq!((folder("c"), name("c")), ("", "c"));
    }
}
