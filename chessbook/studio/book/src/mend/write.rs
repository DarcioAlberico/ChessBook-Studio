//! A chapter as XHTML, as near to how it was written as can be.

use super::dom::{Data, Dom, Element, INSTRUCTION, Node, SPACE};

/// The elements that are part of a line.
pub fn is_inline(name: &str) -> bool {
    matches!(
        name,
        "a" | "abbr"
            | "acronym"
            | "b"
            | "bdo"
            | "big"
            | "br"
            | "button"
            | "cite"
            | "code"
            | "del"
            | "dfn"
            | "em"
            | "font"
            | "i"
            | "image"
            | "img"
            | "input"
            | "ins"
            | "kbd"
            | "label"
            | "map"
            | "mark"
            | "nobr"
            | "object"
            | "q"
            | "ruby"
            | "rp"
            | "rt"
            | "s"
            | "samp"
            | "select"
            | "small"
            | "span"
            | "strike"
            | "strong"
            | "sub"
            | "sup"
            | "textarea"
            | "tt"
            | "u"
            | "var"
            | "wbr"
            | "mbp:nu"
            | "mi"
            | "mn"
            | "mo"
            | "ms"
            | "mspace"
            | "mtext"
            | "msub"
            | "msup"
            | "msubsup"
    )
}

/// The ones whose space is to be seen.
pub fn keeps_space(name: &str) -> bool {
    matches!(name, "code" | "cs" | "pre" | "textarea" | "script" | "style")
}

/// The ones that hold others, each on a line of its own.
pub fn is_structural(name: &str) -> bool {
    matches!(
        name,
        "article"
            | "aside"
            | "blockquote"
            | "body"
            | "canvas"
            | "colgroup"
            | "div"
            | "dl"
            | "figure"
            | "footer"
            | "head"
            | "header"
            | "hr"
            | "html"
            | "ol"
            | "section"
            | "table"
            | "tbody"
            | "tfoot"
            | "thead"
            | "td"
            | "th"
            | "tr"
            | "ul"
            | "math"
            | "maction"
            | "annotation"
            | "annotation-xml"
            | "menclose"
            | "mfrac"
            | "mmultiscripts"
            | "mover"
            | "mpadded"
            | "mphantom"
            | "mroot"
            | "mrow"
            | "semantics"
            | "msqrt"
            | "mstyle"
            | "mtable"
            | "mtd"
            | "mtr"
            | "munder"
            | "munderover"
            | "nav"
    )
}

/// The ones that hold a text.
pub fn holds_text(name: &str) -> bool {
    matches!(
        name,
        "address"
            | "caption"
            | "dd"
            | "div"
            | "dt"
            | "figcaption"
            | "h1"
            | "h2"
            | "h3"
            | "h4"
            | "h5"
            | "h6"
            | "legend"
            | "li"
            | "option"
            | "p"
            | "td"
            | "th"
            | "title"
    )
}

/// The ones that never hold anything.
pub fn is_empty(name: &str) -> bool {
    matches!(
        name,
        "area"
            | "base"
            | "basefont"
            | "bgsound"
            | "br"
            | "col"
            | "command"
            | "embed"
            | "event-source"
            | "frame"
            | "hr"
            | "img"
            | "input"
            | "keygen"
            | "link"
            | "meta"
            | "param"
            | "source"
            | "spacer"
            | "track"
            | "wbr"
            | "mbp:pagebreak"
            | "mglyph"
            | "mspace"
            | "mprescripts"
            | "none"
            | "maligngroup"
            | "malignmark"
            | "msline"
    )
}

