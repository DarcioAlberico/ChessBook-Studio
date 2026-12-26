//! What a build of games gives a book: files at paths of their own, new or in
//! place of the ones an earlier build wrote.

use std::collections::HashSet;

use crate::files::New;
use crate::{Book, File, Kind, Refusal, links, path};

/// A file and the path it goes to.
pub type Built = (String, Vec<u8>);

impl Book {
    /// A book of these files, which nobody has saved yet.
    pub fn of(files: impl IntoIterator<Item = Built>) -> Book {
        let mut book = Book::new(files.into_iter().collect());
        book.touch();
        book
    }

    /// Puts files in the book, in place of the ones that have their paths.
    pub fn add_built(&mut self, files: Vec<Built>) -> Result<(), Refusal> {
        self.whole(|book| book.put_in(files))
    }

    fn put_in(&mut self, files: Vec<Built>) -> Result<(), Refusal> {
        let is_chapter = |(path, _): &&Built| Kind::of(path, None) == Kind::Chapter;
        let chapters: Vec<String> =
            files.iter().filter(is_chapter).map(|(path, _)| path.clone()).collect();
        let mut new = Vec::new();
        for (path, data) in files {
            match self.files.get_mut(&path) {
                Some(file) => *file = File { data: data.into(), edited: None },
                None => new.push(New { path, data }),
            }
        }
        if !new.is_empty() {
            self.add(new, None)?;
        }
        self.touch();
        self.refresh_properties(&chapters.iter().map(String::as_str).collect::<Vec<_>>())
    }

    /// Puts `files` in place of `old`, which an earlier build wrote. The new
    /// chapters are read where the old ones were, and a drawing that a chapter
    /// of the author's shows stays.
    pub fn rebuild(&mut self, old: &[String], files: Vec<Built>) -> Result<(), Refusal> {
        self.whole(|book| {
            let new: HashSet<String> = files.iter().map(|(path, _)| path.clone()).collect();
            let is_chapter = |path: &&String| Kind::of(path, None) == Kind::Chapter;
            let chapters: Vec<String> =
                files.iter().map(|(path, _)| path).filter(is_chapter).cloned().collect();
            let is_built = |path: &String| old.contains(path) || new.contains(path);
            let spine = &book.package.spine;
            let first = spine.iter().position(is_built).unwrap_or(spine.len());
            let (before, after) = spine.split_at(first);
            let after = after.iter().filter(|path| !is_built(path));
            let order: Vec<String> = before.iter().chain(&chapters).chain(after).cloned().collect();

            book.put_in(files)?;
            let shown = book.shown_by(|path| !is_built(&path.to_string()));
            let gone: Vec<String> = old
                .iter()
                .filter(|path| book.contains(path) && !new.contains(*path))
                .filter(|path| !shown.contains(*path))
                .cloned()
                .collect();
            if !gone.is_empty() {
                book.remove(&gone)?;
            }
            book.reorder(&order)
        })
    }

