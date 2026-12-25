//! The prose of an XHTML document, cut out and put back.
//!
//! A *unit* is a block element, or a `span.cb-comment` (a note run into a line
//! of moves). One that contains others, such as a `div` of paragraphs, holds
//! only its own direct text; the nested units are their own.
//!
//! The service sees a unit's text with every inline tag, every opaque element
//! (a move, an image, a code span) and every piece of notation turned into a
//! sentinel. Game headers, movetext, diagrams, code and attributes never
//! change. A `<wbr>` is left out: it says where a word of the source may
//! break, and would only cut that word in two for the service.

use std::mem::take;
use std::sync::LazyLock;

use regex::Regex;

use super::comment::collapse;
use super::entities::{escape, unescape};
use super::markup::{Element, Kind, Node, Tree, has_class};
use super::notation::{ChessTokens, chess_token_pattern, convert_notation, has_prose};
use super::sentinel::{self, sentinel};
use crate::error::Result;
use crate::pystr;
use crate::regexes::compile;

const BLOCK_TAGS: [&str; 32] = [
    "p",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "li",
    "dt",
    "dd",
    "td",
    "th",
    "caption",
    "figcaption",
    "blockquote",
    "title",
    "div",
    "section",
    "article",
    "aside",
    "header",
    "footer",
    "nav",
    "main",
    "summary",
    "details",
    "address",
    "legend",
    "label",
    "fieldset",
    "form",
    "body",
];
/// Classes that also mark a unit, whatever the tag.
const UNIT_CLASSES: [&str; 1] = ["cb-comment"];

/// Elements never entered: their source is copied through.
const SKIP_TAGS: [&str; 18] = [
    "script", "style", "svg", "math", "pre", "code", "kbd", "samp", "var", "textarea", "select",
    "option", "object", "iframe", "video", "audio", "canvas", "noscript",
];
const SKIP_CLASSES: [&str; 6] = [
    "cb-game-header", // players, event, site: names, not prose
    "cb-diagram",
    "cb-font-board",
    "cb-index-entry", // a name and its page references
    "cb-index-refs",
    "code", // the hidden translation snapshot
];

/// Inline elements the service sees as a single sentinel.
const OPAQUE_TAGS: [&str; 5] = ["img", "br", "hr", "input", "button"];
const OPAQUE_CLASSES: [&str; 17] = [
    "cb-move",
    "cb-movenum",
    "cb-nag",
    "cb-piece",
    "cb-elo",
    "cb-eco",
    "cb-date",
    "cb-round",
    "cb-result",
    "cb-game-number",
    "cb-stm-marker",
    "cb-ref",
    "cb-index-name",
    "cb-name",
    "cb-event-name",
    "cb-site",
    "cb-opening-name",
];

#[derive(Clone, Copy, PartialEq, Eq)]
enum Role {
    Skipped,
    Unit,
    Opaque,
    Inline,
}

fn role(element: &Element) -> Role {
    let tag = element.tag.as_str();
    let attributes = element.attributes();
    let is = |tags: &[&str], classes: &[&str]| {
        tags.contains(&tag)
            || attributes.get("class").is_some_and(|names| has_class(names, classes))
    };
    if is(&SKIP_TAGS, &SKIP_CLASSES) {
        Role::Skipped
    } else if is(&BLOCK_TAGS, &UNIT_CLASSES) {
        Role::Unit
    } else if is(&OPAQUE_TAGS, &OPAQUE_CLASSES) {
        Role::Opaque
    } else {
        Role::Inline
    }
}

/// Whether `node` is a `<wbr>`, or the closing tag some tools write after it.
fn is_break_hint(node: &Node) -> bool {
    static CLOSING: LazyLock<Regex> = LazyLock::new(|| compile(r"(?i)^</\s*wbr\s*>$"));
    match &node.kind {
        Kind::Open(element) => element.tag == "wbr",
        Kind::Raw => CLOSING.is_match(node.source),
        Kind::Text | Kind::Close => false,
    }
}

/// What a sentinel of a unit stands for.
pub enum Token<'a> {
    Open(&'a str),
    Close(&'a str),
    Opaque(&'a str),
    San(String),
    /// A nested unit, by its index.
    Unit(usize),
}

impl Token<'_> {
    pub fn kind(&self) -> &'static str {
        match self {
            Token::Open(_) => "open",
            Token::Close(_) => "close",
            Token::Opaque(_) => "opaque",
            Token::San(_) => "san",
            Token::Unit(_) => "unit",
        }
    }
}

