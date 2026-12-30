//! A book with nothing in it yet.

use std::collections::BTreeMap;

use time::OffsetDateTime;
use uuid::Uuid;

use crate::escape::escape;
use crate::layout::{Layout, Role};
use crate::{Book, Kind, files, opf, path};

/// What a new book says before its author says anything.
#[derive(Clone, Copy, Default)]
pub struct Blank<'a> {
    pub is_epub3: bool,
    /// Such as `pt-BR`.
    pub language: &'a str,
    pub title: &'a str,
    /// The headings of the navigation, and the name of the first chapter in it.
    pub contents: &'a str,
    pub landmarks: &'a str,
    pub start: &'a str,
    /// Where its files go, if not where Sigil has them.
    pub layout: Option<&'a Layout>,
    /// The chapter of the user, and the style of the navigation, for the ones
    /// that are not to be as they usually are.
    pub chapter: Option<&'a str>,
    pub nav_style: Option<&'a str>,
}

/// Where each file of a new book is.
struct Places {
    opf: String,
    /// The navigation of an EPUB 3 or the NCX of an EPUB 2.
    contents: String,
    style: String,
    chapters: Vec<String>,
}

impl Book {
    /// A book of one blank chapter, or of one for each folder of chapters. A
    /// layout that is not whole is not followed.
    pub fn create(blank: &Blank) -> Book {
        let is_epub3 = blank.is_epub3;
        let usual = Layout::usual(is_epub3);
        let layout = blank.layout.filter(|it| it.problems(is_epub3).is_empty()).unwrap_or(&usual);
        let homes = layout.homes();
        let named =
            |(place, folder): (usize, &str)| format!("{folder}Section{:04}.xhtml", place + 1);
        let of = |role| layout.find(role).unwrap_or_default().to_string();
        let places = Places {
            opf: of(Role::Opf),
            contents: of(if is_epub3 { Role::Nav } else { Role::Ncx }),
            style: format!("{}sgc-nav.css", homes.get(&Kind::Style).map_or("", String::as_str)),
            chapters: layout.chapters().enumerate().map(named).collect(),
        };
        let uuid = Uuid::new_v4().to_string();
        let mut files = BTreeMap::new();
        files.insert("mimetype".to_string(), "application/epub+zip".to_string());
        files.insert("META-INF/container.xml".into(), container(&places.opf));
        files.insert(places.opf.clone(), blank.opf(&uuid, &places));
        if is_epub3 {
            files.insert(places.contents.clone(), blank.nav(&places));
            files.insert(places.style.clone(), blank.nav_style.unwrap_or(NAV_CSS).into());
        } else {
            let identifier = format!("urn:uuid:{uuid}");
            let first = places.link(&places.contents, &places.chapters[0]);
            files.insert(
                places.contents.clone(),
                ncx(&identifier, blank.title, blank.start, &first),
            );
        }
        let usual = if is_epub3 { files::BLANK_CHAPTER_3 } else { files::BLANK_CHAPTER_2 };
        for chapter in &places.chapters {
            files.insert(chapter.clone(), blank.chapter.unwrap_or(usual).into());
        }
        let files = files.into_iter().map(|(path, text)| (path, text.into_bytes())).collect();
        let mut book = Book::new(files);
        book.homes = homes;
        book
    }
}

impl Places {
    /// How one file links to another.
    fn link(&self, from: &str, to: &str) -> String {
        path::encode(&path::relative(path::folder(from), to))
    }
}

