//! The book as a file on disk.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fmt;
use std::fs::{self, File};
use std::io::{BufReader, Read};
use std::path::Path;
use std::sync::Arc;

use zip::ZipArchive;

use crate::{package, text};

pub(crate) const MIMETYPE: &str = "mimetype";
const ENCRYPTION: &str = "META-INF/encryption.xml";

/// What only hides a font from being copied out, which every reader undoes.
const FONT_ALGORITHMS: [&str; 2] =
    ["http://www.idpf.org/2008/embedding", "http://ns.adobe.com/pdf/enc#RC"];

#[derive(Debug)]
pub enum OpenError {
    /// The file cannot be read or is not an EPUB, and why.
    Unreadable(String),
    /// The content is protected against copying (DRM).
    Protected,
}

impl fmt::Display for OpenError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            OpenError::Unreadable(reason) => f.write_str(reason),
            OpenError::Protected => f.write_str("the book is protected by DRM"),
        }
    }
}

impl std::error::Error for OpenError {}

pub(crate) fn read(source: &Path) -> Result<BTreeMap<String, Vec<u8>>, OpenError> {
    let unreadable = |error: String| OpenError::Unreadable(error);
    let file = File::open(source).map_err(|error| unreadable(error.to_string()))?;
    let mut archive =
        ZipArchive::new(BufReader::new(file)).map_err(|error| unreadable(error.to_string()))?;
    let mut files = BTreeMap::new();
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index).map_err(|error| unreadable(error.to_string()))?;
        if entry.is_dir() {
            continue;
        }
        let path = entry.name().map_err(|error| unreadable(error.to_string()))?.replace('\\', "/");
        let mut data = Vec::new();
        entry.read_to_end(&mut data).map_err(|error| unreadable(format!("{path}: {error}")))?;
        files.insert(path, data);
    }
    if is_protected(&files) {
        return Err(OpenError::Protected);
    }
    Ok(files)
}

fn is_protected(files: &BTreeMap<String, Vec<u8>>) -> bool {
    let Some(source) = files.get(ENCRYPTION).and_then(|data| text::decode(data)) else {
        return false;
    };
    let Ok(document) = package::parse(&source) else { return false };
    package::elements(document.root_element(), "EncryptionMethod")
        .filter_map(|method| method.attribute("Algorithm"))
        .any(|algorithm| !FONT_ALGORITHMS.contains(&algorithm))
}

pub(crate) fn write(target: &Path, files: &[(String, Arc<[u8]>)]) -> Result<(), String> {
    let mut entries: Vec<(String, &[u8])> =
        files.iter().map(|(path, data)| (path.clone(), &**data)).collect();
    if !files.iter().any(|(path, _)| path == MIMETYPE) {
        entries.push((MIMETYPE.into(), b"application/epub+zip"));
    }
    let mut name = OsString::from(".");
    name.push(target.file_name().ok_or("no file name")?);
    name.push(format!(".{}.tmp", std::process::id()));
    let beside = target.with_file_name(name);
    let written = sigil_chess_io::archive::write_epub(&beside, &entries)
        .map_err(|error| error.to_string())
        .and_then(|()| fs::rename(&beside, target).map_err(|error| error.to_string()));
    if written.is_err() {
        // The failure to report is the one above.
        let _ = fs::remove_file(&beside);
    }
    written
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with_encryption(algorithm: &str) -> BTreeMap<String, Vec<u8>> {
        let xml = format!(
            "<encryption xmlns:e='http://www.w3.org/2001/04/xmlenc#'><e:EncryptedData>\
             <e:EncryptionMethod Algorithm='{algorithm}'/></e:EncryptedData></encryption>"
        );
        [(ENCRYPTION.to_string(), xml.into_bytes())].into()
    }

    #[test]
    fn hidden_fonts_are_no_protection() {
        assert!(!is_protected(&with_encryption(FONT_ALGORITHMS[0])));
        assert!(is_protected(&with_encryption("http://www.w3.org/2001/04/xmlenc#aes256-cbc")));
        assert!(!is_protected(&BTreeMap::new()));
    }

    #[test]
    fn what_is_not_an_archive_is_refused_with_a_reason() {
        let missing = read(Path::new("nao-existe.epub")).unwrap_err();
        let other = read(Path::new(file!()).file_name().unwrap().as_ref());
        assert!(!missing.to_string().is_empty() && other.is_err());
    }
}