pub struct Unit<'a> {
    /// The element's node.
    at: usize,
    nested: bool,
    /// What the service sees.
    pub protected: String,
    pub tokens: Vec<Token<'a>>,
    /// Spaces that part an inline unit from the moves around it; the service
    /// never sees them.
    edges: (String, String),
}

impl<'a> Unit<'a> {
    fn hide(&mut self, token: Token<'a>) {
        self.protected.push_str(&sentinel(self.tokens.len()));
        self.tokens.push(token);
    }

    fn add_text(&mut self, source: &str, pattern: &ChessTokens) {
        let text = collapse(&unescape(source));
        let mut done = 0;
        for found in pattern.find_iter(&text) {
            self.protected.push_str(&text[done..found.start]);
            self.hide(Token::San(text[found.clone()].to_string()));
            done = found.end;
        }
        self.protected.push_str(&text[done..]);
    }

    /// Takes the spaces around the text off, and keeps those of an inline unit.
    fn trim(&mut self, is_inline: bool) {
        let text = take(&mut self.protected);
        let trimmed = pystr::strip(&text);
        if is_inline && !trimmed.is_empty() {
            let (head, tail) = text.split_once(trimmed).unwrap_or_default();
            self.edges = (head.into(), tail.into());
        }
        self.protected = trimmed.into();
    }
}

/// How a document is written back.
#[derive(Clone, Copy)]
pub struct Rendering<'a> {
    pub source: &'a str,
    pub target: &'a str,
    /// Whether the notation in the prose changes language too.
    pub convert: bool,
    /// Whether the document now says it is in the target language.
    pub set_language: bool,
}

pub struct Document<'a> {
    tree: Tree<'a>,
    roles: Vec<Role>,
    /// In document order, a unit before those nested in it.
    pub units: Vec<Unit<'a>>,
}

impl<'a> Document<'a> {
    /// Parses `text` and cuts it into units; `language` tells how it writes
    /// its notation.
    pub fn new(text: &'a str, language: &str) -> Document<'a> {
        let tree = Tree::parse(text);
        let roles = tree.nodes.iter().map(|node| match &node.kind {
            Kind::Open(element) => role(element),
            _ => Role::Inline,
        });
        let roles = roles.collect();
        let mut document = Document { tree, roles, units: Vec::new() };
        document.cut(chess_token_pattern(language));
        document
    }

    fn element(&self, unit: usize) -> &Element<'a> {
        match &self.tree.nodes[self.units[unit].at].kind {
            Kind::Open(element) => element,
            _ => unreachable!("a unit starts at an element"),
        }
    }

    fn cut(&mut self, pattern: &ChessTokens) {
        // The units being read, innermost last.
        let mut reading: Vec<usize> = Vec::new();
        let mut at = 0;
        loop {
            while let Some(&unit) = reading.last() {
                let element = self.element(unit);
                if element.content_end() != at {
                    break;
                }
                at = element.end;
                let is_inline = !BLOCK_TAGS.contains(&element.tag.as_str());
                self.units[unit].trim(is_inline);
                reading.pop();
            }
            let Some(node) = self.tree.nodes.get(at) else { break };
            let next = self.units.len();
            let mut unit = reading.last().map(|&unit| &mut self.units[unit]);
            let mut following = at + 1;
            match &node.kind {
                _ if is_break_hint(node) => {}
                Kind::Text => {
                    if let Some(unit) = unit {
                        unit.add_text(node.source, pattern);
                    }
                }
                Kind::Raw => {
                    if let Some(unit) = unit {
                        unit.hide(Token::Opaque(node.source));
                    }
                }
                Kind::Close => {
                    if let Some(unit) = unit {
                        unit.hide(Token::Close(node.source));
                    }
                }
                Kind::Open(element) => match self.roles[at] {
                    Role::Unit => {
                        if let Some(unit) = &mut unit {
                            unit.hide(Token::Unit(next));
                        }
                        let nested = unit.is_some();
                        reading.push(next);
                        self.units.push(Unit {
                            at,
                            nested,
                            protected: String::new(),
                            tokens: Vec::new(),
                            edges: Default::default(),
                        });
                    }
                    Role::Inline => {
                        if let Some(unit) = unit {
                            // Without a closing tag (`<a id="p12"/>`) it is
                            // no pair for the answer to keep in order.
                            unit.hide(if element.closed {
                                Token::Open(node.source)
                            } else {
                                Token::Opaque(node.source)
                            });
                        }
                    }
                    role => match unit {
                        Some(unit) => {
                            following = element.end;
                            unit.hide(Token::Opaque(self.tree.source(at, following)));
                        }
                        // Outside a unit, an opaque element may hold units.
                        None if role == Role::Skipped => following = element.end,
                        None => {}
                    },
                },
            }
            at = following;
        }
    }

