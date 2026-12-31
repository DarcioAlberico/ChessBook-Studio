//! The style sheets and the scripts that chapters have links to in their heads,
//! and in which order.

use std::ops::Range;

use crate::links::splice;
use crate::opf::with_space;
use crate::tree::{Change, Element, Tree};
use crate::{Book, Kind, Refusal, escape, path};

/// A file that chapters may have a link to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Attached {
    pub path: String,
    /// How many of the chapters asked about have one.
    pub count: usize,
}

impl Book {
    /// The files of a kind, which is of style sheets or of scripts. The ones
    /// that all the chapters have links to are first, in the order the first of
    /// them has them.
    pub fn attachable(&self, kind: Kind, chapters: &[String]) -> Vec<Attached> {
        let read = |path: &String| self.attached(kind, path);
        let found: Vec<Vec<String>> = chapters.iter().map(read).collect();
        let count = |path: &str| found.iter().filter(|all| all.iter().any(|it| it == path)).count();
        let first = found.first().into_iter().flatten().map(String::as_str);
        let mut order: Vec<&str> = first.filter(|path| count(path) == chapters.len()).collect();
        for path in self.paths().filter(|path| self.kind(path) == kind) {
            if !order.contains(&path) {
                order.push(path);
            }
        }
        let attached = |path: &str| Attached { path: path.into(), count: count(path) };
        order.into_iter().map(attached).collect()
    }

    /// The files of a kind a chapter has links to in its head, each once.
    pub fn attached(&self, kind: Kind, path: &str) -> Vec<String> {
        let text = self.text(path).unwrap_or_default();
        let tree = Tree::new(&text);
        let mut found = Vec::new();
        for (_, target) in self.links_of_head(&tree, path, kind) {
            if !found.contains(&target) {
                found.push(target);
            }
        }
        found
    }

