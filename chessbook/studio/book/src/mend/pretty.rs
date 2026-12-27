//! A chapter as XHTML with one block to a line, each indented by how many it is
//! in.

use super::dom::{Data, Dom, Element, Node, SPACE};
use super::write::{
    attributes, doctype, holds_text, is_empty, is_inline, is_structural, keeps_space, leaf,
};

const INDENT: &str = "  ";

pub fn write(dom: &Dom, is_epub3: bool, keeps_space: bool) -> String {
    let writer = Writer { dom, is_epub3, keeps_space };
    format!("{}{}", doctype(is_epub3), writer.inside(dom.node(0), 0))
}

struct Writer<'a> {
    dom: &'a Dom,
    is_epub3: bool,
    keeps_space: bool,
}

/// One space for each stretch of it.
fn condensed(text: &str) -> String {
    let mut after_space = false;
    let mut kept = String::with_capacity(text.len());
    for letter in text.chars() {
        let is_space = SPACE.contains(&letter);
        if !(is_space && after_space) {
            kept.push(if is_space { ' ' } else { letter });
        }
        after_space = is_space;
    }
    kept
}

impl Writer<'_> {
    /// What is in an element whose children are `depth` levels in.
    fn inside(&self, node: &Node, depth: usize) -> String {
        let name = node.name();
        let is_structural = is_structural(name) || matches!(node.data, Data::Document);
        let is_inline_here = is_inline(name);
        let has_lines = !matches!(name, "head" | "html");
        let indent = INDENT.repeat(depth);
        let mut written = String::new();
        let mut lacks_title = name == "head";
        let mut holds_blocks = false;
        // What a line begins after, as one does in what holds lines.
        let last = |written: &str| match written.chars().next_back() {
            None if is_structural => Some('\n'),
            last => last,
        };
        let at_line = |written: &str| last(written) == Some('\n');
        for child in self.dom.children(node) {
            let is_space =
                matches!(&child.data, Data::Text(text) if text.trim_matches(SPACE).is_empty());
            match &child.data {
                Data::Text(text) if is_space => {
                    if keeps_space(name) {
                        written.push_str(text);
                    } else if (is_inline_here || holds_text(name))
                        && !last(&written).is_some_and(|last| SPACE.contains(&last))
                    {
                        written.push(' ');
                    }
                }
                Data::Text(_) => {
                    let mut text = leaf(node, child);
                    if !keeps_space(name) && !self.keeps_space {
                        text = condensed(&text);
                    }
                    if is_structural && at_line(&written) {
                        written.push_str(&indent);
                        text.drain(..text.len() - text.trim_start_matches(SPACE).len());
                    }
                    written.push_str(&text);
                }
                Data::Element(element) => {
                    lacks_title &= element.name != "title";
                    let new = self.element(child, element, node, depth);
                    if !is_inline(&element.name) {
                        holds_blocks = true;
                        if !at_line(&written) {
                            written.push_str(if has_lines { "\n\n" } else { "\n" });
                        }
                        written.push_str(&new);
                    } else if is_structural && at_line(&written) {
                        written.push_str(&indent);
                        written.push_str(new.trim_start_matches(SPACE));
                    } else {
                        written.push_str(&new);
                    }
                }
                _ => written.push_str(&leaf(node, child)),
            }
        }
        if lacks_title {
            if !at_line(&written) {
                written.push('\n');
            }
            written.push_str(&format!("{indent}<title></title>\n"));
        }
        // One of a line that holds blocks ends as one of them.
        if is_inline_here && holds_blocks {
            if !at_line(&written) {
                written.push_str("\n\n");
            }
            written.push_str(&indent);
        }
        written
    }

    fn element(&self, node: &Node, element: &Element, parent: &Node, depth: usize) -> String {
        let name = &element.name;
        let attributes = attributes(element, self.is_epub3);
        let indent = INDENT.repeat(depth);
        // A line is left empty after the blocks of the text.
        let after = if matches!(parent.name(), "head") || name == "html" { "\n" } else { "\n\n" };
        let deeper = is_structural(name) && name != "html";
        let mut inside = if is_empty(name) {
            String::new()
        } else {
            self.inside(node, depth + usize::from(deeper))
        };
        if !keeps_space(name) && !is_inline(name) {
            inside.truncate(inside.trim_end_matches(SPACE).len());
        }
        let holds_nothing = inside.trim_matches(SPACE).is_empty();
        if is_empty(name) || (element.is_foreign && holds_nothing) {
            let tag = format!("<{name}{attributes}/>");
            return match () {
                () if !is_inline(name) => format!("{indent}{tag}{after}"),
                () if name == "br" && is_structural(parent.name()) => format!("{tag}{after}"),
                () => tag,
            };
        }
        let (open, close) = (format!("<{name}{attributes}>"), format!("</{name}>"));
        if is_structural(name) {
            if inside.is_empty() {
                return format!("{indent}{open}{close}{after}");
            }
            return format!("{indent}{open}\n{inside}\n{indent}{close}{after}");
        }
        if is_inline(name) {
            return format!("{open}{inside}{close}");
        }
        let inside = if keeps_space(name) { &inside } else { inside.trim_start_matches(SPACE) };
        format!("{indent}{open}{inside}{close}{after}")
    }
}
