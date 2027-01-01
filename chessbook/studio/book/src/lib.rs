//! An open EPUB: its files, what its package document says of them, and how it
//! is read and saved.
//!
//! A file nobody edited is saved with the bytes it came with, whether or not
//! the package document lists it.
//!
//! Copyright (C) 2026 ChessBook Studio contributors.
//! Licensed under the GNU General Public License v3 or later.

mod archive;
mod attach;
mod built;
mod check;
pub mod contents;
mod create;
mod diff;
mod escape;
mod files;
mod fonts;
pub mod format;
mod git;
pub mod history;
mod import;
mod index;
mod kind;
mod layout;
mod lexicon;
mod links;
mod made;
pub mod markup;
mod mend;
pub mod metadata;
mod opf;
mod package;
pub mod path;
pub mod plugin;
mod report;
mod sections;
mod selector;
mod semantics;
mod sheet;
mod standard;
mod style;
pub mod text;
mod tree;
mod turn;
mod words;

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;

pub use archive::OpenError;
pub use attach::Attached;
pub use built::Built;
pub use check::{Flaw, check};
pub use create::{Blank, now};
pub use diff::{Line, Pair, diff};
pub use escape::escape;
pub use files::{Refusal, check_folder, check_name, renamed};
pub use fonts::Hiding;
pub use index::{Word, mark as mark_for_index};
pub use kind::{Kind, media_type};
pub use layout::{Layout, PARTS, Role as LayoutRole};
pub use lexicon::{Lexicon, Packed, packed_lexicons};
pub use links::relinked;
pub use made::{Page, Titles};
pub use mend::{KEPT, Mending, kept_letter, mend, prettify};
pub use package::{Item, Package};
pub use report::{Anchor, Back, ClassUse, SelectorUse, User};
pub use sections::SPLIT_MARKER;
pub use semantics::Meaning;
pub use sheet::reformat;
pub use style::definition;
pub use turn::Turn;
pub use words::{Spelled, respell, words};

#[derive(Clone)]
pub struct Book {
    files: BTreeMap<String, File>,
    /// The fonts to be hidden on disk. Here nothing is.
    hidden: BTreeMap<String, Hiding>,
    /// Where the files of a kind go while the book has none of it.
    homes: BTreeMap<Kind, String>,
    opf: Option<String>,
    package: Package,
    problem: Option<String>,
    revision: u64,
    saved: u64,
}

#[derive(Clone)]
struct File {
    data: Arc<[u8]>,
    /// The text while it differs from `data`.
    edited: Option<String>,
}

#[derive(Debug)]
pub enum SaveError {
    Refused(Refusal),
    /// The file cannot be written, and why.
    Unwritten(String),
}

impl Book {
    pub fn open(source: &Path) -> Result<Book, OpenError> {
        Ok(Book::new(archive::read(source)?))
    }

    /// The book that has these files, by path.
    pub fn new(files: BTreeMap<String, Vec<u8>>) -> Book {
        let opf = package::locate(&files);
        let files = files
            .into_iter()
            .map(|(path, data)| (path, File { data: data.into(), edited: None }))
            .collect();
        let mut book = Book {
            files,
            hidden: BTreeMap::new(),
            homes: BTreeMap::new(),
            opf,
            package: Package::default(),
            problem: None,
            revision: 0,
            saved: 0,
        };
        book.read_package();
        book.reveal();
        book
    }

    /// Writes the book beside `target` and only then puts it in its place, so
    /// that a failure leaves the earlier file whole.
    pub fn save(&mut self, target: &Path) -> Result<(), SaveError> {
        let dated = self.write_copy(target)?;
        if let Some((opf, text)) = dated {
            self.set_text(&opf, &text);
        }
        for file in self.files.values_mut() {
            if file.edited.is_some() {
                (file.data, file.edited) = (file.bytes(), None);
            }
        }
        self.saved = self.revision;
        Ok(())
    }

    /// Writes the book as [`Book::save`] does, and leaves this one as it is: with
    /// the same changes still to be saved.
    pub fn save_copy(&self, target: &Path) -> Result<(), SaveError> {
        self.write_copy(target).map(|_| ())
    }

    /// Gives the package document as it was written, if it got a new date.
    fn write_copy(&self, target: &Path) -> Result<Option<(String, String)>, SaveError> {
        let mut files = self.packed().map_err(SaveError::Refused)?;
        let dated = self.dated();
        for (path, data) in &mut files {
            if let Some((_, text)) = dated.as_ref().filter(|(opf, _)| opf == path) {
                *data = text::encode(text).into();
            }
        }
        archive::write(target, &files).map_err(SaveError::Unwritten)?;
        Ok(dated)
    }