    /// The elements of the head of a chapter that lead to files of a kind.
    fn links_of_head<'a>(
        &self,
        tree: &'a Tree,
        path: &str,
        kind: Kind,
    ) -> Vec<(&'a Element<'a>, String)> {
        let Some(head) = tree.find("head") else { return Vec::new() };
        let target = |element: &Element| {
            let key = match element.name {
                "link" if kind == Kind::Style && tree.has_word(element, "rel", "stylesheet") => {
                    "href"
                }
                "script" if kind == Kind::Script => "src",
                _ => return None,
            };
            let address = tree.value(element, key)?;
            self.target(path::folder(path), &address).filter(|target| self.kind(target) == kind)
        };
        tree.inside(head).filter_map(|element| Some((element, target(element)?))).collect()
    }

    /// Has the chapters have links to these files of a kind in this order, and
    /// to no others of the book. A link there is stays as it is written.
    pub fn attach(
        &mut self,
        kind: Kind,
        chapters: &[String],
        files: &[String],
    ) -> Result<(), Refusal> {
        self.whole(|book| {
            let mut changed = Vec::new();
            for path in chapters {
                if book.attached(kind, path) == files {
                    continue;
                }
                let text = book.text(path).unwrap_or_default();
                if crate::check::misread(&text).is_some() {
                    return Err(Refusal::Broken(path.clone()));
                }
                let new = book.with_attached(kind, path, &text, files);
                let new = new.ok_or_else(|| Refusal::Broken(path.clone()))?;
                book.write_text(path, new);
                changed.push(path.as_str());
            }
            if !changed.is_empty() {
                book.touch();
                book.refresh_properties(&changed)?;
            }
            Ok(())
        })
    }

    fn with_attached(
        &self,
        kind: Kind,
        path: &str,
        text: &str,
        files: &[String],
    ) -> Option<String> {
        let tree = Tree::new(text);
        let head = tree.find("head")?;
        let present = self.links_of_head(&tree, path, kind);
        let line = |file: &String| {
            let own = present.iter().find(|(_, target)| target == file);
            own.map_or_else(
                || {
                    let link = escape(&path::encode(&path::relative(path::folder(path), file)));
                    let prefix = head.prefix;
                    if kind == Kind::Style {
                        format!("<{prefix}link href=\"{link}\" type=\"text/css\" rel=\"stylesheet\"/>")
                    } else {
                        format!(
                            "<{prefix}script type=\"text/javascript\" src=\"{link}\"></{prefix}script>"
                        )
                    }
                },
                |(element, _)| text[element.whole.clone()].to_string(),
            )
        };
        let lines: Vec<String> = files.iter().map(line).collect();
        let mut changes: Vec<Change> = Vec::new();
        let mut old: Vec<Range<usize>> =
            present.iter().map(|(element, _)| element.whole.clone()).collect();
        if let Some((first, _)) = present.first().filter(|_| !lines.is_empty()) {
            // What is between them stays, and so do the rules they go before.
            let space = tree.space(first);
            let space = if space.contains('\n') { space } else { "" };
            changes.push((old.remove(0), lines.join(space)));
        } else if !lines.is_empty() {
            let last = tree.children(head).last();
            let space = last.map(|it| tree.space(it)).filter(|space| space.contains('\n'));
            let space = space.unwrap_or("\n  ");
            let new: String = lines.iter().map(|line| format!("{space}{line}")).collect();
            changes.push(tree.append(head, &new));
        }
        changes.extend(old.into_iter().map(|range| (with_space(text, range), String::new())));
        Some(splice(text, changes))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const OPF: &str = r#"<package version="3.0"><manifest>
        <item id="a" href="T/a.xhtml" media-type="application/xhtml+xml"/>
        <item id="b" href="T/b.xhtml" media-type="application/xhtml+xml"/>
        <item id="s" href="S/um dois.js" media-type="text/javascript"/>
        <item id="x" href="S/x.css" media-type="text/css"/>
        <item id="y" href="S/y.css" media-type="text/css"/>
        <item id="z" href="S/z.css" media-type="text/css"/>
        </manifest><spine><itemref idref="a"/><itemref idref="b"/></spine></package>"#;

    const A: &str = "<html xmlns=\"http://www.w3.org/1999/xhtml\">\n<head>\n  <title>a</title>\n  \
        <link rel=\"stylesheet\" href=\"../S/y.css\" media=\"print\"/>\n  \
        <link rel=\"next\" href=\"b.xhtml\"/>\n  \
        <link href=\"https://a.b/c.css\" rel=\"stylesheet\"/>\n  \
        <link rel=\"stylesheet\" href=\"../S/x.css\"/>\n  <style>p{}</style>\n</head>\n\
        <body/>\n</html>";
    const B: &str = "<html xmlns=\"http://www.w3.org/1999/xhtml\"><head><title>b</title>\
        <link rel=\"stylesheet\" href=\"../S/x.css\"/></head><body/></html>";

    fn book(b: &str) -> Book {
        let files = [
            ("livro.opf", OPF),
            ("T/a.xhtml", A),
            ("T/b.xhtml", b),
            ("S/um dois.js", ""),
            ("S/x.css", ""),
            ("S/y.css", ""),
            ("S/z.css", ""),
        ];
        Book::new(files.map(|(path, text)| (path.to_string(), text.into())).into())
    }

    fn all(files: &str) -> Vec<String> {
        files.split_whitespace().map(str::to_string).collect()
    }

    fn listed(book: &Book, chapters: &str) -> Vec<(String, usize)> {
        let found = book.attachable(Kind::Style, &all(chapters)).into_iter();
        found.map(|it| (it.path, it.count)).collect()
    }

    #[test]
    fn what_every_chapter_has_is_first_and_in_its_order() {
        let book = book(B);
        let own = |files: &[(&str, usize)]| -> Vec<(String, usize)> {
            files.iter().map(|(path, count)| (path.to_string(), *count)).collect()
        };
        let one = own(&[("S/y.css", 1), ("S/x.css", 1), ("S/z.css", 0)]);
        assert_eq!(listed(&book, "T/a.xhtml"), one);
        let both = own(&[("S/x.css", 2), ("S/y.css", 1), ("S/z.css", 0)]);
        assert_eq!(listed(&book, "T/a.xhtml T/b.xhtml"), both);
    }

    #[test]
    fn links_are_put_in_order_and_the_others_stay() {
        let mut book = book(B);
        let files = all("S/x.css S/z.css S/y.css");
        book.attach(Kind::Style, &all("T/a.xhtml T/b.xhtml"), &files).unwrap();
        assert_eq!(
            book.text("T/a.xhtml").unwrap(),
            "<html xmlns=\"http://www.w3.org/1999/xhtml\">\n<head>\n  <title>a</title>\n  \
             <link rel=\"stylesheet\" href=\"../S/x.css\"/>\n  \
             <link href=\"../S/z.css\" type=\"text/css\" rel=\"stylesheet\"/>\n  \
             <link rel=\"stylesheet\" href=\"../S/y.css\" media=\"print\"/>\n  \
             <link rel=\"next\" href=\"b.xhtml\"/>\n  \
             <link href=\"https://a.b/c.css\" rel=\"stylesheet\"/>\n  <style>p{}</style>\n\
             </head>\n<body/>\n</html>"
        );
        assert_eq!(book.attached(Kind::Style, "T/b.xhtml"), files);
        assert!(crate::check::misread(&book.text("T/b.xhtml").unwrap()).is_none());
        book.attach(Kind::Style, &all("T/a.xhtml T/b.xhtml"), &[]).unwrap();
        assert!(book.attached(Kind::Style, "T/a.xhtml").is_empty());
        assert!(book.text("T/a.xhtml").unwrap().contains("https://a.b/c.css"));
        assert!(book.text("T/b.xhtml").unwrap().contains("<title>b</title></head>"));
    }

    #[test]
    fn the_same_links_change_nothing() {
        let mut book = book(B);
        book.attach(Kind::Style, &all("T/a.xhtml"), &all("S/y.css S/x.css")).unwrap();
        assert!(!book.is_modified());
    }

    #[test]
    fn a_script_is_said_in_the_package() {
        let mut book = book(B);
        let script = ["S/um dois.js".to_string()];
        book.attach(Kind::Script, &all("T/b.xhtml"), &script).unwrap();
        let text = book.text("T/b.xhtml").unwrap();
        let link = "<script type=\"text/javascript\" src=\"../S/um%20dois.js\"></script>";
        assert!(text.contains(link), "{text}");
        let of = |book: &Book| book.package().item("T/b.xhtml").unwrap().properties.clone();
        assert_eq!(of(&book), "scripted");
        assert_eq!(book.attached(Kind::Script, "T/b.xhtml"), script);
        book.attach(Kind::Script, &all("T/b.xhtml"), &[]).unwrap();
        assert_eq!((of(&book).as_str(), book.text("T/b.xhtml").unwrap().as_str()), ("", B));
    }

    #[test]
    fn a_broken_chapter_stops_all_of_it() {
        let mut book = book("<html><head><title>b</head></html>");
        let done = book.attach(Kind::Style, &all("T/a.xhtml T/b.xhtml"), &all("S/z.css"));
        assert_eq!(done, Err(Refusal::Broken("T/b.xhtml".into())));
        assert_eq!(book.text("T/a.xhtml").unwrap(), A);
    }
}
