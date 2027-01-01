//! The book as one HTML file, or as a folder.
//!
//! The PDF is printed from the same document that is saved as HTML, so the two
//! cannot disagree. A second typesetter for pages is how a project ends up with
//! a PDF whose variations are roman and an EPUB whose variations are italic.
//!
//! The output is for reading on a screen and printing at home. It is not
//! prepress: chessbook/SPEC.md §13 leaves PDF/X and CMYK out.

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

use regex::{Captures, Regex};

use super::epub::{Files, pattern};
use crate::base64;

/// What a page needs and an EPUB does not.
pub const PRINT_CSS: &str = include_str!("styles/print.css");

const PACKAGE: &str = "OEBPS/content.opf";

/// Text content, escaped; quotes stay as they are.
fn escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('>', "&gt;").replace('<', "&lt;")
}

/// The documents in reading order, as the package document lists them.
fn spine(files: &Files) -> Vec<String> {
    static ITEM: LazyLock<Regex> =
        LazyLock::new(|| pattern(r#"<item\s+id="([^"]+)"\s+href="([^"]+)""#));
    static ITEMREF: LazyLock<Regex> = LazyLock::new(|| pattern(r#"<itemref\s+idref="([^"]+)""#));
    let package = files.get(PACKAGE).map_or(Cow::Borrowed(""), |data| decode(data));
    let items: HashMap<&str, &str> = ITEM
        .captures_iter(&package)
        .map(|item| item.extract())
        .map(|(_, [id, href])| (id, href))
        .collect();
    ITEMREF
        .captures_iter(&package)
        .filter_map(|reference| items.get(reference.extract::<1>().1[0]))
        .map(|href| href.to_string())
        .collect()
}

/// The mark at the beginning of a document that is now a part of a page.
fn mark_of(index: usize) -> String {
    format!("cb-doc-{index}")
}

/// How many documents the reading order finds.
///
/// A book with none still assembles into a valid page with a title and nothing
/// to read, so the caller asks here before writing it out.
pub fn count_sections(files: &Files) -> usize {
    spine(files).iter().filter(|href| files.contains_key(&format!("OEBPS/{href}"))).count()
}

fn decode(data: &[u8]) -> Cow<'_, str> {
    String::from_utf8_lossy(data)
}

fn data_uri(data: &[u8], media_type: &str) -> String {
    format!("data:{media_type};base64,{}", base64::encode(data))
}

fn image_type(href: &str) -> &'static str {
    let href = href.to_lowercase();
    let ends = |suffix: &str| href.ends_with(suffix);
    match () {
        () if ends(".svg") => "image/svg+xml",
        () if ends(".png") => "image/png",
        () if ends(".jpg") || ends(".jpeg") => "image/jpeg",
        () if ends(".gif") => "image/gif",
        () => "application/octet-stream",
    }
}

fn file_name(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

/// A path without the folder the package keeps its files in.
fn relative(name: &str) -> &str {
    name.split_once("OEBPS/").map_or(name, |(_, rest)| rest)
}

/// Where the images and fonts of an assembled book go.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Assets {
    /// Into the document, as `data:` URIs: one file that works anywhere.
    Inline,
    /// Into files beside it. A browser prints this thirty times faster: a book
    /// of 99 games took over ten minutes from the one file and 18 seconds from
    /// this, because a `data:` URI is decoded while the document is parsed.
    Beside,
}

/// The whole book as one HTML document, and the files it wants beside it.
///
/// Images stay `<img>` rather than turning into `<svg>` elements, to keep the
/// `alt`, which in a chess book is the whole position written out.
pub fn assemble(
    files: &Files,
    title: &str,
    language: &str,
    with_print_css: bool,
    place: Assets,
) -> (String, Files) {
    static FONT: LazyLock<Regex> = LazyLock::new(|| pattern(r#"url\("\.\./(Fonts/[^"]+)"\)"#));
    static BODY: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?is)<body[^>]*>(.*?)</body>"));
    static IMAGE: LazyLock<Regex> =
        LazyLock::new(|| pattern(r#"(?i)(<img\b[^>]*\bsrc=")([^"]+)(")"#));
    static LINK: LazyLock<Regex> =
        LazyLock::new(|| pattern(r##"(<a\b[^>]*\bhref=")([^"#:]+)(?:#([^"]*))?""##));

    let order = spine(files);
    let mut styles: String = files
        .iter()
        .filter(|(name, _)| name.ends_with(".css"))
        .map(|(_, data)| decode(data))
        .collect::<Vec<_>>()
        .join("\n");
    if with_print_css {
        styles += PRINT_CSS;
    }
    let is_asset =
        |name: &str| ![".xhtml", ".css", ".opf", ".ncx"].iter().any(|end| name.ends_with(end));
    let assets: HashMap<&str, &Vec<u8>> = files
        .iter()
        .filter(|(name, _)| is_asset(name))
        .map(|(name, data)| (relative(name), data))
        .collect();
    let mut used = Files::new();

    let styles = FONT.replace_all(&styles, |found: &Captures| {
        let Some(data) = assets.get(&found[1]) else { return found[0].to_string() };
        if place == Assets::Inline {
            let media = if found[1].ends_with(".otf") { "font/otf" } else { "font/ttf" };
            return format!(r#"url("{}")"#, data_uri(data, media));
        }
        used.insert(found[1].into(), data.to_vec());
        format!(r#"url("{}")"#, &found[1])
    });

    let documents: HashMap<&str, usize> =
        order.iter().enumerate().map(|(index, href)| (file_name(href), index)).collect();
    // The ones a link leads to as a whole, which need a mark of their own.
    let mut whole: HashSet<usize> = HashSet::new();
    let mut sections = Vec::new();
    for (index, href) in order.iter().enumerate() {
        let Some(data) = files.get(&format!("OEBPS/{href}")) else { continue };
        let page = decode(data);
        let Some(body) = BODY.captures(&page).and_then(|body| body.get(1)) else { continue };
        let section = IMAGE.replace_all(body.as_str(), |found: &Captures| {
            let key = found[2].replace("../", "");
            let Some(data) = assets.get(key.as_str()) else { return found[0].to_string() };
            let source = if place == Assets::Inline {
                data_uri(data, image_type(&key))
            } else {
                // The document is one file now, so the depth the EPUB had is
                // gone, and "../Images" would climb out of its folder.
                let beside = format!("Images/{}", file_name(&key));
                used.insert(beside.clone(), data.to_vec());
                beside
            };
            [&found[1], &source, &found[3]].concat()
        });
        // Links between chapters are links within the page now.
        let section = LINK.replace_all(&section, |found: &Captures| {
            let name = file_name(&found[2]).replace("%20", " ");
            let Some(&document) = documents.get(name.as_str()) else {
                return found[0].to_string();
            };
            match found.get(3).map_or("", |mark| mark.as_str()) {
                "" => {
                    whole.insert(document);
                    format!("{}#{}\"", &found[1], mark_of(document))
                }
                mark => format!("{}#{mark}\"", &found[1]),
            }
        });
        sections.push((index, section.into_owned()));
    }
    let sections = sections.into_iter().map(|(index, section)| {
        if whole.contains(&index) {
            format!("<a id=\"{}\"></a>{section}", mark_of(index))
        } else {
            section
        }
    });

    let heading = match title {
        "" => String::new(),
        title => format!(r#"<h1 class="cb-book-title">{}</h1>"#, escape(title)),
    };
    let html = format!(
        r#"<!DOCTYPE html>
<html lang="{language}">
<head>
<meta charset="utf-8"/>
<meta name="viewport" content="width=device-width, initial-scale=1"/>
<title>{title}</title>
<style>
{styles}
</style>
</head>
<body>
{heading}
{sections}
</body>
</html>
"#,
        language = escape(language),
        title = escape(title),
        sections = sections.collect::<Vec<_>>().join("\n"),
    );
    (html, used)
}

/// The book as a plain folder of HTML, for a website or for reading without a
/// reader. The links between its files work outside the EPUB as they are.
pub fn html_folder(files: &Files, title: &str, language: &str) -> Files {
    let mut out = Files::new();
    for (name, data) in files {
        if ["mimetype", "META-INF/container.xml"].contains(&name.as_str())
            || name.ends_with(".opf")
            || name.ends_with(".ncx")
        {
            continue;
        }
        let relative = match relative(name) {
            "nav.xhtml" => "index.html",
            other => other,
        };
        let mut data = data.clone();
        if relative.ends_with(".css") {
            data.extend_from_slice(PRINT_CSS.as_bytes());
        }
        out.insert(relative.into(), data);
    }
    if let Some(index) = out.get_mut("index.html") {
        *index = retitled(&decode(index), title, language).into_bytes();
    }
    out
}

/// The navigation, which is now the door, with the book's title.
fn retitled(html: &str, title: &str, language: &str) -> String {
    static TITLE: LazyLock<Regex> = LazyLock::new(|| pattern("(?s)<title>.*?</title>"));
    let mut html = html.to_string();
    if !title.is_empty() {
        let title = format!("<title>{}</title>", escape(title));
        html = TITLE.replace(&html, regex::NoExpand(&title)).into_owned();
    }
    let head: String = html.chars().take(200).collect();
    if !head.contains("lang=") {
        html = html.replacen("<html", &format!(r#"<html lang="{}""#, escape(language)), 1);
    }
    html
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_link_to_a_whole_chapter_leads_to_its_beginning() {
        let package = r#"<item id="a" href="a.xhtml"/><item id="b" href="t/b c.xhtml"/>
            <itemref idref="a"/><itemref idref="b"/>"#;
        let links = r##"<a href="t/b%20c.xhtml">1</a><a class="x" href="t/b%20c.xhtml#m">2</a>
            <a href="#n">3</a><a href="z.xhtml">4</a><a href="http://x.org/a">5</a>"##;
        let files: Files = [
            (PACKAGE, package.to_string()),
            ("OEBPS/a.xhtml", format!("<body>{links}</body>")),
            ("OEBPS/t/b c.xhtml", "<body><p>b</p></body>".into()),
        ]
        .map(|(name, text)| (name.to_string(), text.into_bytes()))
        .into();
        let (page, _) = assemble(&files, "", "pt", false, Assets::Inline);
        for link in [
            r##"<a href="#cb-doc-1">1</a>"##,
            r##"<a class="x" href="#m">2</a>"##,
            r##"<a href="#n">3</a>"##,
            r#"<a href="z.xhtml">4</a>"#,
            r#"<a href="http://x.org/a">5</a>"#,
            r#"<a id="cb-doc-1"></a><p>b</p>"#,
        ] {
            assert!(page.contains(link), "{link}: {page}");
        }
        assert!(!page.contains("cb-doc-0"));
    }
}