    /// The package document with the date of now as the one of the last change,
    /// if there was a change.
    fn dated(&self) -> Option<(String, String)> {
        let opf = self.opf().filter(|_| self.is_modified() && self.problem.is_none())?;
        let text = metadata::dated(&self.text(opf)?, self.package.is_epub3(), &create::now())?;
        Some((opf.to_string(), text))
    }

    /// The package document, by its path in the book.
    pub fn opf(&self) -> Option<&str> {
        self.opf.as_deref()
    }

    /// What the package document says, or said when it could last be read.
    pub fn package(&self) -> &Package {
        &self.package
    }

    /// Why the package document cannot be read, if it cannot.
    pub fn problem(&self) -> Option<&str> {
        self.problem.as_deref()
    }

    pub fn is_modified(&self) -> bool {
        self.revision != self.saved
    }

    /// Changes with every edit.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn paths(&self) -> impl Iterator<Item = &str> {
        self.files.keys().map(String::as_str)
    }

    pub fn contains(&self, path: &str) -> bool {
        self.files.contains_key(path)
    }

    /// The file as it is now, and not hidden if it is a font that will be.
    pub fn bytes(&self, path: &str) -> Option<Arc<[u8]>> {
        self.files.get(path).map(File::bytes)
    }

    /// The file as text with `\n` line ends, or `None` when there is no such
    /// file or it is not text.
    pub fn text(&self, path: &str) -> Option<String> {
        let file = self.files.get(path)?;
        file.edited.clone().or_else(|| text::decode(&file.data))
    }

    /// Replaces the text of a file the book has.
    pub fn set_text(&mut self, path: &str, text: &str) {
        let Some(file) = self.files.get_mut(path) else { return };
        file.edited = Some(text.to_string());
        self.revision += 1;
        if self.opf.as_deref() == Some(path) {
            self.read_package();
        }
    }

    pub fn kind(&self, path: &str) -> Kind {
        if self.opf.as_deref() == Some(path) {
            return Kind::Package;
        }
        let declared = self.package.item(path);
        Kind::of(path, declared.map(|item| item.media_type.as_str()))
    }

    pub fn media_type(&self, path: &str) -> &str {
        match self.package.item(path) {
            Some(item) if !item.media_type.is_empty() => &item.media_type,
            _ => kind::media_type(path),
        }
    }

    /// The files by kind, each kind by name but for the chapters, which come in
    /// reading order with the ones outside it after.
    pub fn listing(&self) -> Vec<(Kind, Vec<&str>)> {
        let mut groups: BTreeMap<Kind, Vec<&str>> = BTreeMap::new();
        for path in self.files.keys().filter(|path| *path != archive::MIMETYPE) {
            groups.entry(self.kind(path)).or_default().push(path);
        }
        if let Some(chapters) = groups.get_mut(&Kind::Chapter) {
            let place = |path: &str| self.package.spine.iter().position(|entry| entry == path);
            chapters.sort_by_cached_key(|path| place(path).unwrap_or(usize::MAX));
        }
        groups.into_iter().collect()
    }

    fn read_package(&mut self) {
        let Some(opf) = self.opf.clone() else {
            self.problem = Some("The EPUB has no package document (OPF).".into());
            return;
        };
        let read = self.text(&opf).ok_or("not text".to_string());
        match read.and_then(|text| {
            Package::read(&text, path::folder(&opf), |path| self.files.contains_key(path))
        }) {
            Ok(package) => (self.package, self.problem) = (package, None),
            Err(error) => self.problem = Some(format!("{opf}: {error}")),
        }
    }
}

