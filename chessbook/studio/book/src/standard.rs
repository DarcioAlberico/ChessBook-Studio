//! The book in the shape Sigil gives one: where each kind of file goes, how it
//! is named, and what an EPUB 3 has for the readers of an EPUB 2.

use std::collections::{BTreeMap, HashSet};

use crate::check::misread;
use crate::contents::{Target, child, nav};
use crate::escape::escape;
use crate::links::splice;
use crate::tree::{Change, Tree};
use crate::{Book, Kind, Refusal, opf, path};

/// The folder of the package document, and of the others under it.
const ROOT: &str = "OEBPS/";

impl Book {
    /// Where each file goes for the book to be as Sigil makes them, but for the
    /// ones that are there. `move_files` takes them.
    pub fn standard_places(&self) -> Result<BTreeMap<String, String>, Refusal> {
        self.check_whole()?;
        let contents = self.ncx();
        let mut taken: HashSet<String> = ["content.opf", "toc.ncx"].map(String::from).into();
        let mut places = BTreeMap::new();
        for path in self.paths().filter(|path| !self.is_fixed(path)) {
            let to = if self.opf() == Some(path) {
                format!("{ROOT}content.opf")
            } else if contents.as_deref() == Some(path) {
                format!("{ROOT}toc.ncx")
            } else if self.package().item(path).is_some() {
                let folder = match self.kind(path) {
                    Kind::Chapter => "Text",
                    Kind::Style => "Styles",
                    Kind::Image | Kind::Drawing => "Images",
                    Kind::Font => "Fonts",
                    Kind::Audio => "Audio",
                    Kind::Video => "Video",
                    _ => "Misc",
                };
                format!("{ROOT}{folder}/{}", unique(path::name(path), &mut taken))
            } else {
                continue;
            };
            places.insert(path.to_string(), to);
        }
        places.retain(|from, to| from != to);
        Ok(places)
    }

    /// The files whose names do not end as their types would have it, and the
    /// paths that do.
    pub fn standard_names(&self) -> Result<BTreeMap<String, String>, Refusal> {
        self.check_whole()?;
        let new = |path: &str| {
            let name = path::name(path);
            let (stem, present) = name.rsplit_once('.').unwrap_or((name, ""));
            let declared = self.package().item(path)?.media_type.as_str();
            let extension = extension(declared)?;
            // Such as `.mp3`, which is as good as any.
            let is_known = crate::media_type(path) == declared && extension != "xhtml";
            (extension != present && !is_known).then(|| format!("{stem}.{extension}"))
        };
        let changed: Vec<(&str, String)> =
            self.paths().filter_map(|path| Some((path, new(path)?))).collect();
        let is_staying = |path: &&str| !changed.iter().any(|(changed, _)| changed == path);
        let mut taken: HashSet<String> =
            self.paths().filter(is_staying).map(|path| path::name(path).to_lowercase()).collect();
        let place = |(path, name): &(&str, String)| {
            (path.to_string(), format!("{}{}", path::folder(path), unique(name, &mut taken)))
        };
        Ok(changed.iter().map(place).collect())
    }

    /// Refuses a book with a mistake that would leave its links behind.
    fn check_whole(&self) -> Result<(), Refusal> {
        self.check_package()?;
        let is_wrong = |path: &&str| match self.kind(path) {
            Kind::Chapter => self.text(path).is_none_or(|text| misread(&text).is_some()),
            Kind::Contents => self.text(path).is_none_or(|text| !Tree::xml(&text).is_sound),
            _ => false,
        };
        match self.paths().find(is_wrong) {
            Some(path) => Err(Refusal::Broken(path.into())),
            None => Ok(()),
        }
    }