    /// The images that the chapters `is_wanted` says show.
    fn shown_by(&self, is_wanted: impl Fn(&str) -> bool) -> HashSet<String> {
        let mut shown = HashSet::new();
        for chapter in
            self.paths().filter(|path| self.kind(path) == Kind::Chapter && is_wanted(path))
        {
            let (Some(language), Some(text)) = (self.language(chapter), self.text(chapter)) else {
                continue;
            };
            let folder = path::folder(chapter);
            let targets = links::links(&text, language)
                .into_iter()
                .map(|it| self.target(folder, &it.address));
            shown.extend(
                targets
                    .flatten()
                    .filter(|path| matches!(self.kind(path), Kind::Image | Kind::Drawing)),
            );
        }
        shown
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(body: &str) -> Vec<u8> {
        format!("<html xmlns=\"http://www.w3.org/1999/xhtml\"><head/><body>{body}</body></html>")
            .into_bytes()
    }

    fn book() -> Book {
        let opf = r#"<package version="3.0" xmlns="http://www.idpf.org/2007/opf"><metadata/>
            <manifest>
              <item id="n" href="nav.xhtml" media-type="application/xhtml+xml" properties="nav"/>
              <item id="p" href="Text/preface.xhtml" media-type="application/xhtml+xml"/>
              <item id="c1" href="Text/chapter_001.xhtml" media-type="application/xhtml+xml"/>
              <item id="c2" href="Text/chapter_002.xhtml" media-type="application/xhtml+xml"/>
              <item id="e" href="Text/end.xhtml" media-type="application/xhtml+xml"/>
              <item id="d1" href="Images/dg_1.svg" media-type="image/svg+xml"/>
              <item id="d2" href="Images/dg_2.svg" media-type="image/svg+xml"/>
            </manifest>
            <spine><itemref idref="p"/><itemref idref="c1"/><itemref idref="c2"/><itemref idref="e"/>
            </spine></package>"#;
        let container = r#"<container><rootfiles><rootfile full-path="O/content.opf"/></rootfiles></container>"#;
        Book::of([
            ("META-INF/container.xml".into(), container.into()),
            ("O/content.opf".into(), opf.into()),
            ("O/nav.xhtml".into(), page("<nav/>")),
            ("O/Text/preface.xhtml".into(), page("<img src='../Images/dg_1.svg'/>")),
            ("O/Text/chapter_001.xhtml".into(), page("um")),
            ("O/Text/chapter_002.xhtml".into(), page("dois")),
            ("O/Text/end.xhtml".into(), page("fim")),
            ("O/Images/dg_1.svg".into(), b"<svg/>".to_vec()),
            ("O/Images/dg_2.svg".into(), b"<svg/>".to_vec()),
        ])
    }

    #[test]
    fn a_book_nobody_saved_has_changes_to_save() {
        let book = book();
        assert_eq!((book.problem(), book.is_modified()), (None, true));
    }

    #[test]
    fn a_file_is_put_where_it_is_told_to_be() {
        let mut book = book();
        let drawing = "O/Images/dg_3.svg";
        book.add_built(vec![
            (drawing.into(), b"<svg/>".to_vec()),
            ("O/chess/project.json".into(), b"{}".to_vec()),
        ])
        .unwrap();
        assert_eq!(book.package().item(drawing).unwrap().media_type, "image/svg+xml");
        assert_eq!(
            book.package().item("O/chess/project.json").unwrap().media_type,
            "application/json"
        );
        book.add_built(vec![("O/chess/project.json".into(), b"{\"a\":1}".to_vec())]).unwrap();
        assert_eq!(book.text("O/chess/project.json").unwrap(), "{\"a\":1}");
        let listed = book.package().items.iter().filter(|item| item.path.ends_with(".json"));
        assert_eq!(listed.count(), 1);
    }

    #[test]
    fn a_rebuild_replaces_what_was_built_and_nothing_else() {
        let mut book = book();
        let old: Vec<String> = [
            "Text/chapter_001.xhtml",
            "Text/chapter_002.xhtml",
            "Images/dg_1.svg",
            "Images/dg_2.svg",
        ]
        .map(|path| format!("O/{path}"))
        .to_vec();
        let new = vec![
            ("O/Text/chapter_001.xhtml".into(), page("novo")),
            ("O/Text/index_games.xhtml".into(), page("partidas")),
        ];
        book.rebuild(&old, new).unwrap();
        let names: Vec<&str> = book.package().spine.iter().map(|it| path::name(it)).collect();
        assert_eq!(names, ["preface.xhtml", "chapter_001.xhtml", "index_games.xhtml", "end.xhtml"]);
        assert!(book.text("O/Text/chapter_001.xhtml").unwrap().contains("novo"));
        // The preface shows the first.
        assert!(book.contains("O/Images/dg_1.svg") && !book.contains("O/Images/dg_2.svg"));
    }

    #[test]
    fn a_refused_rebuild_leaves_the_book_as_it_was() {
        let mut book = book();
        let old = vec!["O/Text/chapter_001.xhtml".to_string()];
        assert!(book.rebuild(&old, vec![("O/a:b.xhtml".into(), page("x"))]).is_err());
        assert!(book.contains(&old[0]));
        assert_eq!(book.package().spine.len(), 4);
    }
}
