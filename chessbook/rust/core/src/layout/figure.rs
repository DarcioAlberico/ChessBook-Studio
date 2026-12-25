//! Diagrams put into a chapter that already exists.
//!
//! The chapter may be anybody's, so it is changed as text: parsing and writing
//! it again would reformat what the author wrote.

use std::sync::LazyLock;

use regex::{Regex, escape};

use crate::json::{Get, Value};
use crate::render::xmltext::xml_escape;

/// A drawing in the book, as seen from the document that shows it.
pub struct Drawing {
    pub fen: String,
    pub alt_text: String,
    /// Relative to that document, and percent-encoded.
    pub href: String,
}

impl Drawing {
    pub fn from_value(data: &Value) -> Drawing {
        Drawing { fen: data.text("fen"), alt_text: data.text("alt_text"), href: data.text("href") }
    }

    /// The figure of the markup contract.
    pub fn figure(&self) -> String {
        format!(
            r#"<figure class="cb-diagram" data-fen="{}" data-mode="svg">{}</figure>"#,
            xml_escape(&self.fen),
            self.image("")
        )
    }

    /// An image for the middle of a sentence, where no figure may go.
    fn inline(&self) -> String {
        self.image(&format!(r#"data-fen="{}" "#, xml_escape(&self.fen)))
    }

    fn image(&self, attributes: &str) -> String {
        format!(
            r#"<img {attributes}class="cb-svg" src="{}" alt="{}"/>"#,
            xml_escape(&self.href),
            xml_escape(&self.alt_text)
        )
    }
}

fn pattern(text: &str) -> Regex {
    Regex::new(text).expect("a valid pattern")
}

/// Shows `drawing` wherever a chapter showed the image file called one of
/// `names`, which are the spellings of one name.
///
/// The name alone decides, because documents at different depths spell the path
/// differently; it has to be whole, or `1.png` would claim `11.png` too. A
/// paragraph that only held the image gives way to the figure, unless it has an
/// id that something may link to.
pub fn replace_image(text: &str, names: &[String], drawing: &Drawing) -> String {
    static ID: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?i)(?-u:\s)id(?-u:\s)*="));
    static PARAGRAPH: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?i)<p(?-u:\b)[^>]*>|</p>"));

    let names: Vec<String> =
        names.iter().filter(|name| !name.is_empty()).map(|name| escape(name)).collect();
    if names.is_empty() {
        return text.to_string();
    }
    // White space and word ends are the ASCII ones: markup has no others, and the
    // Unicode ones take milliseconds to compile, once for every chapter.
    let image = format!(
        r#"<img(?-u:\b)[^>]*(?-u:\b)src(?-u:\s)*=(?-u:\s)*["'](?:[^"']*/)?(?:{})["'][^>]*>"#,
        names.join("|")
    );

    let alone = pattern(&format!(r"(?i)<p(?-u:\b)([^>]*)>(?-u:\s)*{image}(?-u:\s)*</p>"));
    let text = alone.replace_all(text, |found: &regex::Captures| {
        if ID.is_match(&found[1]) { found[0].to_string() } else { drawing.figure() }
    });

    let mut out = String::with_capacity(text.len());
    let mut done = 0;
    let mut in_paragraph = false;
    for found in pattern(&format!("(?i){image}")).find_iter(&text) {
        let between = &text[done..found.start()];
        if let Some(last) = PARAGRAPH.find_iter(between).last() {
            in_paragraph = !last.as_str().starts_with("</");
        }
        out += between;
        out += &if in_paragraph { drawing.inline() } else { drawing.figure() };
        done = found.end();
    }
    out + &text[done..]
}

/// Adds markup at the end of a chapter; `None` when it has no body to end.
pub fn append_to_body(text: &str, markup: &str) -> Option<String> {
    static END: LazyLock<Regex> = LazyLock::new(|| pattern("(?i)</body>"));
    let end = END.find_iter(text).last()?.start();
    Some(format!("{}{markup}\n{}", &text[..end], &text[end..]))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn drawing() -> Drawing {
        Drawing {
            fen: "8/8/8/8/8/8/8/K1k5 w - - 0 1".into(),
            alt_text: r#"$1 \1 "K" & k"#.into(),
            href: "../Images/dg_1.svg".into(),
        }
    }

    fn replaced(text: &str) -> String {
        let drawing = drawing();
        replace_image(text, &["a b.png".into(), "a%20b.png".into()], &drawing)
            .replace(&drawing.figure(), "FIGURE")
            .replace(&drawing.inline(), "INLINE")
    }

    #[test]
    fn markup_is_the_contracts() {
        assert_eq!(
            drawing().figure(),
            "<figure class=\"cb-diagram\" data-fen=\"8/8/8/8/8/8/8/K1k5 w - - 0 1\" \
             data-mode=\"svg\"><img class=\"cb-svg\" src=\"../Images/dg_1.svg\" \
             alt=\"$1 \\1 &quot;K&quot; &amp; k\"/></figure>"
        );
        assert!(drawing().inline().starts_with("<img data-fen=\"8/8/"));
    }

    #[test]
    fn a_paragraph_of_its_own_gives_way() {
        assert_eq!(replaced("<p>\n<img src='../a b.png'/> </p>"), "FIGURE");
        assert_eq!(replaced(r#"<P class="x"><IMG alt="" SRC = "a%20b.png"></P>"#), "FIGURE");
        assert_eq!(replaced(r#"<p id="p1"><img src="a b.png"/></p>"#), r#"<p id="p1">INLINE</p>"#);
    }

    #[test]
    fn a_sentence_keeps_an_image() {
        assert_eq!(
            replaced("<p>See <img src=\"a b.png\"/>\nand <img src=\"i/a b.png\"/>.</p>"),
            "<p>See INLINE\nand INLINE.</p>"
        );
        assert_eq!(
            replaced("<p>x</p><div><img src=\"a b.png\"/></div><p>y <img src=\"a b.png\"/></p>"),
            "<p>x</p><div>FIGURE</div><p>y INLINE</p>"
        );
        assert_eq!(replaced("<pre><img src=\"a b.png\"/></pre>"), "<pre>FIGURE</pre>");
    }

    #[test]
    fn other_images_stay() {
        for text in [
            r#"<p><img src="xa b.png"/></p>"#,
            r#"<img src="a b.png.svg"/>"#,
            r#"<img src="aXb.png"/>"#,
            r#"<img alt="a b.png" src="c.png"/>"#,
            "",
        ] {
            assert_eq!(replaced(text), text);
        }
        assert_eq!(
            replace_image("<img src=\"\"/>", &[String::new()], &drawing()),
            "<img src=\"\"/>"
        );
    }

    #[test]
    fn markup_goes_before_the_last_body_end() {
        let chapter = "<body><p>é</p></BODY></html>";
        assert_eq!(append_to_body(chapter, "X").unwrap(), "<body><p>é</p>X\n</BODY></html>");
        assert_eq!(append_to_body("<p/>", "X"), None);
    }
}