    /// Has the package document say what is in each chapter, and which image is
    /// on the cover.
    pub fn update_properties(&mut self) -> Result<(), Refusal> {
        self.whole(|book| {
            book.need_epub3()?;
            let chapters: Vec<String> = book.chapters().iter().map(|it| it.to_string()).collect();
            book.refresh_properties(&chapters.iter().map(String::as_str).collect::<Vec<_>>())?;
            let old = book.opf_text();
            let Some(cover) = opf::cover(&Tree::xml(&old)) else { return Ok(()) };
            let new = opf::set_properties(&old, |id, present| {
                if id == cover && !present.split_whitespace().any(|it| it == "cover-image") {
                    format!("{present} cover-image").trim().to_string()
                } else {
                    present.to_string()
                }
            });
            book.set_opf(&old, new);
            Ok(())
        })
    }

    /// Has the navigation document read after the chapters, or not in its turn
    /// when `is_linear` says so. `None` takes it out of the reading order.
    pub fn read_nav(&mut self, is_linear: Option<bool>) -> Result<(), Refusal> {
        self.check_package()?;
        self.need_epub3()?;
        let package = self.package();
        let nav = package.nav().and_then(|nav| package.item(nav)).ok_or(Refusal::NoNavigation)?;
        let (id, source) = (nav.id.clone(), self.opf_text());
        let tree = Tree::xml(&source);
        let mut entries = tree.elements.iter().filter(|it| it.name == "itemref");
        let entry = entries.find(|it| tree.value(it, "idref").as_deref() == Some(&id));
        let change: Option<Change> = match (entry, is_linear) {
            (None, None) => None,
            (Some(entry), None) => {
                if package.spine.len() < 2 {
                    return Err(Refusal::LastChapter);
                }
                Some((opf::with_space(&source, entry.whole.clone()), String::new()))
            }
            (Some(entry), Some(is_linear)) => {
                tree.set(entry, "linear", (!is_linear).then_some("no"))
            }
            (None, Some(is_linear)) => tree.find("spine").map(|spine| {
                let space = match tree.children(spine).last() {
                    Some(last) => tree.space(last).to_string(),
                    None => format!("{}  ", tree.space(spine)),
                };
                let linear = if is_linear { "" } else { " linear=\"no\"" };
                let (prefix, id) = (spine.prefix, escape(&id));
                tree.append(spine, &format!("{space}<{prefix}itemref idref=\"{id}\"{linear}/>"))
            }),
        };
        let new = splice(&source, change.into_iter().collect());
        self.set_opf(&source, new);
        Ok(())
    }

    /// Makes from the navigation document what an EPUB 2 has in its place: the
    /// NCX and the guide.
    pub fn make_ncx(&mut self) -> Result<(), Refusal> {
        self.whole(|book| {
            book.need_epub3()?;
            let Some(from) = book.package().nav().map(str::to_string) else {
                return Err(Refusal::NoNavigation);
            };
            if book.ncx().is_none() {
                book.add_ncx()?;
            }
            book.set_contents(&book.contents(), "")?;
            let text = book.text(&from).unwrap_or_default();
            let tree = Tree::new(&text);
            book.write_pages(&tree, &from);
            let mut guide: Vec<(String, Target, String)> = Vec::new();
            for link in nav(&tree, "landmarks").into_iter().flat_map(|nav| tree.inside(nav)) {
                let kind = tree.attributes(link).find(|(name, _)| *name == "epub:type");
                if let (Some((_, code)), Some(href)) = (kind, tree.value(link, "href")) {
                    let target = book.read_target(&from, &href);
                    guide.push((guide_code(&code), target, tree.read(link.inner.clone())));
                }
            }
            book.set_guide(&guide);
            Ok(())
        })
    }