impl File {
    fn bytes(&self) -> Arc<[u8]> {
        match &self.edited {
            Some(text) => text::encode(text).into(),
            None => self.data.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const OPF: &str = r#"<package version="3.0" xmlns="http://www.idpf.org/2007/opf">
        <metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title>Finais</dc:title></metadata>
        <manifest>
          <item id="a" href="a.xhtml" media-type="application/xhtml+xml"/>
          <item id="b" href="b%20b.xhtml" media-type="application/xhtml+xml"/>
          <item id="c" href="../estilo.css" media-type="text/css"/>
        </manifest>
        <spine><itemref idref="b"/><itemref idref="a"/></spine></package>"#;

    fn book() -> Book {
        let files = [
            ("mimetype", "application/epub+zip"),
            (
                "META-INF/container.xml",
                r#"<container><rootfiles><rootfile full-path="O/livro.opf"/></rootfiles></container>"#,
            ),
            ("O/livro.opf", OPF),
            ("O/a.xhtml", "<p>a</p>\r\n"),
            ("O/b b.xhtml", "<p>b</p>"),
            ("O/z.xhtml", "<p>z</p>"),
            ("estilo.css", "p{}"),
            ("O/toc.ncx", "<ncx/>"),
        ];
        Book::new(files.map(|(path, data)| (path.into(), data.into())).into())
    }

    #[test]
    fn the_files_are_listed_by_kind_and_the_chapters_in_reading_order() {
        let book = book();
        assert_eq!((book.problem(), book.package().title.as_str()), (None, "Finais"));
        let expected = [
            (Kind::Chapter, vec!["O/b b.xhtml", "O/a.xhtml", "O/z.xhtml"]),
            (Kind::Style, vec!["estilo.css"]),
            (Kind::Other, vec!["META-INF/container.xml"]),
            (Kind::Package, vec!["O/livro.opf"]),
            (Kind::Contents, vec!["O/toc.ncx"]),
        ];
        assert_eq!(book.listing(), expected);
    }

    #[test]
    fn a_book_comes_back_from_disk_as_it_was_saved() {
        let target = std::env::temp_dir().join(format!("studio-book-{}.epub", std::process::id()));
        std::fs::write(&target, "outro").unwrap();
        let mut book = book();
        book.set_text("O/b b.xhtml", "<p>peão</p>\n");
        assert!(book.is_modified());
        book.save(&target).unwrap();
        assert!(!book.is_modified());
        let again = Book::open(&target).unwrap();
        std::fs::remove_file(&target).unwrap();
        assert_eq!(again.text("O/b b.xhtml").unwrap(), "<p>peão</p>\n");
        // Untouched, so with its own line end.
        assert_eq!(&*again.bytes("O/a.xhtml").unwrap(), b"<p>a</p>\r\n");
        assert_eq!(again.text("O/a.xhtml").unwrap(), "<p>a</p>\n");
        // Which says when, to whoever has the book open as well.
        let opf = again.text("O/livro.opf").unwrap();
        assert!(opf.contains("<meta property=\"dcterms:modified\">2"), "{opf}");
        assert_eq!(book.text("O/livro.opf").unwrap(), opf);
        assert_eq!(again.listing(), book.listing());
    }

    #[test]
    fn a_failed_save_keeps_the_changes_and_leaves_nothing_behind() {
        let folder = std::env::temp_dir().join(format!("studio-book-dir-{}", std::process::id()));
        // A folder is in the way of the file.
        let target = folder.join("livro.epub");
        std::fs::create_dir_all(target.join("x")).unwrap();
        let mut book = book();
        book.set_text("O/a.xhtml", "novo");
        assert!(book.save(&target).is_err());
        let left: Vec<_> = std::fs::read_dir(&folder).unwrap().collect();
        std::fs::remove_dir_all(&folder).unwrap();
        assert_eq!((left.len(), book.is_modified()), (1, true));
        assert_eq!(book.text("O/a.xhtml").unwrap(), "novo");
    }

    #[test]
    fn the_package_follows_its_text_and_outlives_a_mistake_in_it() {
        let mut book = book();
        book.set_text("O/livro.opf", &OPF.replace("<itemref idref=\"b\"/>", ""));
        assert_eq!(book.package().spine, ["O/a.xhtml"]);
        book.set_text("O/livro.opf", "<package>");
        assert!(book.problem().unwrap().starts_with("O/livro.opf: "));
        assert_eq!(book.package().spine, ["O/a.xhtml"]);
        book.set_text("O/livro.opf", OPF);
        assert_eq!((book.problem(), book.package().spine.len()), (None, 2));
    }

    #[test]
    fn a_book_without_a_package_still_opens() {
        let book = Book::new([("a.xhtml".to_string(), b"<p/>".to_vec())].into());
        assert!(book.problem().is_some());
        assert_eq!(book.listing(), [(Kind::Chapter, vec!["a.xhtml"])]);
        assert_eq!(book.media_type("a.xhtml"), "application/xhtml+xml");
    }
}