    /// The document with each unit that has a translation written back.
    ///
    /// `translated` gives, for each unit, its protected form after the
    /// service; without one the source is kept.
    pub fn render(&self, translated: &[Option<String>], rendering: Rendering) -> Result<String> {
        // A nested unit comes after the one that holds it, so going backwards
        // finds it written. It is moved into its place, never copied there and
        // kept as well: markup nested thousands deep would fill the memory.
        let mut written: Vec<String> = vec![String::new(); self.units.len()];
        for index in (0..self.units.len()).rev() {
            let element = self.element(index);
            let at = self.units[index].at;
            let inner = match translated.get(index).and_then(Option::as_deref) {
                Some(answer) => self.write_translation(index, answer, &mut written, rendering)?,
                None => self.write_source(index, &mut written, rendering),
            };
            written[index] = [
                self.tree.nodes[at].source,
                &inner,
                if element.closed { self.tree.nodes[element.content_end()].source } else { "" },
            ]
            .concat();
        }

        let mut out = String::new();
        let mut done = 0;
        for (index, unit) in self.units.iter().enumerate().filter(|(_, unit)| !unit.nested) {
            out.push_str(self.tree.source(done, unit.at));
            out.push_str(&written[index]);
            done = self.element(index).end;
        }
        out.push_str(self.tree.source(done, self.tree.nodes.len()));
        Ok(if rendering.set_language { set_language(&out, rendering.target) } else { out })
    }

    fn write_translation(
        &self,
        index: usize,
        answer: &str,
        written: &mut [String],
        rendering: Rendering,
    ) -> Result<String> {
        let unit = &self.units[index];
        let values: Vec<String> = unit
            .tokens
            .iter()
            .map(|token| match token {
                Token::Unit(nested) => take(&mut written[*nested]),
                Token::San(token) if rendering.convert => {
                    convert_notation(token, rendering.source, rendering.target)
                }
                Token::San(token) => token.clone(),
                Token::Open(tag) | Token::Close(tag) | Token::Opaque(tag) => tag.to_string(),
            })
            .collect();
        let text = sentinel::restore(answer, &values, escape)?;
        Ok([&unit.edges.0, text.as_str(), &unit.edges.1].concat())
    }

    /// An untranslated unit: its source, apart from the units nested in it.
    ///
    /// A bare line of moves gets its notation converted, because that is all
    /// there is to translate in it. A unit with prose that was *not*
    /// translated stays exactly as it was, letters included.
    fn write_source(&self, index: usize, written: &mut [String], rendering: Rendering) -> String {
        let unit = &self.units[index];
        let convert = rendering.convert && !has_prose(&unit.protected);
        let mut nested = unit.tokens.iter().filter_map(|token| match token {
            Token::Unit(nested) => Some(*nested),
            _ => None,
        });
        let mut out = String::new();
        let mut at = unit.at + 1;
        while at < self.element(index).content_end() {
            let node = &self.tree.nodes[at];
            let mut following = at + 1;
            match &node.kind {
                Kind::Text if convert => out.push_str(&convert_text(node.source, rendering)),
                Kind::Open(element) if self.roles[at] != Role::Inline => {
                    following = element.end;
                    let unit = if self.roles[at] == Role::Unit { nested.next() } else { None };
                    match unit {
                        Some(unit) => out.push_str(&take(&mut written[unit])),
                        None => out.push_str(self.tree.source(at, following)),
                    }
                }
                _ => out.push_str(node.source),
            }
            at = following;
        }
        out
    }
}

/// Converts the notation in a stretch of source text; one without any keeps
/// its entities as they are written.
fn convert_text(source: &str, rendering: Rendering) -> String {
    let text = unescape(source);
    let changed = chess_token_pattern(rendering.source)
        .replace(&text, |token| convert_notation(token, rendering.source, rendering.target));
    if changed == text { source.to_string() } else { escape(&changed) }
}