    /// Has the NCX say which are the pages of the printed book, if the
    /// navigation document does.
    fn write_pages(&mut self, tree: &Tree, from: &str) {
        let Some(ncx) = self.ncx() else { return };
        let list = nav(tree, "page-list").and_then(|nav| child(tree, nav, &["ol"]));
        let links = list.into_iter().flat_map(|list| tree.inside(list));
        let source = self.text(&ncx).unwrap_or_default();
        let old = Tree::xml(&source);
        let Some(map) = old.find("navMap") else { return };
        let prefix = map.prefix;
        let first = old.elements.iter().filter(|it| it.name == "navPoint").count();
        let mut pages = String::new();
        let mut count = 0;
        for link in links.filter(|it| it.name == "a") {
            let Some(href) = tree.value(link, "href") else { continue };
            count += 1;
            let (number, title) = (first + count, escape(&tree.read(link.inner.clone())));
            let href = self.link(&ncx, &self.read_target(from, &href));
            pages.push_str(&format!(
                "\n    <{prefix}pageTarget id=\"page-{count}\" type=\"normal\" value=\"{title}\" \
                 playOrder=\"{number}\">\n      <{prefix}navLabel><{prefix}text>{title}\
                 </{prefix}text></{prefix}navLabel>\n      <{prefix}content src=\"{href}\"/>\n    \
                 </{prefix}pageTarget>"
            ));
        }
        let mut changes: Vec<Change> = Vec::new();
        if let Some(present) = old.find("pageList") {
            changes.push((opf::with_space(&source, present.whole.clone()), String::new()));
        }
        if count > 0 {
            let pages = format!("\n  <{prefix}pageList>{pages}\n  </{prefix}pageList>");
            changes.push((map.whole.end..map.whole.end, pages));
        }
        for (name, value) in [("dtb:totalPageCount", count), ("dtb:maxPageNumber", count)] {
            let is_it = |it: &&crate::tree::Element| old.written(it, "name") == Some(name);
            if let Some(meta) = old.elements.iter().find(is_it) {
                changes.extend(old.set(meta, "content", Some(&value.to_string())));
            }
        }
        changes.sort_by_key(|(range, _)| (range.start, range.end));
        let new = splice(&source, changes);
        if new != source {
            self.write_text(&ncx, new);
            self.touch();
        }
    }

    /// Has the guide say this and nothing else.
    fn set_guide(&mut self, guide: &[(String, Target, String)]) {
        let source = self.opf_text();
        let tree = Tree::xml(&source);
        let Some(spine) = tree.find("spine") else { return };
        let (prefix, space) = (spine.prefix, tree.space(spine));
        let opf = self.opf().unwrap_or_default();
        let entries: String = guide
            .iter()
            .map(|(code, target, title)| {
                let (code, title, href) = (escape(code), escape(title), self.link(opf, target));
                format!(
                    "{space}  <{prefix}reference type=\"{code}\" title=\"{title}\" \
                     href=\"{href}\"/>"
                )
            })
            .collect();
        let written = if guide.is_empty() {
            String::new()
        } else {
            format!("{space}<{prefix}guide>{entries}{space}</{prefix}guide>")
        };
        let change = match tree.find("guide") {
            Some(present) => (opf::with_space(&source, present.whole.clone()), written),
            None => (spine.whole.end..spine.whole.end, written),
        };
        let new = splice(&source, vec![change]);
        self.set_opf(&source, new);
    }

    /// Takes out of an EPUB 3 what only the readers of an EPUB 2 look at.
    pub fn drop_ncx(&mut self) -> Result<(), Refusal> {
        self.whole(|book| {
            book.need_epub3()?;
            if book.package().nav().is_none() {
                return Err(Refusal::NoNavigation);
            }
            while let Some(ncx) = book.ncx() {
                book.remove(&[ncx])?;
            }
            book.set_guide(&[]);
            Ok(())
        })
    }

    /// Has the id of each file in the package be made of its name, with what
    /// refers to it.
    pub fn rebase_ids(&mut self) -> Result<(), Refusal> {
        self.check_package()?;
        let old = self.opf_text();
        self.set_opf(&old, opf::rebase(&old));
        Ok(())
    }

    /// Has the package say of each file the type its name has.
    pub fn update_media_types(&mut self) -> Result<(), Refusal> {
        self.check_package()?;
        let old = self.opf_text();
        let new = opf::set_types(&old, |link, present| {
            let own = crate::media_type(&path::decode(link));
            (own != UNKNOWN && own != present).then(|| own.to_string())
        });
        self.set_opf(&old, new);
        Ok(())
    }

    fn need_epub3(&self) -> Result<(), Refusal> {
        if self.package().is_epub3() { Ok(()) } else { Err(Refusal::NotEpub3) }
    }

