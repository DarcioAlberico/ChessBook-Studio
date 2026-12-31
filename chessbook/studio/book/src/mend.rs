//! The repair of a chapter: its text is read as a browser reads it, whatever is
//! wrong with it, and written again as XHTML.

mod dom;
mod pretty;
mod write;

use std::ops::Range;

use crate::escape::unescape;
use crate::kind::Kind;
use crate::links::{Language, links, splice};
use crate::markup::{self, Kind as Part, attributes, parts};
use crate::tree::Tree;
use crate::{Book, path};
use dom::Dom;

/// What a browser reads as deep as this is no chapter, and could not be written
/// without running out of stack.
const DEEPEST: usize = 400;

const HEADER: &str = "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n";

/// What is written as an entity when nobody says otherwise: the one letter that
/// cannot be told from another by looking at it.
pub const KEPT: &str = "&#160;";

/// How a chapter is written again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mending {
    /// With its spaces and lines as they were.
    Mend,
    /// With an indentation of its own.
    Prettify,
}

impl Book {
    /// What every chapter that is not as it would be written becomes. The
    /// letters that these entities stand for are written as them.
    pub fn mended(&self, mending: Mending, kept: &[String]) -> Vec<(String, String)> {
        let chapters = self.paths().filter(|path| self.kind(path) == Kind::Chapter);
        let mended =
            chapters.filter_map(|path| Some((path.into(), self.mended_one(path, mending, kept)?)));
        mended.collect()
    }

    /// What one chapter becomes, unless it is as it would be written.
    pub fn mended_one(&self, path: &str, mending: Mending, kept: &[String]) -> Option<String> {
        let is_epub3 = self.package().is_epub3();
        let text = self.text(path)?;
        let new = match mending {
            Mending::Mend => mend(&text, is_epub3),
            Mending::Prettify => prettify(&text, is_epub3, self.keeps_space(path, &text)),
        };
        let new = with_entities(new, kept, is_epub3);
        (new != text).then_some(new)
    }

    /// What the chapters that no reader can show become, and only those.
    pub fn mended_broken(&self, kept: &[String]) -> Vec<(String, String)> {
        let is_epub3 = self.package().is_epub3();
        let broken = self.broken_chapters().into_iter();
        let mended = broken.filter_map(|path| {
            let text = self.text(&path)?;
            let new = with_entities(mend(&text, is_epub3), kept, is_epub3);
            (new != text).then_some((path, new))
        });
        mended.collect()
    }

    /// Whether a style says that the spaces of a chapter are to be seen.
    fn keeps_space(&self, path: &str, text: &str) -> bool {
        const PROPERTY: &str = "white-space";
        text.contains(PROPERTY)
            || self
                .sheets(path, text)
                .any(|sheet| self.text(&sheet).is_some_and(|it| it.contains(PROPERTY)))
    }

    /// The style sheets of the book a chapter has links to.
    pub fn sheets(&self, path: &str, text: &str) -> impl Iterator<Item = String> {
        let folder = path::folder(path);
        let links = links(text, Language::Markup).into_iter();
        links
            .filter_map(move |link| self.target(folder, &link.address))
            .filter(|target| self.kind(target) == Kind::Style)
    }
}

/// The chapter as XHTML, with its spaces and lines as they were.
pub fn mend(text: &str, is_epub3: bool) -> String {
    again(text, |dom| write::write(dom, is_epub3))
}

/// The chapter as XHTML, one block to a line and indented. Where `keeps_space`
/// no space inside a line is taken out.
pub fn prettify(text: &str, is_epub3: bool, keeps_space: bool) -> String {
    again(text, |dom| pretty::write(dom, is_epub3, keeps_space))
}

