//! What the files of the book are, such as its cover or its preface: the
//! landmarks of an EPUB 3 and the guide of an EPUB 2.

use crate::contents::{Target, child, nav};
use crate::escape::escape;
use crate::links::splice;
use crate::tree::{Change, Element, Tree};
use crate::{Book, Refusal, opf};

/// Of an EPUB 3, by code. The names are the ones Sigil has.
const LANDMARKS: [(&str, &str); 49] = [
    ("acknowledgments", "Acknowledgments"),
    ("afterword", "Afterword"),
    ("annotation", "Annotation"),
    ("appendix", "Appendix"),
    ("assessment", "Assessment"),
    ("backmatter", "Back Matter"),
    ("bibliography", "Bibliography"),
    ("bodymatter", "Body Matter"),
    ("chapter", "Chapter"),
    ("colophon", "Colophon"),
    ("conclusion", "Conclusion"),
    ("contributors", "Contributors"),
    ("copyright-page", "Copyright Page"),
    ("cover", "Cover"),
    ("dedication", "Dedication"),
    ("division", "Division"),
    ("endnotes", "Endnotes"),
    ("epigraph", "Epigraph"),
    ("epilogue", "Epilogue"),
    ("errata", "Errata"),
    ("footnotes", "Footnotes"),
    ("foreword", "Foreword"),
    ("frontmatter", "Front Matter"),
    ("glossary", "Glossary"),
    ("halftitlepage", "Half Title Page"),
    ("imprimatur", "Imprimatur"),
    ("imprint", "Imprint"),
    ("index", "Index"),
    ("introduction", "Introduction"),
    ("landmarks", "Landmarks"),
    ("loa", "List of Audio Clips"),
    ("loi", "List of Illustrations"),
    ("lot", "List of Tables"),
    ("lov", "List of Video Clips"),
    ("notice", "Notice"),
    ("other-credits", "Other Credits"),
    ("page-list", "Page List"),
    ("part", "Part"),
    ("preamble", "Preamble"),
    ("preface", "Preface"),
    ("prologue", "Prologue"),
    ("qna", "Questions and Answers"),
    ("rearnotes", "Rear Notes"),
    ("revision-history", "Revision History"),
    ("subchapter", "Subchapter"),
    ("titlepage", "Title Page"),
    ("toc", "Table of Contents"),
    ("volume", "Volume"),
    ("warning", "Warning"),
];

/// Of an EPUB 2.
const GUIDE: [(&str, &str); 36] = [
    ("acknowledgements", "Acknowledgements"),
    ("other.afterword", "Afterword"),
    ("other.appendix", "Appendix"),
    ("other.backmatter", "Back Matter"),
    ("bibliography", "Bibliography"),
    ("text", "Text"),
    ("colophon", "Colophon"),
    ("other.conclusion", "Conclusion"),
    ("other.contributors", "Contributors"),
    ("copyright-page", "Copyright Page"),
    ("cover", "Cover"),
    ("dedication", "Dedication"),
    ("other.epilogue", "Epilogue"),
    ("epigraph", "Epigraph"),
    ("other.errata", "Errata"),
    ("other.footnotes", "Footnotes"),
    ("foreword", "Foreword"),
    ("other.frontmatter", "Front Matter"),
    ("glossary", "Glossary"),
    ("other.halftitlepage", "Half Title Page"),
    ("other.imprimatur", "Imprimatur"),
    ("other.imprint", "Imprint"),
    ("index", "Index"),
    ("other.introduction", "Introduction"),
    ("loi", "List of Illustrations"),
    ("other.loa", "List of Audio Clips"),
    ("lot", "List of Tables"),
    ("other.lov", "List of Video Clips"),
    ("notes", "Notes"),
    ("other.other-credits", "Other Credits"),
    ("other.preamble", "Preamble"),
    ("preface", "Preface"),
    ("other.prologue", "Prologue"),
    ("other.rearnotes", "Rear Notes"),
    ("title-page", "Title Page"),
    ("toc", "Table of Contents"),
];

/// What a place of the book is said to be.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Meaning {
    pub code: String,
    pub target: Target,
}