    fn set_opf(&mut self, old: &str, new: String) {
        if new != old {
            self.write_opf(new);
            self.touch();
        }
    }
}

/// The type of a file whose name says nothing.
const UNKNOWN: &str = "application/octet-stream";

/// What the guide calls a landmark.
fn guide_code(landmark: &str) -> String {
    const SAME: [&str; 13] = [
        "bibliography",
        "colophon",
        "copyright-page",
        "cover",
        "dedication",
        "epigraph",
        "foreword",
        "glossary",
        "index",
        "loi",
        "lot",
        "preface",
        "toc",
    ];
    match landmark.trim() {
        "acknowledgments" => "acknowledgements".into(),
        "bodymatter" => "text".into(),
        "titlepage" => "title-page".into(),
        code if SAME.contains(&code) => code.into(),
        code => format!("other.{code}"),
    }
}

/// `name`, or one like it with a number when it is taken. It is taken then.
fn unique(name: &str, taken: &mut HashSet<String>) -> String {
    let (stem, extension) = match name.rfind('.') {
        Some(dot) => name.split_at(dot),
        None => (name, ""),
    };
    let mut new = name.to_string();
    let mut number = 1;
    while !taken.insert(new.to_lowercase()) {
        new = format!("{stem}_{number:03}{extension}");
        number += 1;
    }
    new
}