fn again(text: &str, write: impl FnOnce(&Dom) -> String) -> String {
    if text.trim().is_empty() {
        return text.to_string();
    }
    // The parser goes through all that is open at each tag.
    if left_open(text) > 10 * DEEPEST {
        return text.to_string();
    }
    let dom = Dom::read(&as_html(text));
    if dom.depth() > DEEPEST {
        return text.to_string();
    }
    let written = write(&dom);
    format!("{HEADER}{}", written.trim_end_matches(dom::SPACE).replace('\u{A0}', KEPT))
}

/// The letter an entity is kept for. The ones of the markup itself are not to
/// be written otherwise.
pub fn kept_letter(entity: &str) -> Option<char> {
    let name = entity.strip_prefix('&')?.strip_suffix(';')?;
    let plain = unescape(entity);
    let mut letters = plain.chars();
    let letter = letters.next().filter(|_| letters.next().is_none() && !name.is_empty())?;
    (!letter.is_ascii()).then_some(letter)
}

/// The text with its letters written as the entities the user keeps. EPUB 3 has
/// no names for them, only numbers.
fn with_entities(text: String, kept: &[String], is_epub3: bool) -> String {
    let mut text = text.replace(KEPT, "\u{A0}");
    for entity in kept {
        let Some(letter) = kept_letter(entity) else { continue };
        if !is_epub3 || entity.starts_with("&#") {
            text = text.replace(letter, entity);
        } else if letter == '\u{A0}' {
            text = text.replace(letter, KEPT);
        }
    }
    text
}

/// The most tags that are open at a time, but for the ones that the next of
/// their kind closes.
fn left_open(text: &str) -> usize {
    let mut open = 0_usize;
    let counted = parts(text).map(|part| {
        let is_closed_by_next = matches!(
            part.name,
            "p" | "li" | "dt" | "dd" | "tr" | "td" | "th" | "option" | "rt" | "rp"
        );
        if !is_closed_by_next && !write::is_empty(part.name) {
            match part.kind {
                Part::Open => open += 1,
                Part::Close => open = open.saturating_sub(1),
                _ => {}
            }
        }
        open
    });
    counted.max().unwrap_or(0)
}

/// Rewrites what XHTML has and HTML would read as something else.
fn as_html(text: &str) -> String {
    let mut changes: Vec<(Range<usize>, String)> = Vec::new();
    let mut in_head = Tree::new(text).find("body").map_or(text.len(), |body| body.tag.start);
    if let Some(end) = text.find("</head") {
        in_head = in_head.min(end);
    }
    // The element whose content is not markup, while inside it.
    let mut raw = "";
    // How many drawings and formulas are open, where `CDATA` is known.
    let mut foreign = 0_usize;
    for part in parts(text) {
        if !raw.is_empty() && !(part.kind == Part::Close && part.name == raw) {
            continue;
        }
        raw = "";
        let source = &text[part.range.clone()];
        let name = part.name.strip_prefix("svg:").unwrap_or(part.name);
        let is_foreign = matches!(name, "svg" | "math");
        match part.kind {
            Part::Instruction if source.starts_with("<?xml") && part.range.start == 0 => {
                changes.push((part.range, String::new()));
            }
            // Which HTML would take for a comment, as it does what follows.
            Part::Instruction => {
                let inside = source.trim_start_matches("<?").trim_end_matches("?>");
                changes.push((part.range, format!("<!--{}{inside}-->", dom::INSTRUCTION)));
            }
            Part::Data if foreign == 0 => {
                let data = source.trim_start_matches("<![CDATA[").trim_end_matches("]]>");
                changes.push((part.range, data.replace('&', "&amp;").replace('<', "&lt;")));
            }
            Part::Close => {
                foreign = foreign.saturating_sub(usize::from(is_foreign));
                if name != part.name {
                    changes.push((part.range, format!("</{name}>")));
                }
            }
            Part::Single | Part::Open => {
                // The file is in UTF-8, and says so in its first line.
                if name == "meta" && part.range.start < in_head && source.contains("charset") {
                    changes.push((part.range, String::new()));
                    continue;
                }
                let is_closed = source.ends_with("/>");
                let mut new = source.to_string();
                if name != part.name {
                    new = without_prefix(source, name);
                }
                if is_closed && !markup::is_empty(name) {
                    let open = new.trim_end_matches("/>").trim_end();
                    new = format!("{open}></{name}>");
                } else if part.kind == Part::Open {
                    foreign += usize::from(is_foreign);
                    if foreign == 0 && matches!(name, "script" | "style" | "title" | "textarea") {
                        raw = part.name;
                    }
                }
                if new != source {
                    changes.push((part.range, new));
                }
            }
            _ => {}
        }
    }
    splice(text, changes)
}

