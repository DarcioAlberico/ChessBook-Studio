//! A small XHTML parser that keeps the source.
//!
//! The person reading a translated book is often looking at its XHTML, so
//! everything that is not translated must stay as it was, byte for byte. The
//! tree is therefore a flat list of slices of the source, in order: an element
//! is its opening tag and the nodes up to `end`.
//!
//! Tolerant on purpose: an unmatched closing tag is kept as raw text and an
//! unclosed element ends where its parent does.

use std::sync::LazyLock;

use indexmap::IndexMap;
use regex::Regex;

use super::entities::unescape;
use crate::json::{Value, json};
use crate::pystr;
use crate::regexes::compile;

/// Comments, sections, instructions and declarations; then the two tags.
static TOKEN: LazyLock<Regex> = LazyLock::new(|| {
    compile(concat!(
        r"(?s)<!--.*?-->|<!\[CDATA\[.*?\]\]>|<\?.*?\?>|<![^>]*>",
        r"|</\s*(?<closing>[A-Za-z][\w:.-]*)\s*>",
        r"|<(?<opening>[A-Za-z][\w:.-]*)",
        r#"(?<attributes>(?:\s+[^\s=/>]+(?:\s*=\s*(?:"[^"]*"|'[^']*'|[^\s"'>]+))?)*)"#,
        r"\s*(?<closed>/?)>",
    ))
});
static ATTRIBUTE: LazyLock<Regex> =
    LazyLock::new(|| compile(r#"([^\s=/>]+)(?:\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s"'>]+)))?"#));

const VOID_TAGS: [&str; 14] = [
    "area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "param", "source",
    "track", "wbr",
];

pub struct Element<'a> {
    pub tag: String,
    pub attributes: &'a str,
    /// Index after the element's last node, the closing tag included.
    pub end: usize,
    /// Whether that last node is its closing tag.
    pub closed: bool,
}

impl Element<'_> {
    /// Names in lower case; of two attributes with one name, the last counts.
    pub fn attributes(&self) -> IndexMap<String, String> {
        let mut attributes = IndexMap::new();
        for found in ATTRIBUTE.captures_iter(self.attributes) {
            let value = (2..=4).find_map(|group| found.get(group)).map_or("", |m| m.as_str());
            attributes.insert(found[1].to_lowercase(), unescape(value).into_owned());
        }
        attributes
    }

    /// Index after the element's content.
    pub fn content_end(&self) -> usize {
        self.end - usize::from(self.closed)
    }
}

pub enum Kind<'a> {
    /// Text as in the source, entities included.
    Text,
    /// A comment, an instruction, a doctype, CDATA, or a stray closing tag.
    Raw,
    Open(Element<'a>),
    Close,
}

pub struct Node<'a> {
    pub kind: Kind<'a>,
    pub source: &'a str,
    offset: usize,
}

pub struct Tree<'a> {
    text: &'a str,
    pub nodes: Vec<Node<'a>>,
}

impl<'a> Tree<'a> {
    pub fn parse(text: &'a str) -> Tree<'a> {
        let mut nodes: Vec<Node> = Vec::new();
        let mut open: Vec<usize> = Vec::new();
        let mut done = 0;
        for found in TOKEN.captures_iter(text) {
            let token = found.get_match();
            if token.start() > done {
                let source = &text[done..token.start()];
                nodes.push(Node { kind: Kind::Text, source, offset: done });
            }
            done = token.end();
            let at = nodes.len();
            let kind = if let Some(name) = found.name("opening") {
                let tag = name.as_str().to_lowercase();
                let is_leaf = !found["closed"].is_empty() || VOID_TAGS.contains(&tag.as_str());
                if !is_leaf {
                    open.push(at);
                }
                let attributes = found.name("attributes").map_or("", |m| m.as_str());
                Kind::Open(Element { tag, attributes, end: at + 1, closed: false })
            } else if let Some(name) = found.name("closing") {
                close(&mut nodes, &mut open, &name.as_str().to_lowercase())
            } else {
                Kind::Raw
            };
            nodes.push(Node { kind, source: token.as_str(), offset: token.start() });
        }
        if done < text.len() {
            nodes.push(Node { kind: Kind::Text, source: &text[done..], offset: done });
        }
        let end = nodes.len();
        for at in open {
            if let Kind::Open(element) = &mut nodes[at].kind {
                element.end = end;
            }
        }
        Tree { text, nodes }
    }

    /// The source of nodes `from..to`.
    pub fn source(&self, from: usize, to: usize) -> &'a str {
        let offset = |at: usize| self.nodes.get(at).map_or(self.text.len(), |node| node.offset);
        &self.text[offset(from)..offset(to)]
    }

    /// The tree as rows `[parent, kind, source, tag, closing tag, attributes]`,
    /// where a parent is a row number from one, and zero is the document.
    pub fn to_value(&self) -> Value {
        let mut rows: Vec<Value> = Vec::with_capacity(self.nodes.len());
        let mut open: Vec<(usize, usize)> = Vec::new();
        for (at, node) in self.nodes.iter().enumerate() {
            while open.last().is_some_and(|&(end, _)| end <= at) {
                open.pop();
            }
            let parent = open.last().map_or(0, |&(_, row)| row);
            match &node.kind {
                Kind::Text => rows.push(json!([parent, "text", node.source])),
                Kind::Raw => rows.push(json!([parent, "raw", node.source])),
                Kind::Close => {}
                Kind::Open(element) => {
                    let closing = self.source(element.content_end(), element.end);
                    let closing = if element.closed { closing } else { "" };
                    let attributes: Value =
                        element.attributes().into_iter().map(|(k, v)| (k, json!(v))).collect();
                    rows.push(json!([
                        parent,
                        "element",
                        node.source,
                        element.tag,
                        closing,
                        attributes
                    ]));
                    open.push((element.end, rows.len()));
                }
            }
        }
        Value::Array(rows)
    }
}

/// Ends the innermost open element called `tag`, and all those inside it.
fn close(nodes: &mut [Node], open: &mut Vec<usize>, tag: &str) -> Kind<'static> {
    let end = nodes.len();
    let matching = open
        .iter()
        .rposition(|&at| matches!(&nodes[at].kind, Kind::Open(element) if element.tag == tag));
    let Some(depth) = matching else { return Kind::Raw };
    for (index, at) in open.drain(depth..).enumerate() {
        if let Kind::Open(element) = &mut nodes[at].kind {
            element.closed = index == 0;
            element.end = end + usize::from(element.closed);
        }
    }
    Kind::Close
}

/// Whether `classes`, a `class` attribute, names one of `wanted`.
pub fn has_class(classes: &str, wanted: &[&str]) -> bool {
    pystr::split(classes).iter().any(|class| wanted.contains(class))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn damaged_markup_keeps_its_shape() {
        let text = "x <p a='1' CLASS=\"b &amp; c\">a <b>b <i>c</b></q> d<br>";
        let tree = Tree::parse(text);
        assert_eq!(tree.source(0, tree.nodes.len()), text);
        assert_eq!(
            tree.to_value(),
            json!([
                [0, "text", "x "],
                [0, "element", "<p a='1' CLASS=\"b &amp; c\">", "p", "", {"a": "1", "class": "b & c"}],
                [2, "text", "a "],
                [2, "element", "<b>", "b", "</b>", {}],
                [4, "text", "b "],
                [4, "element", "<i>", "i", "", {}],
                [6, "text", "c"],
                [2, "raw", "</q>"],
                [2, "text", " d"],
                [2, "element", "<br>", "br", "", {}],
            ])
        );
    }
}
