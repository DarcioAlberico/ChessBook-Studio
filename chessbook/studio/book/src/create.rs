//! A book with nothing in it yet.

use std::collections::BTreeMap;

use time::OffsetDateTime;
use uuid::Uuid;

use crate::escape::escape;
use crate::{Book, files};

/// What a new book says before its author says anything.
pub struct Blank<'a> {
    pub is_epub3: bool,
    /// Such as `pt-BR`.
    pub language: &'a str,
    pub title: &'a str,
    /// The headings of the navigation, and the name of the first chapter in it.
    pub contents: &'a str,
    pub landmarks: &'a str,
    pub start: &'a str,
}

impl Book {
    /// A book of one blank chapter, laid out as Sigil lays out its own.
    pub fn create(blank: &Blank) -> Book {
        let uuid = Uuid::new_v4().to_string();
        let mut files = vec![("mimetype", "application/epub+zip".to_string())];
        files.push(("META-INF/container.xml", CONTAINER.into()));
        if blank.is_epub3 {
            files.push(("OEBPS/content.opf", blank.opf3(&uuid)));
            files.push(("OEBPS/Text/nav.xhtml", blank.nav()));
            files.push(("OEBPS/Styles/sgc-nav.css", NAV_CSS.into()));
            files.push(("OEBPS/Text/Section0001.xhtml", files::BLANK_CHAPTER_3.into()));
        } else {
            files.push(("OEBPS/content.opf", blank.opf2(&uuid)));
            files.push((
                "OEBPS/toc.ncx",
                ncx(&format!("urn:uuid:{uuid}"), blank.title, blank.start),
            ));
            files.push(("OEBPS/Text/Section0001.xhtml", files::BLANK_CHAPTER_2.into()));
        }
        let files: BTreeMap<String, Vec<u8>> =
            files.into_iter().map(|(path, text)| (path.to_string(), text.into_bytes())).collect();
        Book::new(files)
    }
}

impl Blank<'_> {
    fn opf2(&self, uuid: &str) -> String {
        let (language, title) = (escape(self.language), escape(self.title));
        format!(
            r#"<?xml version="1.0" encoding="utf-8"?>
<package version="2.0" unique-identifier="BookId" xmlns="http://www.idpf.org/2007/opf">

  <metadata xmlns:dc="http://purl.org/dc/elements/1.1/" xmlns:opf="http://www.idpf.org/2007/opf">
    <dc:identifier opf:scheme="UUID" id="BookId">urn:uuid:{uuid}</dc:identifier>
    <dc:language>{language}</dc:language>
    <dc:title>{title}</dc:title>
  </metadata>

  <manifest>
    <item id="ncx" href="toc.ncx" media-type="application/x-dtbncx+xml"/>
    <item id="Section0001.xhtml" href="Text/Section0001.xhtml" media-type="application/xhtml+xml"/>
  </manifest>

  <spine toc="ncx">
    <itemref idref="Section0001.xhtml"/>
  </spine>

</package>
"#
        )
    }

    fn opf3(&self, uuid: &str) -> String {
        let (language, title, now) = (escape(self.language), escape(self.title), now());
        format!(
            r#"<?xml version="1.0" encoding="utf-8"?>
<package version="3.0" unique-identifier="BookId" xmlns="http://www.idpf.org/2007/opf">

  <metadata xmlns:dc="http://purl.org/dc/elements/1.1/">
    <dc:identifier id="BookId">urn:uuid:{uuid}</dc:identifier>
    <dc:language>{language}</dc:language>
    <dc:title>{title}</dc:title>
    <meta property="dcterms:modified">{now}</meta>
  </metadata>

  <manifest>
    <item id="Section0001.xhtml" href="Text/Section0001.xhtml" media-type="application/xhtml+xml"/>
    <item id="nav.xhtml" href="Text/nav.xhtml" media-type="application/xhtml+xml" properties="nav"/>
    <item id="sgc-nav.css" href="Styles/sgc-nav.css" media-type="text/css"/>
  </manifest>

  <spine>
    <itemref idref="Section0001.xhtml"/>
    <itemref idref="nav.xhtml" linear="no"/>
  </spine>

</package>
"#
        )
    }

    fn nav(&self) -> String {
        let [language, contents, landmarks, start] =
            [self.language, self.contents, self.landmarks, self.start].map(escape);
        format!(
            r##"<?xml version="1.0" encoding="utf-8"?>
<!DOCTYPE html>
<html xmlns="http://www.w3.org/1999/xhtml" xmlns:epub="http://www.idpf.org/2007/ops" lang="{language}" xml:lang="{language}">
<head>
  <title>{contents}</title>
  <meta charset="utf-8"/>
  <link href="../Styles/sgc-nav.css" rel="stylesheet" type="text/css"/>
</head>
<body epub:type="frontmatter">
  <nav epub:type="toc" id="toc" role="doc-toc">
    <h1>{contents}</h1>
    <ol>
      <li>
        <a href="Section0001.xhtml">{start}</a>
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

/// The NCX of a book whose one chapter is where `create` puts it.
pub(crate) fn ncx(identifier: &str, title: &str, start: &str) -> String {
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
      <content src="Text/Section0001.xhtml"/>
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

const CONTAINER: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container">
  <rootfiles>
    <rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/>
  </rootfiles>
</container>
"#;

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
    use crate::{Kind, package::parse};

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
}
