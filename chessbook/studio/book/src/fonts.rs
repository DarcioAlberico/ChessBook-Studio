//! Fonts hidden from who would copy them out of the book: the start of the file
//! is mixed with a key made of the identifier of the book, and mixing it again
//! brings it back.

use std::collections::BTreeMap;

use sha1::{Digest, Sha1};

use crate::escape::escape;
use crate::package::{Package, elements, parse};
use crate::path;

/// How a font is hidden.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hiding {
    Adobe,
    Idpf,
}

impl Hiding {
    const ALL: [Hiding; 2] = [Hiding::Adobe, Hiding::Idpf];

    pub(crate) fn algorithm(self) -> &'static str {
        match self {
            Hiding::Adobe => "http://ns.adobe.com/pdf/enc#RC",
            Hiding::Idpf => "http://www.idpf.org/2008/embedding",
        }
    }

    pub(crate) fn named(algorithm: &str) -> Option<Hiding> {
        Hiding::ALL.into_iter().find(|hiding| hiding.algorithm() == algorithm)
    }

    /// The key, or `None` when the book has no identifier to make it of.
    pub(crate) fn key(self, package: &Package) -> Option<Vec<u8>> {
        match self {
            Hiding::Idpf => {
                let identifier: String =
                    package.identifier.chars().filter(|it| !" \t\r\n".contains(*it)).collect();
                (!identifier.is_empty()).then(|| Sha1::digest(identifier).to_vec())
            }
            Hiding::Adobe => {
                let digits = package.uuid.as_deref()?.as_bytes();
                let byte = |pair: &[u8]| u8::from_str_radix(str::from_utf8(pair).ok()?, 16).ok();
                digits.chunks(2).map(byte).collect()
            }
        }
    }

    /// Hides a font, or brings it back.
    pub(crate) fn mix(self, data: &mut [u8], key: &[u8]) {
        let length = match self {
            Hiding::Adobe => 1024,
            Hiding::Idpf => 1040,
        };
        for (byte, key) in data.iter_mut().take(length).zip(key.iter().cycle()) {
            *byte ^= key;
        }
    }
}

/// The digits of an identifier that is a UUID.
pub(crate) fn uuid(identifier: &str) -> Option<String> {
    let identifier = identifier.trim();
    let bare = match identifier.get(..9) {
        Some(start) if start.eq_ignore_ascii_case("urn:uuid:") => &identifier[9..],
        _ => identifier,
    };
    let digits = bare.replace('-', "");
    let is_uuid = digits.len() == 32 && digits.bytes().all(|digit| digit.is_ascii_hexdigit());
    is_uuid.then_some(digits)
}

/// The files `META-INF/encryption.xml` says are hidden, or `None` when it cannot
/// be read.
pub(crate) fn read(source: &str) -> Option<Vec<(String, Hiding)>> {
    let document = parse(source).ok()?;
    let hidden = elements(document.root_element(), "EncryptedData").map(|data| {
        let method = elements(data, "EncryptionMethod").next()?.attribute("Algorithm")?;
        let address = elements(data, "CipherReference").next()?.attribute("URI")?;
        // Some write it from the folder of this file and not from the root.
        let address = address.strip_prefix("../").unwrap_or(address);
        Some((path::resolve("", address)?, Hiding::named(method)?))
    });
    hidden.collect()
}

pub(crate) fn write(hidden: &BTreeMap<String, Hiding>) -> String {
    let mut source = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <encryption xmlns=\"urn:oasis:names:tc:opendocument:xmlns:container\" \
         xmlns:enc=\"http://www.w3.org/2001/04/xmlenc#\">\n",
    );
    for (path, hiding) in hidden {
        source.push_str(&format!(
            "  <enc:EncryptedData>\n    <enc:EncryptionMethod Algorithm=\"{}\"/>\n    \
             <enc:CipherData>\n      <enc:CipherReference URI=\"{}\"/>\n    </enc:CipherData>\n  \
             </enc:EncryptedData>\n",
            hiding.algorithm(),
            escape(&path::encode(path)),
        ));
    }
    source.push_str("</encryption>\n");
    source
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_key_is_made_of_the_identifier() {
        let package = Package {
            identifier: "a b\nc".into(),
            uuid: uuid(" urn:uuid:00112233-4455-6677-8899-aAbBcCdDeEfF "),
            ..Package::default()
        };
        // The SHA-1 of "abc", as in its standard.
        let key = Hiding::Idpf.key(&package).unwrap();
        assert_eq!((key.len(), &key[..4]), (20, &[0xa9, 0x99, 0x3e, 0x36][..]));
        let key = Hiding::Adobe.key(&package).unwrap();
        assert_eq!((key.len(), key[1], key[15]), (16, 0x11, 0xff));
        for hiding in Hiding::ALL {
            assert_eq!(hiding.key(&Package::default()), None);
        }
        assert_eq!(uuid("978-85-0000-000-0"), None);
    }

    #[test]
    fn only_the_start_of_a_font_is_hidden_and_it_comes_back() {
        for (hiding, length) in [(Hiding::Adobe, 1024), (Hiding::Idpf, 1040)] {
            let mut data = vec![0; 2000];
            hiding.mix(&mut data, &[1, 2, 3]);
            assert!(data[..length].iter().all(|byte| *byte != 0));
            assert!(data[length..].iter().all(|byte| *byte == 0));
            assert_eq!(data[..4], [1, 2, 3, 1]);
            hiding.mix(&mut data, &[1, 2, 3]);
            assert!(data.iter().all(|byte| *byte == 0));
        }
    }

    #[test]
    fn what_is_hidden_is_written_and_read_again() {
        let hidden = [("O/a é.ttf", Hiding::Adobe), ("b.otf", Hiding::Idpf)];
        let hidden = hidden.map(|(path, hiding)| (path.to_string(), hiding));
        assert_eq!(read(&write(&hidden.clone().into())).unwrap(), hidden);
        let other = write(&hidden.into()).replace("URI=\"b.otf", "URI=\"../b.otf");
        assert_eq!(read(&other).unwrap()[1].0, "b.otf");
        assert_eq!(read("<encryption>"), None);
        assert_eq!(read("<encryption><EncryptedData/></encryption>"), None);
    }
}