/// Points the `<html>` element's language attributes at `target`.
fn set_language(text: &str, target: &str) -> String {
    static HTML_TAG: LazyLock<Regex> = LazyLock::new(|| compile(r"(?i)<html(?:[^\w>][^>]*)?>"));
    static LANGUAGE: LazyLock<Regex> =
        LazyLock::new(|| compile(r#"(?i)((?:xml:)?lang\s*=\s*)(?:"[^"']*"|'[^"']*')"#));

    let Some(tag) = HTML_TAG.find(text) else { return text.to_string() };
    let changed = LANGUAGE.replace_all(tag.as_str(), |found: &regex::Captures| {
        let quote = &found[0][found[0].len() - 1..];
        [&found[1], quote, target, quote].concat()
    });
    [&text[..tag.start()], &changed, &text[tag.end()..]].concat()
}

/// Why an answer cannot be written back as markup, if it cannot.
///
/// Every token has to be there once, and in an order that still nests. A
/// closing tag before its opening tag, or pairs interleaved (`<i>` `<b>`
/// `</i>` `</b>`), would be markup that no longer does.
pub fn markup_problem(translated: &str, kinds: &[&str]) -> Option<String> {
    if let Some(problem) = sentinel::problem(translated, kinds.len()) {
        return Some(problem);
    }
    // Tags nest in the original, so each closes the last one still open.
    let mut closing = vec![None; kinds.len()];
    let mut open = Vec::new();
    for (index, &kind) in kinds.iter().enumerate() {
        match kind {
            "open" => open.push(index),
            "close" => {
                if let Some(opened) = open.pop() {
                    closing[opened] = Some(index);
                }
            }
            _ => {}
        }
    }

    let mut open = Vec::new();
    for index in sentinel::indices(translated).into_iter().map(|index| index as usize) {
        match kinds[index] {
            "open" => open.push(index),
            "close" => {
                let Some(opened) = open.pop() else {
                    return Some("a closing tag came back before its opening tag".into());
                };
                if closing[opened].is_some_and(|expected| expected != index) {
                    return Some("the service interleaved inline tags".into());
                }
            }
            _ => {}
        }
    }
    (!open.is_empty()).then(|| "an opening tag came back without its closing tag".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAGE: &str = "<html lang='en'><body><p>After 14...Qxh7+ <i>White</i> &amp; <b>wins</b>.\
        </p><p>1.e4 e5 2.Nf3 <br/></p><pre>Nf3</pre><div><p>One</p> two</div></body></html>";

    fn render(translated: &[Option<&str>]) -> String {
        let translated: Vec<_> = translated.iter().map(|text| text.map(String::from)).collect();
        let rendering = Rendering { source: "en", target: "pt", convert: true, set_language: true };
        Document::new(PAGE, "en").render(&translated, rendering).unwrap()
    }

    #[test]
    fn prose_is_cut_out_and_put_back() {
        let document = Document::new(PAGE, "en");
        let seen: Vec<&str> = document.units.iter().map(|unit| unit.protected.as_str()).collect();
        assert_eq!(
            seen,
            [
                "⟦0⟧⟦1⟧⟦2⟧⟦3⟧",
                "After ⟦0⟧⟦1⟧ ⟦2⟧White⟦3⟧ & ⟦4⟧wins⟦5⟧.",
                "⟦0⟧⟦1⟧ ⟦2⟧ ⟦3⟧⟦4⟧ ⟦5⟧",
                "⟦0⟧ two",
                "One",
            ]
        );
        let text = render(&[
            None,
            Some("Com ⟦0⟧⟦1⟧ as ⟦2⟧brancas⟦3⟧ < ⟦4⟧ganham⟦5⟧."),
            None,
            Some("⟦0⟧ dois"),
            None,
        ]);
        assert_eq!(
            text,
            "<html lang='pt'><body><p>Com 14...Dxh7+ as <i>brancas</i> &lt; <b>ganham</b>.</p>\
             <p>1.e4 e5 2.Cf3 <br/></p><pre>Nf3</pre><div><p>One</p> dois</div></body></html>"
        );
    }

    #[test]
    fn deep_nesting_is_no_danger() {
        let text = "<div>".repeat(3000) + "Hello" + &"</div>".repeat(3000);
        let document = Document::new(&text, "en");
        assert_eq!(document.units.len(), 3000);
        let rendering =
            Rendering { source: "en", target: "pt", convert: true, set_language: false };
        assert_eq!(document.render(&[], rendering).unwrap(), text);
    }

    #[test]
    fn tags_have_to_nest_as_they_did() {
        let kinds = ["open", "open", "close", "close"];
        assert_eq!(markup_problem("⟦0⟧a ⟦1⟧b⟦2⟧ c⟦3⟧", &kinds), None);
        for order in ["⟦0⟧⟦1⟧⟦3⟧⟦2⟧", "⟦1⟧⟦0⟧⟦2⟧⟦3⟧", "⟦2⟧⟦0⟧⟦1⟧⟦3⟧", "⟦0⟧⟦1⟧⟦2⟧"]
        {
            assert!(markup_problem(order, &kinds).is_some(), "{order}");
        }
    }
}
