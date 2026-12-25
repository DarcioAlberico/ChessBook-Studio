//! The shape of an EPUB 3 package. Nothing here knows chess but the count of
//! diagrams, which the accessibility metadata is made from.
//!
//! The output is standards-plain, with no reader-specific workarounds. Those
//! belong in templates, where they can be justified against a named reader.

use std::borrow::Cow;
use std::sync::LazyLock;

use indexmap::IndexMap;
use regex::Regex;

use crate::hash::sha1_hex;
use crate::pystr;
use crate::render::xmltext::xml_escape;
use crate::translate::entities::unescape;

/// A book, as the path of each file and its bytes.
pub type Files = IndexMap<String, Vec<u8>>;

const CONTAINER_XML: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container">
  <rootfiles>
    <rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/>
  </rootfiles>
</container>
"#;

const MEDIA_TYPES: [(&str, &str); 12] = [
    (".xhtml", "application/xhtml+xml"),
    (".html", "application/xhtml+xml"),
    (".css", "text/css"),
    (".svg", "image/svg+xml"),
    (".png", "image/png"),
    (".jpg", "image/jpeg"),
    (".jpeg", "image/jpeg"),
    (".pgn", "application/x-chess-pgn"),
    (".json", "application/json"),
    (".ttf", "font/ttf"),
    (".otf", "font/otf"),
    (".woff2", "font/woff2"),
];

pub fn media_type_for(href: &str) -> &'static str {
    let href = href.to_lowercase();
    let known = MEDIA_TYPES.iter().find(|(suffix, _)| href.ends_with(suffix));
    known.map_or("application/octet-stream", |(_, media)| media)
}

#[derive(Clone, Debug, PartialEq)]
pub enum Data {
    Text(String),
    Bytes(Vec<u8>),
}

impl Data {
    fn text(&self) -> Cow<'_, str> {
        match self {
            Data::Text(text) => text.into(),
            Data::Bytes(data) => String::from_utf8_lossy(data),
        }
    }

    pub fn into_bytes(self) -> Vec<u8> {
        match self {
            Data::Text(text) => text.into_bytes(),
            Data::Bytes(data) => data,
        }
    }
}

impl From<String> for Data {
    fn from(text: String) -> Data {
        Data::Text(text)
    }
}

impl From<Vec<u8>> for Data {
    fn from(data: Vec<u8>) -> Data {
        Data::Bytes(data)
    }
}

/// One file destined for the book, with its place in the package.
#[derive(Clone, Debug, PartialEq)]
pub struct BookFile {
    /// Relative to the OPF, such as `Text/game_001.xhtml`.
    pub href: String,
    pub data: Data,
    pub media_type: String,
    pub in_spine: bool,
    pub properties: String,
}

impl BookFile {
    pub fn new(href: impl Into<String>, data: impl Into<Data>) -> BookFile {
        let href = href.into();
        BookFile {
            media_type: media_type_for(&href).into(),
            href,
            data: data.into(),
            in_spine: false,
            properties: String::new(),
        }
    }

    /// A document in the reading order.
    pub fn page(href: impl Into<String>, xhtml: String) -> BookFile {
        BookFile { in_spine: true, ..BookFile::new(href, xhtml) }
    }

    /// A manifest id made from the href, unique because hrefs are.
    pub fn manifest_id(&self) -> String {
        let is_safe = |c: char| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-');
        let safe = self.href.chars().map(|c| if is_safe(c) { c } else { '_' });
        std::iter::once('x').chain(safe).collect()
    }

    /// The document's own `<title>`, for the table of contents.
    fn title(&self) -> String {
        static TITLE: LazyLock<Regex> = LazyLock::new(|| pattern("(?s)<title>(.*?)</title>"));
        let title = match &self.data {
            Data::Text(text) => TITLE.captures(text),
            Data::Bytes(_) => None,
        };
        title.map_or_else(
            || self.href.clone(),
            |found| unescape(pystr::strip(&found[1])).into_owned(),
        )
    }
}

/// A pattern written in this program, so one that does not compile is a bug.
pub(super) fn pattern(source: &str) -> Regex {
    Regex::new(source).unwrap_or_else(|error| panic!("{error}"))
}

/// Collects files and gives a complete EPUB 3 tree.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EpubBuilder {
    pub title: String,
    pub author: String,
    pub language: String,
    pub identifier: String,
    pub files: Vec<BookFile>,
}

/// How many diagrams a book has, and how many carry a written description.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Diagrams {
    pub total: usize,
    pub described: usize,
}

impl EpubBuilder {
    pub fn new(title: &str, author: &str, language: &str) -> EpubBuilder {
        EpubBuilder {
            title: title.into(),
            author: author.into(),
            language: language.into(),
            ..EpubBuilder::default()
        }
    }

    /// Adds a file, in place of an earlier one at the same href.
    pub fn add(&mut self, file: BookFile) {
        self.files.retain(|known| known.href != file.href);
        self.files.push(file);
    }

