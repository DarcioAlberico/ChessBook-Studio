//! Files that come into the book from disk, with those they need.

use std::collections::{HashMap, VecDeque};
use std::fs;
use std::path::{Path, PathBuf};

use crate::files::New;
use crate::links::{Language, links, redirect};
use crate::{Book, Kind, Refusal, files, path, text};

impl Book {
    /// The files of the book that others of the same name on disk could replace:
    /// images, fonts and the like.
    pub fn replaceable(&self, sources: &[PathBuf]) -> Vec<String> {
        let found = sources.iter().filter_map(|source| {
            let name = name(source);
            is_media(Kind::of(&name, None)).then(|| self.of_name(&name))?
        });
        found.collect()
    }

    /// Adds files from disk, the chapters after `after` or else last, and with
    /// them the images, styles and fonts they use. One that is
    /// [replaceable](Book::replaceable) takes the place of the present one, or
    /// with `replace` false is left out. Gives the paths of the files, those in
    /// `sources` first.
    pub fn import(
        &mut self,
        sources: &[PathBuf],
        after: Option<&str>,
        replace: bool,
    ) -> Result<Vec<String>, Refusal> {
        let mut coming = Coming { book: self, replace, places: HashMap::new(), files: Vec::new() };
        let mut waiting: VecDeque<(PathBuf, bool)> =
            sources.iter().map(|source| (source.clone(), true)).collect();
        while let Some((source, is_chosen)) = waiting.pop_front() {
            let needed = coming.take(&source, is_chosen)?;
            waiting.extend(needed.into_iter().map(|source| (source, false)));
        }
        let files = coming.finish();
        let paths = files.iter().map(|(new, _)| new.path.clone()).collect();
        let (new, others): (Vec<_>, Vec<_>) = files.into_iter().partition(|(_, is_new)| *is_new);
        self.add(new.into_iter().map(|(new, _)| new).collect(), after)?;
        for (New { path, data }, _) in others {
            self.replace(&path, data);
        }
        Ok(paths)
    }

    fn of_name(&self, name: &str) -> Option<String> {
        let mut paths = self.paths().filter(|path| !self.is_fixed(path));
        paths.find(|path| path::name(path).to_lowercase() == name.to_lowercase()).map(Into::into)
    }
}

struct Coming<'a> {
    book: &'a Book,
    replace: bool,
    /// Where in the book each file on disk goes.
    places: HashMap<PathBuf, String>,
    files: Vec<Arriving>,
}

struct Arriving {
    source: PathBuf,
    path: String,
    data: Vec<u8>,
    is_new: bool,
}

impl Coming<'_> {
    /// Finds a file its place and gives the ones it needs.
    fn take(&mut self, source: &Path, is_chosen: bool) -> Result<Vec<PathBuf>, Refusal> {
        let outside = |reason: String| Refusal::Outside(format!("{}: {reason}", source.display()));
        let source = fs::canonicalize(source).map_err(|error| outside(error.to_string()))?;
        if self.places.contains_key(&source) {
            return Ok(Vec::new());
        }
        let name = name(&source);
        files::check_name(&name)?;
        let kind = Kind::of(&name, None);
        if matches!(kind, Kind::Package | Kind::Contents) {
            return Err(outside("OPF, NCX".into()));
        }
        let data = fs::read(&source).map_err(|error| outside(error.to_string()))?;
        let present = self.book.of_name(&name);
        let is_same = |path: &String| self.book.bytes(path).is_some_and(|it| *it == *data);
        let (path, is_new) = match present {
            Some(path) if is_chosen && is_media(kind) => {
                if !self.replace {
                    self.places.insert(source, path);
                    return Ok(Vec::new());
                }
                (path, false)
            }
            // It is there already.
            Some(path) if !is_chosen && is_same(&path) => {
                self.places.insert(source, path);
                return Ok(Vec::new());
            }
            _ => {
                let others: Vec<String> = self.files.iter().map(|it| it.path.clone()).collect();
                let name = self.book.free_name(&name, &others);
                (format!("{}{name}", self.book.folder_for(kind)), true)
            }
        };
        let needed = needed(&source, kind, &data);
        self.places.insert(source.clone(), path.clone());
        self.files.push(Arriving { source, path, data, is_new });
        Ok(needed)
    }

    /// The files with their links leading to where the others are now.
    fn finish(self) -> Vec<(New, bool)> {
        let Coming { places, files, .. } = self;
        let finished = files.into_iter().map(|Arriving { source, path, mut data, is_new }| {
            let language = language(Kind::of(&path, None));
            let changed = language.zip(text::decode(&data)).and_then(|(language, text)| {
                redirect(&text, language, |address| {
                    let place = places.get(&on_disk(&source, address)?)?;
                    let new = path::encode(&path::relative(path::folder(&path), place));
                    (new != address).then_some(new)
                })
            });
            if let Some(text) = changed {
                data = text::encode(&text);
            }
            (New { path, data }, is_new)
        });
        finished.collect()
    }
}

/// What a file of the book would be called.
fn name(source: &Path) -> String {
    source.file_name().unwrap_or_default().to_string_lossy().trim_start_matches('.').to_string()
}

fn is_media(kind: Kind) -> bool {
    matches!(kind, Kind::Image | Kind::Drawing | Kind::Font | Kind::Audio | Kind::Video)
}

fn language(kind: Kind) -> Option<Language> {
    match kind {
        Kind::Chapter | Kind::Drawing => Some(Language::Markup),
        Kind::Style => Some(Language::Css),
        _ => None,
    }
}