impl Blank<'_> {
    fn opf(&self, uuid: &str, places: &Places) -> String {
        let (language, title, is_epub3) =
            (escape(self.language), escape(self.title), self.is_epub3);
        let item = |path: &str, media_type: &str, more: &str| {
            let (id, href) = (opf::id_of(path::name(path)), places.link(&places.opf, path));
            format!("    <item id=\"{id}\" href=\"{href}\" media-type=\"{media_type}\"{more}/>\n")
        };
        const XHTML: &str = "application/xhtml+xml";
        let chapters = places.chapters.iter().map(|path| item(path, XHTML, "")).collect::<String>();
        let entry = |path: &String| opf::id_of(path::name(path));
        let mut spine: String = places
            .chapters
            .iter()
            .map(|path| format!("    <itemref idref=\"{}\"/>\n", entry(path)))
            .collect();
        let (version, identifier, modified, others, attributes);
        if is_epub3 {
            version = "3.0";
            identifier = r#"<dc:identifier id="BookId">"#;
            modified = format!("    <meta property=\"dcterms:modified\">{}</meta>\n", now());
            others = item(&places.contents, XHTML, " properties=\"nav\"")
                + &item(&places.style, "text/css", "");
            attributes = String::new();
            let nav = entry(&places.contents);
            spine += &format!("    <itemref idref=\"{nav}\" linear=\"no\"/>\n");
        } else {
            version = "2.0";
            identifier = r#"<dc:identifier opf:scheme="UUID" id="BookId">"#;
            modified = String::new();
            others = item(&places.contents, "application/x-dtbncx+xml", "");
            attributes = format!(" toc=\"{}\"", entry(&places.contents));
        }
        let of_opf = if is_epub3 { "" } else { " xmlns:opf=\"http://www.idpf.org/2007/opf\"" };
        format!(
            r#"<?xml version="1.0" encoding="utf-8"?>
<package version="{version}" unique-identifier="BookId" xmlns="http://www.idpf.org/2007/opf">

  <metadata xmlns:dc="http://purl.org/dc/elements/1.1/"{of_opf}>
    {identifier}urn:uuid:{uuid}</dc:identifier>
    <dc:language>{language}</dc:language>
    <dc:title>{title}</dc:title>
{modified}  </metadata>

  <manifest>
{chapters}{others}  </manifest>

  <spine{attributes}>
{spine}  </spine>

</package>
"#
        )
    }

    fn nav(&self, places: &Places) -> String {
        let [language, contents, landmarks, start] =
            [self.language, self.contents, self.landmarks, self.start].map(escape);
        let style = places.link(&places.contents, &places.style);
        let first = places.link(&places.contents, &places.chapters[0]);
        format!(
            r##"<?xml version="1.0" encoding="utf-8"?>
<!DOCTYPE html>
<html xmlns="http://www.w3.org/1999/xhtml" xmlns:epub="http://www.idpf.org/2007/ops" lang="{language}" xml:lang="{language}">
<head>
  <title>{contents}</title>
  <meta charset="utf-8"/>
  <link href="{style}" rel="stylesheet" type="text/css"/>
</head>
<body epub:type="frontmatter">
  <nav epub:type="toc" id="toc" role="doc-toc">
    <h1>{contents}</h1>
    <ol>
      <li>
        <a href="{first}">{start}</a>
      </li>
    </ol>
  </nav>
  <nav epub:type="landmarks" id="landmarks" hidden="">
    <h2>{landmarks}</h2>
    <ol>
      <li>
        <a epub:type="toc" href="#toc">{contents}</a>
      </li>
    </ol>
  </nav>
</body>
</html>
"##
        )
    }
}

/// The NCX of a book whose first chapter is at `link`.
pub(crate) fn ncx(identifier: &str, title: &str, start: &str, link: &str) -> String {
    let [identifier, title, start] = [identifier, title, start].map(escape);
    format!(
        r#"<?xml version="1.0" encoding="utf-8"?>
<!DOCTYPE ncx PUBLIC "-//NISO//DTD ncx 2005-1//EN"
   "http://www.daisy.org/z3986/2005/ncx-2005-1.dtd">
<ncx xmlns="http://www.daisy.org/z3986/2005/ncx/" version="2005-1">
  <head>
    <meta name="dtb:uid" content="{identifier}"/>
    <meta name="dtb:depth" content="1"/>
    <meta name="dtb:totalPageCount" content="0"/>
    <meta name="dtb:maxPageNumber" content="0"/>
  </head>
  <docTitle>
    <text>{title}</text>
  </docTitle>
  <navMap>
    <navPoint id="navPoint-1" playOrder="1">
      <navLabel>
        <text>{start}</text>
      </navLabel>
      <content src="{link}"/>
    </navPoint>
  </navMap>
</ncx>
"#
    )
}

