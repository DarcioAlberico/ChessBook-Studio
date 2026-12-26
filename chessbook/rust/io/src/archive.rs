//! Writing a book's files as an EPUB.

use std::fs;
use std::io::{Cursor, Write};
use std::path::Path;

use sigil_chess::error::{Error, Result};
use zip::result::ZipError;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

const MIMETYPE: &str = "mimetype";

/// Writes `files`, the path of each in the book and its bytes, to `target`.
///
/// The format wants `mimetype` first and uncompressed. The rest goes in the
/// order of the paths and carries no date, so the same book gives the same
/// file.
pub fn write_epub(target: &Path, files: &[(String, &[u8])]) -> Result<()> {
    let mut files: Vec<_> = files.iter().collect();
    files.sort_by_key(|(path, _)| (path != MIMETYPE, path));
    if files.first().is_none_or(|(path, _)| path != MIMETYPE) {
        return Err(Error::value("the EPUB file map must contain mimetype"));
    }
    // Made whole before the target is touched: an error leaves an earlier
    // book as it was.
    let book = pack(&files).map_err(|error| match error {
        ZipError::Io(error) => error.into(),
        other => Error::value(other.to_string()),
    })?;
    if let Some(directory) = target.parent() {
        fs::create_dir_all(directory)?;
    }
    Ok(fs::write(target, book)?)
}

fn pack(files: &[&(String, &[u8])]) -> Result<Vec<u8>, ZipError> {
    let mut archive = ZipWriter::new(Cursor::new(Vec::new()));
    for (path, data) in files {
        let method =
            if path == MIMETYPE { CompressionMethod::Stored } else { CompressionMethod::Deflated };
        archive.start_file(path, SimpleFileOptions::default().compression_method(method))?;
        archive.write_all(data)?;
    }
    Ok(archive.finish()?.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_mimetype_is_where_readers_look_for_it() {
        let files = [("META-INF/a.xml", "<a/>"), ("mimetype", "application/epub+zip")];
        let files = files.map(|(path, data)| (path.to_string(), data.as_bytes()));
        let files: Vec<_> = files.iter().collect();
        let mut sorted = files.clone();
        sorted.reverse();
        let book = pack(&sorted).unwrap();
        assert_eq!(&book[..4], b"PK\x03\x04");
        assert_eq!(&book[30..58], b"mimetypeapplication/epub+zip");
        assert_eq!(book, pack(&sorted).unwrap());
    }

    #[test]
    fn a_book_without_a_mimetype_is_refused_and_nothing_is_written() {
        let target = std::env::temp_dir().join("sigil-chess-io-no-mimetype.epub");
        let error = write_epub(&target, &[("a".into(), b"x")]).unwrap_err();
        assert_eq!((error.kind, target.exists()), ("ValueError", false));
    }
}