/// The files on disk that `source` shows or is styled by. Not the pages it only
/// leads to.
fn needed(source: &Path, kind: Kind, data: &[u8]) -> Vec<PathBuf> {
    let Some((language, text)) = language(kind).zip(text::decode(data)) else {
        return Vec::new();
    };
    let is_needed = |path: &PathBuf| {
        let kind = Kind::of(&name(path), None);
        is_media(kind) || matches!(kind, Kind::Style | Kind::Script)
    };
    let links = links(&text, language).into_iter();
    links.filter_map(|link| on_disk(source, &link.address)).filter(is_needed).collect()
}

/// The file on disk a link of `source` leads to, if there is one.
fn on_disk(source: &Path, address: &str) -> Option<PathBuf> {
    let link = path::decode(address);
    // Neither a site nor a file of another computer or drive.
    if link.contains([':', '\\']) || link.starts_with('/') {
        return None;
    }
    let path = source.parent()?.join(link);
    path.is_file().then(|| fs::canonicalize(path).ok()).flatten()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Blank;

    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str, files: &[(&str, &str)]) -> Folder {
            let root =
                std::env::temp_dir().join(format!("studio-import-{}-{name}", std::process::id()));
            for (path, text) in files {
                let path = root.join(path);
                fs::create_dir_all(path.parent().unwrap()).unwrap();
                fs::write(path, text).unwrap();
            }
            Folder(root)
        }

        fn files(&self, names: &[&str]) -> Vec<PathBuf> {
            names.iter().map(|name| self.0.join(name)).collect()
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn book() -> Book {
        let blank = Blank {
            is_epub3: true,
            language: "pt",
            title: "",
            contents: "",
            landmarks: "",
            start: "",
        };
        Book::create(&blank)
    }

    #[test]
    fn a_chapter_brings_what_it_uses_and_its_links_follow() {
        let folder = Folder::new(
            "chapter",
            &[
                (
                    "um.html",
                    "<link href='css/a.css'/><a href='dois.html#x'/><a href='fora.html'/>\
                     <img src='fig/a%20b.png'/><img src='falta.png'/><a href='texto.txt'/>",
                ),
                ("dois.html", "<img src='fig/a b.png'/>"),
                ("fora.html", ""),
                ("texto.txt", ""),
                ("css/a.css", "@font-face{src:url(../f.ttf)} p{background:url('../um.html')}"),
                ("fig/a b.png", "png"),
                ("f.ttf", "ttf"),
            ],
        );
        let mut book = book();
        let first = "OEBPS/Text/Section0001.xhtml";
        let sources = folder.files(&["um.html", "dois.html"]);
        let added = book.import(&sources, Some(first), true).unwrap();
        let expected = [
            "OEBPS/Text/um.html",
            "OEBPS/Text/dois.html",
            "OEBPS/Styles/a.css",
            "OEBPS/Images/a b.png",
            "OEBPS/Fonts/f.ttf",
        ];
        assert_eq!(added, expected);
        assert_eq!(book.package().spine[..3], [first, expected[0], expected[1]]);
        assert_eq!(
            book.text(expected[0]).unwrap(),
            "<link href='../Styles/a.css'/><a href='dois.html#x'/><a href='fora.html'/>\
             <img src='../Images/a%20b.png'/><img src='falta.png'/><a href='texto.txt'/>"
        );
        assert_eq!(
            book.text(expected[2]).unwrap(),
            "@font-face{src:url(../Fonts/f.ttf)} p{background:url('../Text/um.html')}"
        );
        // Again, and what it uses is there already.
        let again = book.import(&sources[1..], None, true).unwrap();
        assert_eq!(again, ["OEBPS/Text/dois0001.html"]);
        assert!(book.text(&again[0]).unwrap().contains("../Images/a%20b.png"));
    }

    #[test]
    fn an_image_of_the_same_name_is_replaced_only_if_told_to() {
        let folder = Folder::new("image", &[("A.png", "nova"), ("b.png", "b")]);
        let sources = folder.files(&["A.png", "b.png"]);
        let mut book = book();
        book.add(vec![New { path: "OEBPS/Images/a.png".into(), data: b"velha".into() }], None)
            .unwrap();
        assert_eq!(book.replaceable(&sources), ["OEBPS/Images/a.png"]);
        assert_eq!(book.import(&sources, None, false).unwrap(), ["OEBPS/Images/b.png"]);
        assert_eq!(&*book.bytes("OEBPS/Images/a.png").unwrap(), b"velha");
        let listed = book.package().items.len();
        assert_eq!(book.import(&sources[..1], None, true).unwrap(), ["OEBPS/Images/a.png"]);
        assert_eq!(&*book.bytes("OEBPS/Images/a.png").unwrap(), b"nova");
        assert_eq!(book.package().items.len(), listed);
    }

    #[test]
    fn a_file_that_cannot_come_stops_the_others() {
        let folder = Folder::new("refused", &[("a.png", "a"), ("toc.ncx", "")]);
        let mut book = book();
        for other in ["toc.ncx", "falta.png"] {
            let refused = book.import(&folder.files(&["a.png", other]), None, true);
            assert!(matches!(refused, Err(Refusal::Outside(_))));
        }
        assert!(!book.is_modified());
    }

    #[test]
    fn a_page_reaches_no_other_computer() {
        let source = Path::new("a/b.html");
        for address in ["//x/y/a.png", "%5C%5Cx%5Cy%5Ca.png", "file:///a.png", "C%3A/a.png"] {
            assert_eq!(on_disk(source, address), None);
        }
    }
}
