//! What a command changed in the files of the book, kept to be taken back and
//! done again.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use crate::{Book, File, Hiding, metadata};

/// The files that were not the same before and after, as they were in each.
pub struct Turn {
    files: BTreeMap<String, [Option<Kept>; 2]>,
    /// Where the package document was in each.
    opf: [Option<String>; 2],
}

/// A file as the book has it, and how it is to be hidden.
#[derive(Clone)]
struct Kept {
    file: File,
    hiding: Option<Hiding>,
}

impl Kept {
    fn of(book: &Book, path: &str) -> Option<Kept> {
        let file = book.files.get(path)?.clone();
        Some(Kept { file, hiding: book.hidden.get(path).copied() })
    }

    fn is(&self, other: &Kept) -> bool {
        let (one, two) = (&self.file, &other.file);
        let is_untouched = Arc::ptr_eq(&one.data, &two.data) && one.edited == two.edited;
        self.hiding == other.hiding && (is_untouched || one.bytes() == two.bytes())
    }

    /// Whether only the date of the last change is another, which is written in
    /// the package document each time the book is saved.
    fn is_but_for_the_date(&self, other: &Kept, is_epub3: bool) -> bool {
        let dated = |kept: &Kept| {
            let text = String::from_utf8(kept.file.bytes().to_vec()).ok()?;
            metadata::dated(&text, is_epub3, "2000-01-01T00:00:00Z")
        };
        dated(self).is_some_and(|text| dated(other) == Some(text))
    }
}

fn are_same(one: Option<&Kept>, other: Option<&Kept>) -> bool {
    match (one, other) {
        (Some(one), Some(other)) => one.is(other),
        (None, None) => true,
        _ => false,
    }
}

impl Turn {
    /// What is not the same in two states of a book, if anything is not.
    pub fn between(before: &Book, after: &Book) -> Option<Turn> {
        let paths: BTreeSet<&String> = before.files.keys().chain(after.files.keys()).collect();
        let files: BTreeMap<String, [Option<Kept>; 2]> = paths
            .into_iter()
            .map(|path| (path, [Kept::of(before, path), Kept::of(after, path)]))
            .filter(|(_, [before, after])| !are_same(before.as_ref(), after.as_ref()))
            .map(|(path, kept)| (path.clone(), kept))
            .collect();
        let opf = [before.opf.clone(), after.opf.clone()];
        (!files.is_empty()).then_some(Turn { files, opf })
    }

    pub fn paths(&self) -> impl Iterator<Item = &str> {
        self.files.keys().map(String::as_str)
    }

    /// Whether only the text of a single file changed.
    pub fn is_small(&self) -> bool {
        self.files.len() == 1 && self.files.values().all(|kept| kept.iter().all(Option::is_some))
    }
}

impl Book {
    /// Whether nothing would be another with it: it was all done by other ways.
    pub fn is_turned(&self, turn: &Turn, is_back: bool) -> bool {
        turn.files.iter().all(|(path, kept)| {
            are_same(Kept::of(self, path).as_ref(), kept[usize::from(!is_back)].as_ref())
        })
    }

    /// The files of a turn that were changed since in another way, which would
    /// be lost.
    pub fn changed_since(&self, turn: &Turn, is_back: bool) -> Vec<String> {
        let is_epub3 = self.package.is_epub3();
        let is_changed = |path: &String, kept: &[Option<Kept>; 2]| {
            let now = Kept::of(self, path);
            let is_one = kept.iter().any(|kept| are_same(now.as_ref(), kept.as_ref()));
            let from = &kept[usize::from(is_back)];
            let is_dated = self.opf.as_ref() == Some(path)
                && now.zip(from.as_ref()).is_some_and(|(now, from)| {
                    now.hiding == from.hiding && now.is_but_for_the_date(from, is_epub3)
                });
            !is_one && !is_dated
        };
        let files = turn.files.iter().filter(|(path, kept)| is_changed(path, kept));
        files.map(|(path, _)| path.clone()).collect()
    }