/// How the name of a file of this type ends in a book of Sigil.
fn extension(media_type: &str) -> Option<&'static str> {
    Some(match media_type {
        "application/oebps-package+xml" => "opf",
        "application/x-dtbncx+xml" => "ncx",
        "application/smil+xml" => "smil",
        "application/pls+xml" => "pls",
        "application/xhtml+xml" | "application/x-dtbook+xml" | "text/html" => "xhtml",
        "text/css" => "css",
        "application/adobe-page-template+xml" | "application/vnd.adobe-page-template+xml" => "xpgt",
        "application/oebps-page-map+xml"
        | "application/vnd.adobe-page-map+xml"
        | "vnd.apple.ibooks+xml"
        | "application/xml"
        | "text/xml" => "xml",
        "application/pdf" => "pdf",
        "image/bmp" => "bmp",
        "image/gif" => "gif",
        "image/jpeg" => "jpg",
        "image/png" => "png",
        "image/svg+xml" => "svg",
        "image/tiff" => "tif",
        "image/webp" => "webp",
        "image/avif" => "avif",
        "image/jxl" => "jxl",
        "font/otf"
        | "application/vnd.ms-opentype"
        | "application/x-font-otf"
        | "application/x-font-opentype"
        | "application/x-opentype-font"
        | "application/font-otf" => "otf",
        "font/ttf"
        | "application/x-font-ttf"
        | "application/x-font-truetype"
        | "application/x-truetype-font"
        | "application/font-ttf" => "ttf",
        "font/collection" | "application/x-font-truetype-collection" => "ttc",
        "font/woff" | "application/font-woff" => "woff",
        "font/woff2" | "application/font-woff2" => "woff2",
        "application/javascript" | "application/x-javascript" | "text/javascript" => "js",
        "application/json" => "json",
        "text/plain" => "txt",
        "application/x-chess-pgn" => "pgn",
        "text/x-fen" => "fen",
        "text/x-epd" => "epd",
        "audio/mpeg" | "audio/mp3" => "mp3",
        "audio/mp4" => "m4a",
        "audio/ogg" => "ogg",
        "audio/opus" => "opus",
        "video/mp4" => "mp4",
        "video/ogg" => "ogv",
        "video/webm" => "webm",
        "text/vtt" => "vtt",
        "application/ttml+xml" => "ttml",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::contents::tests::{new, old};

    fn loose() -> Book {
        const OPF: &str = r#"<package version="3.0"><metadata><meta name="cover" content="c"/></metadata>
          <manifest>
            <item id="n" href="nav.html" media-type="application/xhtml+xml" properties="nav"/>
            <item id="a" href="Um/a.html" media-type="application/xhtml+xml"/>
            <item id="b" href="Dois/A.xhtml" media-type="application/xhtml+xml"/>
            <item id="c" href="capa.jpeg" media-type="image/jpeg"/>
            <item id="s" href="som.dat" media-type="audio/mpeg"/></manifest>
          <spine><itemref idref="a"/><itemref idref="b"/></spine></package>"#;
        let nav = "<html xmlns:epub='e'><head><title>t</title></head><body><nav epub:type='toc'><ol><li><a href='Um/a.html'>A</a></li></ol>\
            </nav><nav epub:type='landmarks'><ol><li><a epub:type='bodymatter' \
            href='Um/a.html#x'>Texto</a></li></ol></nav><nav epub:type='page-list'><ol><li>\
            <a href='Dois/A.xhtml#p7'>7</a></li></ol></nav></body></html>";
        let files = [
            ("livro.opf", OPF),
            ("nav.html", nav),
            (
                "Um/a.html",
                "<html><head><title>t</title></head><body><p id='x'><img src='../capa.jpeg' alt=''/></p></body></html>",
            ),
            (
                "Dois/A.xhtml",
                "<html><head><title>t</title></head><body><audio src='https://a.b/c.mp3'/><math/><p id='p7'/></body></html>",
            ),
            ("capa.jpeg", "x"),
            ("som.dat", "x"),
            ("solto.txt", "x"),
        ];
        Book::new(files.map(|(path, data)| (path.into(), data.into())).into())
    }

    fn paths(book: &Book) -> Vec<&str> {
        book.paths().collect()
    }

    #[test]
    fn each_file_goes_where_sigil_has_its_kind() {
        let mut book = loose();
        book.move_files(&book.standard_places().unwrap()).unwrap();
        let expected = [
            "OEBPS/Audio/som.dat",
            "OEBPS/Images/capa.jpeg",
            "OEBPS/Text/A.xhtml",
            "OEBPS/Text/a.html",
            "OEBPS/Text/nav.html",
            "OEBPS/content.opf",
            "solto.txt",
        ];
        assert_eq!(paths(&book), expected);
        assert!(book.text("OEBPS/Text/a.html").unwrap().contains("'../Images/capa.jpeg'"));
        assert!(book.standard_places().unwrap().is_empty());
        // Two names that only their folders told apart.
        let mut taken = HashSet::new();
        let names = ["a.png", "A.png", "a.png"].map(|name| unique(name, &mut taken));
        assert_eq!(names, ["a.png", "A_001.png", "a_002.png"]);
    }

    #[test]
    fn a_name_ends_as_its_type_says() {
        let book = loose();
        let new: Vec<_> = book.standard_names().unwrap().into_values().collect();
        // The other one is `A.xhtml`.
        assert_eq!(new, ["Um/a_001.xhtml", "nav.xhtml", "som.mp3"]);
    }

    #[test]
    fn a_book_with_a_mistake_is_left_as_it_is() {
        let mut book = loose();
        book.set_text("Um/a.html", "<html><head><title>t</title></head><body><p></body></html>");
        assert_eq!(book.standard_places(), Err(Refusal::Broken("Um/a.html".into())));
        assert_eq!(book.standard_names(), Err(Refusal::Broken("Um/a.html".into())));
    }

    #[test]
    fn the_package_says_what_the_files_have() {
        let mut book = loose();
        book.update_properties().unwrap();
        let of = |path: &str| book.package().item(path).unwrap().properties.clone();
        assert_eq!(of("Dois/A.xhtml"), "mathml remote-resources");
        assert_eq!((of("capa.jpeg").as_str(), of("nav.html").as_str()), ("cover-image", "nav"));
        assert_eq!(of("Um/a.html"), "");
        assert_eq!(old().update_properties(), Err(Refusal::NotEpub3));
    }

    #[test]
    fn the_ids_become_the_names_and_the_types_what_the_files_are() {
        const OPF: &str = r##"<package version="3.0" unique-identifier="a.xhtml">
          <metadata xmlns:dc="d"><dc:identifier id="a.xhtml">x</dc:identifier>
            <meta name="cover" content="i"/><meta refines="#t1" property="p">1</meta></metadata>
          <manifest><item id="t1" href="a.xhtml" media-type="text/html" fallback="i"/>
            <item id="b.xhtml" href="b.xhtml" media-type="application/xhtml+xml"/>
            <item id="i" href="1%20a.png" media-type="image/x"/>
            <item id="o" href="solto.dat" media-type="nada/x"/></manifest>
          <spine toc="t1"><itemref idref="t1"/><itemref idref="b.xhtml"/></spine></package>"##;
        let files =
            ["a.xhtml", "b.xhtml", "1 a.png", "solto.dat"].map(|it| (it.into(), "x".into()));
        let files = files.into_iter().chain([("livro.opf".into(), OPF.into())]);
        let mut book = Book::new(files.collect());
        book.rebase_ids().unwrap();
        let opf = book.text("livro.opf").unwrap();
        for expected in [
            // The id of another thing is not taken.
            r#"<item id="a.xhtml-2" href="a.xhtml" media-type="text/html" fallback="x1_a.png"/>"#,
            r#"<item id="b.xhtml""#,
            r#"<item id="solto.dat""#,
            r#"<meta name="cover" content="x1_a.png"/>"#,
            r##"refines="#a.xhtml-2""##,
            r#"<spine toc="a.xhtml-2"><itemref idref="a.xhtml-2"/><itemref idref="b.xhtml"/>"#,
        ] {
            assert!(opf.contains(expected), "{expected} in {opf}");
        }
        assert_eq!(book.package().spine, ["a.xhtml", "b.xhtml"]);
        let revision = book.revision();
        book.rebase_ids().unwrap();
        assert_eq!(book.revision(), revision);
        book.update_media_types().unwrap();
        let of = |path: &str| book.package().item(path).unwrap().media_type.clone();
        assert_eq!(of("a.xhtml"), "application/xhtml+xml");
        assert_eq!((of("1 a.png").as_str(), of("solto.dat").as_str()), ("image/png", "nada/x"));
    }

    #[test]
    fn the_navigation_is_read_when_the_user_says() {
        let mut book = loose();
        let start = book.text("livro.opf").unwrap();
        book.read_nav(Some(false)).unwrap();
        assert!(book.text("livro.opf").unwrap().contains("<itemref idref=\"n\" linear=\"no\"/>"));
        book.read_nav(Some(true)).unwrap();
        assert!(book.text("livro.opf").unwrap().contains("<itemref idref=\"n\"/>"));
        assert_eq!(book.package().spine.last().unwrap(), "nav.html");
        book.read_nav(None).unwrap();
        assert_eq!(book.text("livro.opf").unwrap(), start);
    }

    #[test]
    fn an_older_reader_gets_the_contents_the_pages_and_the_guide() {
        let mut book = loose();
        let start = (paths(&book).join(" "), book.text("livro.opf").unwrap());
        for _ in 0..2 {
            // Twice gives the same as once.
            book.make_ncx().unwrap();
        }
        let ncx = book.text("toc.ncx").unwrap();
        assert_eq!(ncx.matches("<navPoint ").count(), 1);
        assert_eq!(ncx.matches("<pageTarget ").count(), 1);
        assert!(ncx.contains("<content src=\"Dois/A.xhtml#p7\"/>"), "{ncx}");
        assert!(ncx.contains("name=\"dtb:totalPageCount\" content=\"1\""));
        let opf = book.text("livro.opf").unwrap();
        let reference = "<reference type=\"text\" title=\"Texto\" href=\"Um/a.html#x\"/>";
        assert_eq!(opf.matches(reference).count(), 1, "{opf}");
        assert!(opf.contains("<spine toc="));
        book.drop_ncx().unwrap();
        assert_eq!((paths(&book).join(" "), book.text("livro.opf").unwrap()), start);
        assert_eq!(old().drop_ncx(), Err(Refusal::NotEpub3));
        assert!(new().make_ncx().is_ok());
    }
}