impl Book {
    /// The codes there are for this kind of book, and their names in English.
    pub fn meanings_known(&self) -> &'static [(&'static str, &'static str)] {
        if self.package().is_epub3() { &LANDMARKS } else { &GUIDE }
    }

    /// What the book says its places are.
    pub fn meanings(&self) -> Vec<Meaning> {
        let Some((path, text)) = self.meanings_file() else { return Vec::new() };
        let tree = self.meanings_tree(&text);
        said(&tree).into_iter().map(|it| self.meaning(&tree, &path, it)).collect()
    }

    /// What a file is said to be as a whole.
    pub fn meaning_of(&self, path: &str) -> Option<String> {
        let meanings = self.meanings().into_iter();
        meanings.filter(|it| it.target == Target::file(path)).map(|it| it.code).next()
    }

    fn meanings_file(&self) -> Option<(String, String)> {
        let package = self.package();
        let path = if package.is_epub3() { package.nav()? } else { self.opf()? };
        Some((path.to_string(), self.text(path)?))
    }

    fn meanings_tree<'a>(&self, text: &'a str) -> Tree<'a> {
        if self.package().is_epub3() { Tree::new(text) } else { Tree::xml(text) }
    }

    fn meaning(&self, tree: &Tree, path: &str, element: &Element) -> Meaning {
        let is_type = |(name, _): &(&str, String)| name.rsplit(':').next() == Some("type");
        let code = tree.attributes(element).find(is_type).map(|(_, code)| code);
        let link = tree.value(element, "href").unwrap_or_default();
        Meaning { code: code.unwrap_or_default(), target: self.read_target(path, &link) }
    }

    /// Says what a place is by a code and the words for it, or no longer says
    /// it is anything. `title` is for the list when there was none.
    pub fn set_meaning(
        &mut self,
        target: &Target,
        meaning: Option<(&str, &str)>,
        title: &str,
    ) -> Result<(), Refusal> {
        self.check_package()?;
        let Some((path, source)) = self.meanings_file() else {
            return Err(Refusal::NoNavigation);
        };
        let is_epub3 = self.package().is_epub3();
        let tree = self.meanings_tree(&source);
        let entries = said(&tree);
        let new = meaning.map(|(code, name)| {
            let (code, name, link) = (escape(code), escape(name), self.link(&path, target));
            if is_epub3 {
                format!("<a epub:type=\"{code}\" href=\"{link}\">{name}</a>")
            } else {
                format!("<reference type=\"{code}\" title=\"{name}\" href=\"{link}\"/>")
            }
        });
        // What is said of the place, and in an EPUB 2 by the same code of any
        // other, goes.
        let (mut old, left): (Vec<_>, Vec<_>) = entries.into_iter().partition(|entry| {
            let present = self.meaning(&tree, &path, entry);
            present.target == *target
                || !is_epub3 && meaning.is_some_and(|(code, _)| code == present.code)
        });
        let mut changes: Vec<Change> = Vec::new();
        match new {
            Some(new) if !old.is_empty() => changes.push((old.remove(0).whole.clone(), new)),
            Some(new) => {
                let last = left.last().copied();
                let change = if is_epub3 {
                    add_landmark(&tree, last, &new, title)
                } else {
                    add_reference(&tree, last, &new)
                };
                changes.push(change.ok_or_else(|| Refusal::Broken(path.clone()))?);
            }
            None if left.is_empty() => {
                // A list may not be empty.
                let list = if is_epub3 { nav(&tree, "landmarks") } else { tree.find("guide") };
                old = list.into_iter().filter(|_| !old.is_empty()).collect();
            }
            None => {}
        }
        for entry in old {
            let entry = tree.parent(entry).filter(|it| it.name == "li").unwrap_or(entry);
            changes.push((opf::with_space(&source, entry.whole.clone()), String::new()));
        }
        let text = splice(&source, changes);
        if text != source {
            self.write_text(&path, text);
            self.touch();
        }
        Ok(())
    }
}

/// The elements that say what something is.
fn said<'t, 'a>(tree: &'t Tree<'a>) -> Vec<&'t Element<'a>> {
    let (list, name) = match nav(tree, "landmarks") {
        Some(nav) => (nav, "a"),
        None => match tree.find("guide") {
            Some(guide) => (guide, "reference"),
            None => return Vec::new(),
        },
    };
    tree.inside(list).filter(|it| it.name == name).collect()
}

fn add_landmark(tree: &Tree, last: Option<&Element>, new: &str, title: &str) -> Option<Change> {
    let item = |space: &str| format!("{space}<li>{space}  {new}{space}</li>");
    if let Some(item_before) = last.and_then(|last| tree.parent(last)) {
        let at = item_before.whole.end;
        return Some((at..at, item(tree.space(item_before))));
    }
    if let Some(nav) = nav(tree, "landmarks") {
        let list = child(tree, nav, &["ol"])?;
        return Some(tree.append(list, &item(&format!("{}  ", tree.space(list)))));
    }
    let title = escape(title);
    let list = format!(
        "\n  <nav epub:type=\"landmarks\" id=\"landmarks\" hidden=\"\">\n    <h2>{title}</h2>\n    \
         <ol>{}\n    </ol>\n  </nav>",
        item("\n      ")
    );
    Some(tree.append(tree.find("body")?, &list))
}