/// The present moment as `2026-12-26T09:30:00Z`.
pub fn now() -> String {
    let now = OffsetDateTime::now_utc();
    let (year, month, day) = now.to_calendar_date();
    let (hour, minute, second) = now.to_hms();
    let month = u8::from(month);
    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}Z")
}

fn container(opf: &str) -> String {
    let opf = path::encode(opf);
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container">
  <rootfiles>
    <rootfile full-path="{opf}" media-type="application/oebps-package+xml"/>
  </rootfiles>
</container>
"#
    )
}

const NAV_CSS: &str = "nav#landmarks {
    display:none;
}

nav#page-list {
    display:none;
}

ol {
    list-style-type: none;
}
";

#[cfg(test)]
mod tests {
    use super::*;
    use crate::package::parse;

    #[test]
    fn a_new_book_is_whole_and_unmodified() {
        for is_epub3 in [false, true] {
            let mut book = Book::create(&Blank {
                is_epub3,
                language: "pt-BR",
                title: "Eu & <você>",
                contents: "Sumário",
                landmarks: "Marcos",
                start: "Início",
                ..Blank::default()
            });
            assert_eq!((book.problem(), book.is_modified()), (None, false));
            assert_eq!(book.package().title, "Eu & <você>");
            assert_eq!(book.package().spine[0], "OEBPS/Text/Section0001.xhtml");
            assert!(book.package().uuid.is_some() && !book.package().identifier.is_empty());
            // Everything it has is listed, and what is listed is there.
            for path in book.paths().filter(|path| !book.is_fixed(path)) {
                let is_listed = book.package().item(path).is_some();
                assert!(is_listed || book.kind(path) == Kind::Package, "{path}");
                if let Some(text) = book.text(path).filter(|text| text.starts_with('<')) {
                    let is_entity = text.contains("&nbsp;");
                    assert!(is_entity || parse(&text).is_ok(), "{path}");
                }
            }
            assert!(book.package().items.iter().all(|item| book.contains(&item.path)));
            assert_eq!(book.folder_for(Kind::Image), "OEBPS/Images/");
            book.add_blank(Kind::Chapter, None).unwrap();
            assert!(book.contains("OEBPS/Text/Section0002.xhtml"));
        }
        assert_eq!(now().len(), 20);
    }
    #[test]
    fn a_new_book_is_laid_out_as_the_user_drew_it() {
        let paths = [
            "meu livro.opf",
            "nav/sumário.xhtml",
            "um/marker.xhtml",
            "dois/marker.xhtml",
            "estilo/marker.css",
            "fig/marker.jpg",
            "x/marker.js",
        ];
        let layout = Layout(paths.map(String::from).into());
        let blank = Blank { is_epub3: true, layout: Some(&layout), ..Blank::default() };
        let mut book =
            Book::create(&Blank { chapter: Some("<p>meu</p>"), nav_style: Some("a{}"), ..blank });
        assert_eq!(book.problem(), None);
        assert_eq!(
            book.package().spine,
            ["um/Section0001.xhtml", "dois/Section0002.xhtml", "nav/sumário.xhtml"]
        );
        assert_eq!(book.package().nav(), Some("nav/sumário.xhtml"));
        assert_eq!(book.text("dois/Section0002.xhtml").unwrap(), "<p>meu</p>");
        assert_eq!(book.text("estilo/sgc-nav.css").unwrap(), "a{}");
        let nav = book.text("nav/sumário.xhtml").unwrap();
        assert!(
            nav.contains("\"../um/Section0001.xhtml\"")
                && nav.contains("\"../estilo/sgc-nav.css\"")
        );
        // What is added goes where its marker was.
        assert_eq!(book.add_blank(Kind::Drawing, None).unwrap(), "fig/Image0001.svg");
        assert_eq!(book.add_blank(Kind::Script, None).unwrap(), "x/Script0001.js");
        // One for an EPUB 3 is not followed by an EPUB 2.
        let old = Book::create(&Blank { is_epub3: false, ..blank });
        assert_eq!(old.opf(), Some("OEBPS/content.opf"));
    }
}