    /// The whole book. The mimetype, the container, the package document and
    /// the navigation are made here; the rest was added.
    pub fn build(mut self) -> (Files, Diagrams) {
        let navigation = self.navigation();
        self.add(BookFile { properties: "nav".into(), ..BookFile::new("nav.xhtml", navigation) });
        let diagrams = audit_diagrams(&self.files);
        let mut out = Files::from([
            ("mimetype".to_string(), b"application/epub+zip".to_vec()),
            ("META-INF/container.xml".into(), CONTAINER_XML.into()),
            ("OEBPS/content.opf".into(), self.package(diagrams).into_bytes()),
        ]);
        for file in self.files {
            out.insert(format!("OEBPS/{}", file.href), file.data.into_bytes());
        }
        (out, diagrams)
    }

    fn package(&self, diagrams: Diagrams) -> String {
        let identifier = if self.identifier.is_empty() {
            format!("urn:uuid:{}", uuid5(&format!("chessbook:{}", self.title)))
        } else {
            self.identifier.clone()
        };
        let creator = match self.author.as_str() {
            "" => String::new(),
            author => format!("    <dc:creator>{}</dc:creator>\n", xml_escape(author)),
        };
        let manifest: Vec<String> = self
            .files
            .iter()
            .map(|file| {
                let properties = match file.properties.as_str() {
                    "" => String::new(),
                    properties => format!(r#" properties="{properties}""#),
                };
                format!(
                    r#"    <item id="{}" href="{}" media-type="{}"{properties}/>"#,
                    file.manifest_id(),
                    xml_escape(&file.href),
                    file.media_type
                )
            })
            .collect();
        let spine: Vec<String> = self
            .files
            .iter()
            .filter(|file| file.in_spine)
            .map(|file| format!(r#"    <itemref idref="{}"/>"#, file.manifest_id()))
            .collect();
        format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<package xmlns="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="pub-id">
  <metadata xmlns:dc="http://purl.org/dc/elements/1.1/">
    <dc:identifier id="pub-id">{identifier}</dc:identifier>
    <dc:title>{title}</dc:title>
    <dc:language>{language}</dc:language>
{creator}    <meta property="dcterms:modified">2026-01-01T00:00:00Z</meta>
{accessibility}
  </metadata>
  <manifest>
{manifest}
  </manifest>
  <spine>
{spine}
  </spine>
</package>
"#,
            identifier = xml_escape(&identifier),
            title = xml_escape(&self.title),
            language = xml_escape(&self.language),
            accessibility = accessibility(diagrams, &self.language),
            manifest = manifest.join("\n"),
            spine = spine.join("\n"),
        )
    }

    fn navigation(&self) -> String {
        let entries: Vec<String> = self
            .files
            .iter()
            .filter(|file| file.in_spine)
            .map(|file| {
                let (href, title) = (xml_escape(&file.href), xml_escape(&file.title()));
                format!(r#"      <li><a href="{href}">{title}</a></li>"#)
            })
            .collect();
        format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE html>
<html xmlns="http://www.w3.org/1999/xhtml" xmlns:epub="http://www.idpf.org/2007/ops" lang="{language}" xml:lang="{language}">
  <head>
    <title>{title}</title>
    <meta charset="utf-8"/>
  </head>
  <body>
    <nav epub:type="toc" id="toc">
      <h1>Contents</h1>
      <ol>
{entries}
      </ol>
    </nav>
  </body>
</html>
"#,
            language = xml_escape(&self.language),
            title = xml_escape(&self.title),
            entries = entries.join("\n"),
        )
    }
}

/// A version 5 UUID in the URL namespace: the same for the same name, so that a
/// rebuild does not change the book's identity.
fn uuid5(name: &str) -> String {
    const URL_NAMESPACE: [u8; 16] = [
        0x6b, 0xa7, 0xb8, 0x11, 0x9d, 0xad, 0x11, 0xd1, 0x80, 0xb4, 0x00, 0xc0, 0x4f, 0xd4, 0x30,
        0xc8,
    ];
    let hash = sha1_hex(&[&URL_NAMESPACE, name.as_bytes()].concat());
    // The variant takes the two high bits of this digit.
    let digit = hash[16..17].chars().next().and_then(|c| c.to_digit(16)).unwrap_or(0);
    let variant = ["8", "9", "a", "b"][digit as usize % 4];
    let (low, middle, high) = (&hash[..8], &hash[8..12], &hash[13..16]);
    format!("{low}-{middle}-5{high}-{variant}{}-{}", &hash[17..20], &hash[20..32])
}

/// Counts the diagrams in the documents and how many are described, from the
/// markup that is about to ship: a counter would go on counting if a renderer
/// stopped writing alternative text.
///
/// The caption is left out of the test. It carries the side-to-move marker,
/// which has an `aria-label` of its own, and counting it made every figure
/// describe itself.
pub fn audit_diagrams(files: &[BookFile]) -> Diagrams {
    static FIGURE: LazyLock<Regex> = LazyLock::new(|| {
        pattern(r#"(?is)<figure\b[^>]*\bclass="[^"]*\bcb-diagram\b[^"]*"[^>]*>.*?</figure>"#)
    });
    static CAPTION: LazyLock<Regex> =
        LazyLock::new(|| pattern(r"(?is)<figcaption\b.*?</figcaption>"));
    static DESCRIBED: LazyLock<Regex> =
        LazyLock::new(|| pattern(r#"(?i)\b(?:alt|aria-label)\s*=\s*"[^"]+""#));

    let mut diagrams = Diagrams::default();
    for file in files {
        if !file.href.ends_with(".xhtml") && !file.href.ends_with(".html") {
            continue;
        }
        for figure in FIGURE.find_iter(&file.data.text()) {
            diagrams.total += 1;
            if DESCRIBED.is_match(&CAPTION.replace_all(figure.as_str(), "")) {
                diagrams.described += 1;
            }
        }
    }
    diagrams
}

/// The EPUB Accessibility 1.1 properties.
///
/// `accessModeSufficient` of "textual" says that a reader who cannot see the
/// diagrams can still read the whole book. That is true only when every diagram
/// carries its position in words, so it is only claimed then.
fn accessibility(diagrams: Diagrams, language: &str) -> String {
    let is_described = diagrams.described >= diagrams.total;
    let mut properties = vec![("accessMode", "textual"), ("accessMode", "visual")];
    if is_described {
        properties.push(("accessModeSufficient", "textual"));
    }
    properties.extend([
        ("accessModeSufficient", "textual,visual"),
        ("accessibilityFeature", "tableOfContents"),
        ("accessibilityFeature", "readingOrder"),
        ("accessibilityFeature", "structuralNavigation"),
    ]);
    if diagrams.described > 0 {
        // What a diagram carries is the whole position, not a label.
        properties.extend([
            ("accessibilityFeature", "alternativeText"),
            ("accessibilityFeature", "longDescription"),
        ]);
    }
    properties.push(("accessibilityHazard", "none"));

    let language: String = language.chars().take(2).collect();
    let summary = SUMMARIES.iter().find(|known| known.language == language);
    let summary = summary.unwrap_or(&SUMMARIES[0]);
    let summary = if diagrams.total == 0 {
        summary.no_diagrams
    } else if is_described {
        summary.described
    } else {
        summary.partial
    };
    let summary = summary
        .replace("{described}", &diagrams.described.to_string())
        .replace("{count}", &diagrams.total.to_string());
    properties.push(("accessibilitySummary", &summary));

    properties
        .into_iter()
        .map(|(name, value)| {
            format!(r#"    <meta property="schema:{name}">{}</meta>"#, xml_escape(value))
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// The sentence a catalogue shows, in the languages the templates ship notation
/// for: the one piece of prose the book says on its own behalf.
struct Summary {
    language: &'static str,
    described: &'static str,
    partial: &'static str,
    no_diagrams: &'static str,
}

static SUMMARIES: [Summary; 5] = [
    Summary {
        language: "en",
        described: "All {count} chess diagrams carry the position written out piece by piece, so the book \
         can be read in full without seeing them. Navigation is by headings and table of \
         contents.",
        partial: "{described} of {count} chess diagrams carry the position written out piece by piece. \
         The rest need to be seen.",
        no_diagrams: "This book is text throughout. Navigation is by headings and table of contents.",
    },
    Summary {
        language: "pt",
        described: "Todos os {count} diagramas de xadrez trazem a posição escrita peça a peça, de modo que \
         o livro pode ser lido por inteiro sem vê-los. A navegação é por títulos e sumário.",
        partial: "{described} de {count} diagramas de xadrez trazem a posição escrita peça a peça. Os \
         demais precisam ser vistos.",
        no_diagrams: "Este livro é todo texto. A navegação é por títulos e sumário.",
    },
    Summary {
        language: "es",
        described: "Los {count} diagramas de ajedrez incluyen la posición escrita pieza por pieza, de modo \
         que el libro puede leerse por completo sin verlos. La navegación es por encabezados y \
         tabla de contenidos.",
        partial: "{described} de {count} diagramas de ajedrez incluyen la posición escrita pieza por \
         pieza. Los demás necesitan ser vistos.",
        no_diagrams: "Este libro es todo texto. La navegación es por encabezados y tabla de contenidos.",
    },
    Summary {
        language: "de",
        described: "Alle {count} Schachdiagramme enthalten die Stellung Figur für Figur ausgeschrieben, \
         sodass das Buch vollständig gelesen werden kann, ohne sie zu sehen. Navigation über \
         Überschriften und Inhaltsverzeichnis.",
        partial: "{described} von {count} Schachdiagrammen enthalten die Stellung ausgeschrieben. Die \
         übrigen müssen gesehen werden.",
        no_diagrams: "Dieses Buch besteht durchgehend aus Text. Navigation über Überschriften und \
         Inhaltsverzeichnis.",
    },
    Summary {
        language: "fr",
        described: "Les {count} diagrammes d'échecs comportent la position écrite pièce par pièce, de \
         sorte que le livre peut être lu intégralement sans les voir. La navigation se fait par \
         titres et table des matières.",
        partial: "{described} des {count} diagrammes comportent la position écrite. Les autres doivent \
         être vus.",
        no_diagrams: "Ce livre est entièrement textuel. La navigation se fait par titres et table des \
         matières.",
    },
];