/// A tag of a drawing without the prefix of its name, which HTML does not know.
fn without_prefix(tag: &str, name: &str) -> String {
    let rest = &tag["<svg:".len() + name.len()..];
    if name != "svg" {
        return format!("<{name}{rest}");
    }
    let mut others = String::new();
    for (key, value) in attributes(tag) {
        if key != "xmlns:svg" && key != "xmlns" {
            let value = tag[value].replace('"', "&quot;");
            others.push_str(&format!(" {key}=\"{value}\""));
        }
    }
    let end = if tag.ends_with("/>") { "/>" } else { ">" };
    format!("<svg xmlns=\"http://www.w3.org/2000/svg\"{others}{end}")
}

#[cfg(test)]
mod tests {
    use super::*;

    const START: &str = "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<!DOCTYPE html>\n\n";

    /// The body of a chapter with this one, once mended.
    fn body(source: &str) -> String {
        let page = format!("<html><head><title>t</title></head><body>{source}</body></html>");
        let new = mend(&page, true);
        let start = new.find("<body>\n").unwrap() + "<body>\n".len();
        new[start..new.rfind("\n</body>").unwrap()].to_string()
    }

    #[test]
    fn what_is_open_is_closed_and_the_rest_stays() {
        assert_eq!(body("<p>um<p>dois <b>x"), "<p>um</p>\n<p>dois <b>x</b></p>");
        assert_eq!(body("<p>a <i>b <b>c</i> d</b></p>"), "<p>a <i>b <b>c</b></i><b> d</b></p>");
        assert_eq!(body("<P CLASS=x>1 < 2 & 3</P>"), "<p class=\"x\">1 &lt; 2 &amp; 3</p>");
        assert_eq!(body("<p>um<br>dois<img src=a.png></p>"), {
            "<p>um<br/>dois<img src=\"a.png\"/></p>"
        });
    }

    #[test]
    fn a_chapter_gets_all_that_one_needs() {
        let new = mend("<p>a", true);
        let expected = "<html xmlns=\"http://www.w3.org/1999/xhtml\" \
            xmlns:epub=\"http://www.idpf.org/2007/ops\">\n\
            <head><title></title>\n</head>\n<body>\n<p>a</p>\n</body>\n</html>";
        assert_eq!(new, format!("{START}{expected}"));
        assert!(mend("<p>a", false).contains("//DTD XHTML 1.1//EN\"\n  \"http://www.w3.org/TR"));
        assert_eq!(mend(" \n", true), " \n");
    }

    #[test]
    fn mending_twice_is_mending_once() {
        for source in [
            "<p>a</p>\n\n  <div><p>b</p>\n</div><script>if (a < b && c) {}</script>",
            "<table><tr><td>x</table>",
            "<svg viewBox='0 0 1 1'><path d='M0'/><image xlink:href='a.png'/></svg>",
            "<!-- um --><p>&nbsp;d&eacute;&#8212;</p><pre>\n a\n  b</pre>",
        ] {
            for write in [mend, |text: &str, is_epub3| prettify(text, is_epub3, false)] {
                let once = write(source, true);
                assert_eq!(write(&once, true), once, "{source}");
            }
        }
    }