/// Whether what is inside is written as it is.
fn is_raw(node: &Node) -> bool {
    match &node.data {
        Data::Element(it) => !it.is_foreign && matches!(it.name.as_str(), "script" | "style"),
        _ => false,
    }
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

/// A text or a comment that is a child of `parent`.
pub fn leaf(parent: &Node, node: &Node) -> String {
    match &node.data {
        Data::Text(text) if is_raw(parent) => text.to_string(),
        Data::Text(text) => escape(text),
        Data::Comment(text) => match text.strip_prefix(INSTRUCTION) {
            Some(instruction) => format!("<?{instruction}?>"),
            // Which XML has no way to write in one.
            None => format!("<!--{}-->", text.replace("--", "- -")),
        },
        _ => String::new(),
    }
}

/// The start of a file, up to its root.
pub fn doctype(is_epub3: bool) -> &'static str {
    if is_epub3 {
        "<!DOCTYPE html>\n\n"
    } else {
        "<!DOCTYPE html PUBLIC \"-//W3C//DTD XHTML 1.1//EN\"\n  \
         \"http://www.w3.org/TR/xhtml11/DTD/xhtml11.dtd\">\n\n"
    }
}

/// The attributes of an element as they are written, with the ones it is to
/// have.
pub fn attributes(element: &Element, is_epub3: bool) -> String {
    let mut written = String::new();
    let mut write = |name: &str, value: &str| {
        written.push_str(&format!(" {name}=\"{}\"", escape(value).replace('"', "&quot;")));
    };
    for (name, value) in &element.attributes {
        // What a tag that is broken leaves behind is no name of an attribute.
        let is_name = name.starts_with(|it: char| it.is_alphabetic() || "_:".contains(it))
            && !name.contains(|it: char| "\"'<&/,;(){}[]".contains(it));
        if is_name {
            write(name, value);
        }
    }
    let is_sheet = element.name == "link" && element.attribute("rel") == Some("stylesheet");
    if is_sheet && element.attribute("type").is_none() {
        write("type", "text/css");
    }
    if element.name == "html" {
        if element.attribute("xmlns").is_none() {
            write("xmlns", "http://www.w3.org/1999/xhtml");
        }
        if is_epub3 && element.attribute("xmlns:epub").is_none() {
            write("xmlns:epub", "http://www.idpf.org/2007/ops");
        }
    }
    written
}

pub fn write(dom: &Dom, is_epub3: bool) -> String {
    let writer = Writer { dom, is_epub3 };
    format!("{}{}", doctype(is_epub3), writer.inside(dom.node(0)))
}

struct Writer<'a> {
    dom: &'a Dom,
    is_epub3: bool,
}

impl Writer<'_> {
    fn inside(&self, node: &Node) -> String {
        let name = node.name();
        let breaks = is_structural(name) && !is_inline(name) && !keeps_space(name);
        let mut written = String::new();
        // Whether a line was just ended here and not in the source.
        let mut broke = false;
        let mut lacks_title = name == "head";
        for child in self.dom.children(node) {
            match &child.data {
                Data::Element(element) => {
                    written.push_str(&self.element(child, element));
                    lacks_title &= element.name != "title";
                    broke = breaks && !is_inline(&element.name);
                    if broke {
                        written.push('\n');
                    }
                }
                Data::Text(_) => {
                    let text = leaf(node, child);
                    let mut rest = text.as_str();
                    if std::mem::take(&mut broke) {
                        let is_space = rest.trim_matches(SPACE).is_empty();
                        rest = match rest.find('\n') {
                            Some(end) if is_space || end == 0 => &rest[end + 1..],
                            _ => rest,
                        };
                    }
                    written.push_str(rest);
                }
                _ => written.push_str(&leaf(node, child)),
            }
        }
        if lacks_title {
            written.push_str("<title></title>\n");
        }
        written
    }

    fn element(&self, node: &Node, element: &Element) -> String {
        let name = &element.name;
        let attributes = attributes(element, self.is_epub3);
        let inside = self.inside(node);
        if is_empty(name) {
            // The parser gives what followed an unknown one of these to it.
            return format!("<{name}{attributes}/>{inside}");
        }
        if element.is_foreign && inside.trim_matches(SPACE).is_empty() {
            return format!("<{name}{attributes}/>");
        }
        if matches!(name.as_str(), "html" | "body") {
            let inside = inside.trim_start_matches(['\n', '\r']).trim_end_matches(SPACE);
            return format!("<{name}{attributes}>\n{inside}\n</{name}>\n");
        }
        format!("<{name}{attributes}>{inside}</{name}>")
    }
}