    /// Has the files of a turn be as they were before it, or after it again. The
    /// others stay as they are now.
    pub fn take_turn(&mut self, turn: &Turn, is_back: bool) {
        let side = usize::from(!is_back);
        for (path, kept) in &turn.files {
            self.files.remove(path);
            self.hidden.remove(path);
            if let Some(Kept { file, hiding }) = &kept[side] {
                self.files.insert(path.clone(), file.clone());
                if let Some(hiding) = hiding {
                    self.hidden.insert(path.clone(), *hiding);
                }
            }
        }
        self.opf.clone_from(&turn.opf[side]);
        self.touch();
        self.read_package();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const OPF: &str = r#"<package version="3.0" xmlns="http://www.idpf.org/2007/opf">
  <metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title>T</dc:title></metadata>
  <manifest>
    <item id="a" href="a.xhtml" media-type="application/xhtml+xml"/>
    <item id="b" href="b.xhtml" media-type="application/xhtml+xml"/>
    <item id="f" href="f.otf" media-type="font/otf"/>
  </manifest>
  <spine><itemref idref="a"/><itemref idref="b"/></spine>
</package>"#;

    fn book() -> Book {
        let container = "<container><rootfiles><rootfile full-path=\"O/l.opf\"/></rootfiles>\
                         </container>";
        let files = [
            ("META-INF/container.xml", container),
            ("O/l.opf", OPF),
            ("O/a.xhtml", "<a href='b.xhtml'/>"),
            ("O/b.xhtml", "<p>b</p>"),
            ("O/f.otf", "OTTO fonte"),
        ];
        Book::new(files.map(|(path, data)| (path.into(), data.into())).into())
    }

    /// Everything a book has, and in which order it is read.
    fn whole(book: &Book) -> (Vec<(String, Vec<u8>)>, Vec<String>) {
        let files = book.paths().map(|path| (path.into(), book.bytes(path).unwrap().to_vec()));
        (files.collect(), book.package().spine.clone())
    }

    fn turn(book: &mut Book, act: impl FnOnce(&mut Book)) -> Turn {
        let before = book.clone();
        act(book);
        Turn::between(&before, book).unwrap()
    }

    #[test]
    fn a_deleted_file_comes_back_where_it_was_and_goes_again() {
        let mut book = book();
        let first = whole(&book);
        let turn = turn(&mut book, |book| book.remove(&["O/b.xhtml".into()]).unwrap());
        let second = whole(&book);
        assert!(turn.paths().eq(["O/b.xhtml", "O/l.opf"]) && !turn.is_small());
        assert!(!book.is_turned(&turn, true) && book.is_turned(&turn, false));
        let revision = book.revision();
        book.take_turn(&turn, true);
        assert!(whole(&book) == first && book.revision() > revision && book.is_modified());
        book.take_turn(&turn, false);
        assert!(whole(&book) == second);
    }

    #[test]
    fn what_was_written_since_stays_in_the_other_files() {
        let mut book = book();
        let moves = BTreeMap::from([("O/f.otf".to_string(), "O/g.otf".to_string())]);
        let turn = turn(&mut book, |book| book.move_files(&moves).unwrap());
        book.set_text("O/b.xhtml", "<p>novo</p>");
        assert!(book.changed_since(&turn, true).is_empty());
        book.take_turn(&turn, true);
        assert!(book.contains("O/f.otf") && !book.contains("O/g.otf"));
        assert_eq!(book.text("O/b.xhtml").unwrap(), "<p>novo</p>");
    }

    #[test]
    fn what_would_be_lost_is_told_but_not_for_a_date() {
        let mut book = book();
        let moves = BTreeMap::from([("O/b.xhtml".to_string(), "O/c.xhtml".to_string())]);
        let turn = turn(&mut book, |book| book.move_files(&moves).unwrap());
        // As saving does.
        let opf = book.text("O/l.opf").unwrap();
        let dated = metadata::dated(&opf, true, "2027-01-01T10:00:00Z").unwrap();
        book.set_text("O/l.opf", &dated);
        assert!(book.changed_since(&turn, true).is_empty());
        book.set_text("O/a.xhtml", "<a href='c.xhtml'>c</a>");
        assert_eq!(book.changed_since(&turn, true), ["O/a.xhtml"]);
        // One that is already as it is to be loses nothing.
        book.set_text("O/a.xhtml", "<a href='b.xhtml'/>");
        assert!(book.changed_since(&turn, true).is_empty());
        book.set_text("O/l.opf", &dated.replace(">T<", ">Outro<"));
        assert_eq!(book.changed_since(&turn, true), ["O/l.opf"]);
    }

    #[test]
    fn nothing_changed_is_no_turn_and_a_text_is_a_small_one() {
        let mut book = book();
        let before = book.clone();
        book.set_text("O/b.xhtml", "<p>b</p>");
        assert!(Turn::between(&before, &book).is_none());
        let turn = turn(&mut book, |book| book.set_text("O/b.xhtml", "<p>c</p>"));
        assert!(turn.is_small());
    }
}