    #[test]
    fn what_only_xhtml_has_is_not_lost() {
        assert_eq!(body("<p><a id=\"x\"/>um</p>"), "<p><a id=\"x\"></a>um</p>");
        assert_eq!(body("<p>a<![CDATA[ b < c ]]></p>"), "<p>a b &lt; c </p>");
        assert_eq!(body("<p epub:type='z'>a\u{A0}b</p>"), "<p epub:type=\"z\">a&#160;b</p>");
        assert_eq!(body("<?dp n=\"2\"?><p>a</p>"), "<?dp n=\"2\"?><p>a</p>");
        let page =
            "<html><head><title/><meta charset='x'/><script src='a.js'/></head><body/></html>";
        let new = mend(page, true);
        assert!(new.contains("<title></title>\n<script src=\"a.js\"></script>"), "{new}");
        assert!(!new.contains("charset"));
    }

    #[test]
    fn letters_are_written_as_the_entities_the_user_keeps() {
        let write = |kept: &[&str], is_epub3| {
            let kept: Vec<String> = kept.iter().map(ToString::to_string).collect();
            with_entities("a&#160;b – é & \"".into(), &kept, is_epub3)
        };
        assert_eq!(write(&[KEPT], true), "a&#160;b – é & \"");
        assert_eq!(write(&[], true), "a\u{A0}b – é & \"");
        let names = ["&nbsp;", "&ndash;", "&#233;", "&amp;", "&quot;", "nada", "&;"];
        assert_eq!(write(&names, false), "a&nbsp;b &ndash; &#233; & \"");
        assert_eq!(write(&names, true), "a&#160;b – &#233; & \"");
    }

    #[test]
    fn a_drawing_keeps_its_names() {
        let drawing = "<svg:svg xmlns:svg=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 1 1\">\
            <svg:linearGradient id=\"g\"/><svg:image xlink:href=\"a.png\"/></svg:svg>";
        assert_eq!(
            body(drawing),
            "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 1 1\">\
             <linearGradient id=\"g\"/><image xlink:href=\"a.png\"/></svg>"
        );
    }

    #[test]
    fn what_is_too_deep_is_left_as_it_is() {
        let deep = "<div>".repeat(100_000);
        assert_eq!(mend(&deep, true), deep);
    }

    #[test]
    fn a_chapter_is_written_with_a_block_to_a_line() {
        let page = "<html><head><title>t</title></head><body><h1>Um\n  dois</h1>\
            <ul><li>a <b>b</b></li><li>c</li></ul><pre> x\n  y</pre></body></html>";
        let new = prettify(page, true, false);
        let body = &new[new.find("<body>").unwrap()..];
        let expected = "<body>\n  <h1>Um dois</h1>\n\n  <ul>\n    <li>a <b>b</b></li>\n\n    \
            <li>c</li>\n  </ul>\n\n  <pre> x\n  y</pre>\n</body>\n</html>";
        assert_eq!(body, expected);
        assert!(prettify(page, true, true).contains("<h1>Um\n  dois</h1>"));
    }

    #[test]
    fn only_the_chapters_that_change_are_told() {
        let good = mend("<p>a</p>", true);
        let opf = "<package version='3.0'><manifest/><spine/></package>";
        let files = [
            ("l.opf", opf),
            ("a.xhtml", good.as_str()),
            ("b.xhtml", "<link href='e.css'/><p>a  b"),
            ("e.css", "p{white-space: pre}"),
        ];
        let book = Book::new(files.map(|(path, data)| (path.into(), data.into())).into());
        let mended = book.mended(Mending::Mend, &[KEPT.into()]);
        assert_eq!(mended.iter().map(|(path, _)| path.as_str()).collect::<Vec<_>>(), ["b.xhtml"]);
        let pretty = book.mended(Mending::Prettify, &[KEPT.into()]);
        assert!(pretty.iter().any(|(_, text)| text.contains("<p>a  b</p>")), "{pretty:?}");
    }
}