fn add_reference(tree: &Tree, last: Option<&Element>, new: &str) -> Option<Change> {
    if let Some(last) = last {
        let at = last.whole.end;
        let new = new.replacen("<reference", &format!("<{}reference", last.prefix), 1);
        return Some((at..at, format!("{}{new}", tree.space(last))));
    }
    if let Some(guide) = tree.find("guide") {
        let new = new.replacen("<reference", &format!("<{}reference", guide.prefix), 1);
        return Some(tree.append(guide, &format!("{}  {new}", tree.space(guide))));
    }
    let spine = tree.find("spine")?;
    let (prefix, space, at) = (spine.prefix, tree.space(spine), spine.whole.end);
    let new = new.replacen("<reference", &format!("<{prefix}reference"), 1);
    Some((at..at, format!("{space}<{prefix}guide>{space}  {new}{space}</{prefix}guide>")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::contents::tests::{new, old};

    const A: &str = "O/Texto/a.xhtml";
    const B: &str = "O/Texto/b b.xhtml";

    #[test]
    fn a_file_is_said_to_be_one_thing_and_then_another() {
        for mut book in [new(), old()] {
            let is_epub3 = book.package().is_epub3();
            let file = if is_epub3 { "O/nav.xhtml" } else { "O/livro.opf" };
            let before = book.text(file).unwrap();
            let (a, b) = (Target::file(A), Target { path: B.into(), id: "n".into() });
            book.set_meaning(&a, Some(("cover", "Capa")), "Marcos").unwrap();
            book.set_meaning(&b, Some(("glossary", "G & H")), "Marcos").unwrap();
            let meaning =
                |code: &str, target: &Target| Meaning { code: code.into(), target: target.clone() };
            assert_eq!(book.meanings(), [meaning("cover", &a), meaning("glossary", &b)]);
            assert_eq!(book.meaning_of(A).as_deref(), Some("cover"));
            assert_eq!(book.meaning_of(B), None);
            book.set_meaning(&a, Some(("preface", "P")), "").unwrap();
            assert_eq!(book.meanings()[0].code, "preface");
            // Only an EPUB 2 has one of each.
            book.set_meaning(&b, Some(("preface", "P")), "").unwrap();
            assert_eq!(book.meanings().len(), if is_epub3 { 2 } else { 1 });
            book.set_meaning(&a, None, "").unwrap();
            assert_eq!(book.meanings(), [meaning("preface", &b)]);
            book.set_meaning(&b, None, "").unwrap();
            assert_eq!(book.text(file).unwrap(), before);
        }
    }

    #[test]
    fn it_is_written_as_the_rest_of_the_file() {
        let (mut book, file) = (new(), Target::file(A));
        book.set_meaning(&file, Some(("cover", "Capa")), "Marcos").unwrap();
        book.set_meaning(&Target::file(B), Some(("part", "Parte")), "").unwrap();
        let expected = r##"
  <nav epub:type="landmarks" id="landmarks" hidden="">
    <h2>Marcos</h2>
    <ol>
      <li>
        <a epub:type="cover" href="Texto/a.xhtml">Capa</a>
      </li>
      <li>
        <a epub:type="part" href="Texto/b%20b.xhtml">Parte</a>
      </li>
    </ol>
  </nav>
</body>"##;
        let nav = book.text("O/nav.xhtml").unwrap();
        assert!(nav.contains(expected), "{nav}");
        let mut book = old();
        book.set_meaning(&file, Some(("cover", "Capa")), "").unwrap();
        let guide = "</spine>\n  <guide>\n    \
            <reference type=\"cover\" title=\"Capa\" href=\"Texto/a.xhtml\"/>\n  </guide>";
        let opf = book.text("O/livro.opf").unwrap();
        assert!(opf.contains(guide), "{opf}");
    }

    #[test]
    fn a_book_with_nowhere_to_say_it_refuses() {
        let mut book = new();
        let opf = book.text("O/livro.opf").unwrap();
        book.set_text("O/livro.opf", &opf.replace(" properties='nav'", ""));
        let refused = book.set_meaning(&Target::file(A), Some(("cover", "C")), "M");
        assert_eq!(refused, Err(Refusal::NoNavigation));
    }
}
