//! The tree of a page. This is "Tree construction" in the standard of HTML,
//! with the rules that Sigil added for XHTML; `modes.rs` has what each token
//! does in each part of a page.

use std::mem;

use crate::abi::{AttributeNamespace, Namespace, NodeType, Position, Quirks};
use crate::input::{ErrorKind, Errors, Input, REPLACEMENT};
use crate::lexer::{Attribute, Doctype, Kind, Lexer, Piece, StartTag, State, Token};
use crate::names::SVG_ATTRIBUTES;
use crate::tag::Tag;

/// How an element came to be in the tree.
pub mod flag {
    pub const BY_PARSER: u32 = 1;
    pub const IMPLICIT_END_TAG: u32 = 1 << 1;
    pub const IMPLIED: u32 = 1 << 3;
    pub const CONVERTED_FROM_END_TAG: u32 = 1 << 4;
    pub const RECONSTRUCTED: u32 = 1 << 7;
    pub const ADOPTION_CLONED: u32 = 1 << 8;
    pub const ADOPTION_MOVED: u32 = 1 << 9;
}

/// A node, by its number.
pub type Id = usize;

/// The page itself is always the first node.
pub const DOCUMENT: Id = 0;

pub struct Node {
    pub parent: Option<Id>,
    /// Which child of its parent it is.
    pub index: usize,
    pub flags: u32,
    pub children: Vec<Id>,
    pub data: Data,
}

pub enum Data {
    Document { doctype: Option<Doctype>, quirks: Quirks },
    Element(Element),
    Text(Text),
}

#[derive(Clone)]
pub struct Element {
    pub is_template: bool,
    pub tag: Tag,
    pub namespace: Namespace,
    pub original_tag: Piece,
    pub original_end_tag: Piece,
    pub start: Position,
    pub end: Position,
    pub attributes: Vec<Attribute>,
}

pub struct Text {
    pub kind: NodeType,
    pub text: Vec<u8>,
    pub original: Piece,
    pub start: Position,
}

/// Characters on their way to a node.
struct Pending {
    text: Vec<u8>,
    at: Option<usize>,
    start: Position,
    kind: NodeType,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Mode {
    Initial,
    BeforeHtml,
    BeforeHead,
    InHead,
    InHeadNoscript,
    AfterHead,
    InBody,
    Text,
    InTable,
    InTableText,
    InCaption,
    InColumnGroup,
    InTableBody,
    InRow,
    InCell,
    InSelect,
    InSelectInTable,
    InTemplate,
    AfterBody,
    InFrameset,
    AfterFrameset,
    AfterAfterBody,
    AfterAfterFrameset,
}

pub struct Settings {
    pub tab_stop: u32,
    /// Whether `<a/>` closes the element, as in XHTML.
    pub uses_xhtml_rules: bool,
    pub stops_on_first_error: bool,
    pub max_depth: usize,
    /// Without a limit when it is not there.
    pub max_errors: Option<usize>,
}

pub struct Parser<'a> {
    pub nodes: Vec<Node>,
    pub root: Option<Id>,
    pub is_too_deep: bool,
    pub settings: Settings,
    pub(crate) lexer: Lexer<'a>,
    pub(crate) token: Token,
    pub(crate) mode: Mode,
    /// Where to go back to after a text or the text of a table.
    pub(crate) original_mode: Mode,
    pub(crate) template_modes: Vec<Mode>,
    pub(crate) open: Vec<Id>,
    /// `<b>`, `<i>` and the like, which go on after the block they are in. The
    /// ones that are not there separate a cell from what is around it.
    pub(crate) formatting: Vec<Option<Id>>,
    pub(crate) head: Option<Id>,
    pub(crate) form: Option<Id>,
    /// The element whose content is read, when it is not a whole page.
    pub(crate) context: Option<Id>,
    pub(crate) reprocesses: bool,
    pub(crate) is_self_closing_acknowledged: bool,
    pub(crate) allows_frameset: bool,
    pub(crate) skips_line_feed: bool,
    /// What should not be inside a table goes before it.
    pub(crate) foster_parents: bool,
    pending: Pending,
    has_closed_body: bool,
    has_closed_html: bool,
}

/// The elements that are never closed.
fn is_void(tag: Tag) -> bool {
    matches!(
        tag,
        Tag::AREA
            | Tag::BASE
            | Tag::BASEFONT
            | Tag::BGSOUND
            | Tag::BR
            | Tag::COL
            | Tag::EMBED
            | Tag::FRAME
            | Tag::HR
            | Tag::IMG
            | Tag::INPUT
            | Tag::ISINDEX
            | Tag::KEYGEN
            | Tag::LINK
            | Tag::META
            | Tag::PARAM
            | Tag::SOURCE
            | Tag::SPACER
            | Tag::TRACK
            | Tag::WBR
    )
}

/// The elements where text of MathML may have HTML inside.
fn is_math_text(tag: Tag) -> bool {
    matches!(tag, Tag::MI | Tag::MO | Tag::MN | Tag::MS | Tag::MTEXT)
}

/// The elements in which a search for an open element ends.
fn limits_scope(namespace: Namespace, tag: Tag) -> bool {
    match namespace {
        Namespace::Html => matches!(
            tag,
            Tag::APPLET
                | Tag::CAPTION
                | Tag::HTML
                | Tag::TABLE
                | Tag::TD
                | Tag::TH
                | Tag::MARQUEE
                | Tag::OBJECT
                | Tag::TEMPLATE
        ),
        Namespace::MathMl => is_math_text(tag) || tag == Tag::ANNOTATION_XML,
        Namespace::Svg => matches!(tag, Tag::FOREIGNOBJECT | Tag::DESC | Tag::TITLE),
    }
}

/// The elements that the standard calls "special".
fn is_special(namespace: Namespace, tag: Tag) -> bool {
    match namespace {
        Namespace::Html => matches!(
            tag,
            Tag::ADDRESS
                | Tag::APPLET
                | Tag::AREA
                | Tag::ARTICLE
                | Tag::ASIDE
                | Tag::BASE
                | Tag::BASEFONT
                | Tag::BGSOUND
                | Tag::BLOCKQUOTE
                | Tag::BODY
                | Tag::BR
                | Tag::BUTTON
                | Tag::CAPTION
                | Tag::CENTER
                | Tag::COL
                | Tag::COLGROUP
                | Tag::DD
                | Tag::DETAILS
                | Tag::DIR
                | Tag::DIV
                | Tag::DL
                | Tag::DT
                | Tag::EMBED
                | Tag::FIELDSET
                | Tag::FIGCAPTION
                | Tag::FIGURE
                | Tag::FOOTER
                | Tag::FORM
                | Tag::FRAME
                | Tag::FRAMESET
                | Tag::H1
                | Tag::H2
                | Tag::H3
                | Tag::H4
                | Tag::H5
                | Tag::H6
                | Tag::HEAD
                | Tag::HEADER
                | Tag::HGROUP
                | Tag::HR
                | Tag::HTML
                | Tag::IFRAME
                | Tag::IMG
                | Tag::INPUT
                | Tag::LI
                | Tag::LINK
                | Tag::LISTING
                | Tag::MARQUEE
                | Tag::MENU
                | Tag::META
                | Tag::NAV
                | Tag::NOEMBED
                | Tag::NOFRAMES
                | Tag::NOSCRIPT
                | Tag::OBJECT
                | Tag::OL
                | Tag::P
                | Tag::PARAM
                | Tag::PLAINTEXT
                | Tag::PRE
                | Tag::SCRIPT
                | Tag::SEARCH
                | Tag::SECTION
                | Tag::SELECT
                | Tag::STYLE
                | Tag::SUMMARY
                | Tag::TABLE
                | Tag::TBODY
                | Tag::TD
                | Tag::TEMPLATE
                | Tag::TEXTAREA
                | Tag::TFOOT
                | Tag::TH
                | Tag::THEAD
                | Tag::TITLE
                | Tag::TR
                | Tag::UL
                | Tag::WBR
                | Tag::XMP
        ),
        Namespace::MathMl | Namespace::Svg => limits_scope(namespace, tag),
    }
}

/// The attribute with this name, in whatever case.
fn attribute<'a>(attributes: &'a [Attribute], name: &[u8]) -> Option<&'a Attribute> {
    attributes.iter().find(|attribute| attribute.name.eq_ignore_ascii_case(name))
}

pub fn has_attribute(attributes: &[Attribute], name: &str) -> bool {
    attribute(attributes, name.as_bytes()).is_some()
}

pub fn attribute_is(attributes: &[Attribute], name: &str, value: &str) -> bool {
    attribute(attributes, name.as_bytes())
        .is_some_and(|attribute| attribute.value.eq_ignore_ascii_case(value.as_bytes()))
}

fn have_same_attributes(one: &[Attribute], other: &[Attribute]) -> bool {
    one.len() == other.len()
        && one.iter().all(|mine| {
            attribute(other, &mine.name).is_some_and(|theirs| theirs.value == mine.value)
        })
}

/// The name of the element in the text of a tag.
pub fn name_in_tag(text: &[u8]) -> &[u8] {
    if text.get(1) == Some(&b'/') {
        return text.get(2..text.len() - 1).unwrap_or_default();
    }
    let name = text.get(1..text.len().saturating_sub(1)).unwrap_or_default();
    let ends_name = |byte: &u8| matches!(byte, b'\t' | b'\n' | b'\x0c' | b' ' | b'/');
    &name[..name.iter().position(ends_name).unwrap_or(name.len())]
}

impl<'a> Parser<'a> {
    pub fn new(bytes: &'a [u8], settings: Settings) -> Self {
        let position = Position::default();
        let document = Node {
            parent: None,
            index: usize::MAX,
            flags: flag::BY_PARSER,
            children: Vec::new(),
            data: Data::Document { doctype: None, quirks: Quirks::None },
        };
        Parser {
            nodes: vec![document],
            root: None,
            is_too_deep: false,
            lexer: Lexer::new(Input::new(bytes, settings.tab_stop, settings.max_errors)),
            settings,
            token: Token {
                kind: Kind::Eof,
                position,
                original: Piece::default(),
                is_injected: false,
            },
            mode: Mode::Initial,
            original_mode: Mode::Initial,
            template_modes: Vec::new(),
            open: Vec::new(),
            formatting: Vec::new(),
            head: None,
            form: None,
            context: None,
            reprocesses: false,
            is_self_closing_acknowledged: true,
            allows_frameset: true,
            skips_line_feed: false,
            foster_parents: false,
            pending: Pending {
                text: Vec::new(),
                at: None,
                start: position,
                kind: NodeType::Whitespace,
            },
            has_closed_body: false,
            has_closed_html: false,
        }
    }

    pub fn errors(&self) -> &Errors {
        &self.lexer.input.errors
    }

    /// Prepares to read what goes inside an element, and not a whole page.
    pub fn set_context(&mut self, tag: Tag, namespace: Namespace) {
        let context = self.make_element(tag);
        self.element_mut(context).namespace = namespace;
        self.context = Some(context);
        if namespace == Namespace::Html {
            self.lexer.set_state(match tag {
                Tag::TITLE | Tag::TEXTAREA => State::RcData,
                Tag::STYLE | Tag::XMP | Tag::IFRAME | Tag::NOEMBED | Tag::NOFRAMES => {
                    State::RawText
                }
                Tag::SCRIPT => State::Script,
                Tag::PLAINTEXT => State::PlainText,
                _ => State::Data,
            });
        }
        self.root = Some(self.insert_implied(Tag::HTML, flag::IMPLIED));
        if tag == Tag::TEMPLATE {
            self.template_modes.push(Mode::InTemplate);
        }
        self.reset_mode();
    }

    /// Reads all of the page.
    pub fn run(&mut self) {
        let mut has_failed = false;
        // The end tag that XHTML implies in `<a/>`. It may wait for a token that
        // is handled more than once.
        let mut implied_end: Option<(Tag, Position, Piece)> = None;
        loop {
            if !mem::take(&mut self.reprocesses) {
                self.lexer.is_in_foreign =
                    self.current().is_some_and(|id| self.element(id).namespace != Namespace::Html);
                let (token, is_correct) = self.lexer.next_token();
                self.token = token;
                has_failed |= !is_correct;
            }
            let self_closing = match &self.token.kind {
                Kind::Start(start) if start.is_self_closing => Some(start.tag),
                _ => None,
            };
            self.is_self_closing_acknowledged = self_closing.is_none();
            if let Some(tag) = self_closing.filter(|&tag| !is_void(tag))
                && self.settings.uses_xhtml_rules
            {
                implied_end = Some((tag, self.token.position, self.token.original));
            }

            has_failed |= !self.handle_token();

            let mut written = None;
            if !self.is_self_closing_acknowledged
                && let Some((tag, position, original)) = implied_end
            {
                self.is_self_closing_acknowledged = true;
                if !self.reprocesses {
                    let end = Token { kind: Kind::End(tag), position, original, is_injected: true };
                    written = Some(mem::replace(&mut self.token, end));
                    has_failed |= !self.handle_token();
                    implied_end = None;
                }
            }
            if !self.is_self_closing_acknowledged {
                self.error_of(ErrorKind::UnacknowledgedSelfClosingTag);
            }
            self.is_too_deep = self.open.len() > self.settings.max_depth;
            if self.is_too_deep || (self.settings.stops_on_first_error && has_failed) {
                break;
            }
            if let Some(token) = written {
                self.token = token;
            }
            if matches!(self.token.kind, Kind::Eof) && !self.reprocesses {
                break;
            }
        }
        self.finish();
    }

    fn finish(&mut self) {
        self.flush_text();
        while let Some(id) = self.pop() {
            if !self.is_closed_page(id) {
                self.nodes[id].flags |= flag::IMPLICIT_END_TAG;
            }
        }
    }

    fn handle_token(&mut self) -> bool {
        if mem::take(&mut self.skips_line_feed) && matches!(self.token.kind, Kind::Space('\n')) {
            return true;
        }
        match self.token.kind {
            Kind::End(Tag::BODY) => self.has_closed_body = true,
            Kind::End(Tag::HTML) => self.has_closed_html = true,
            _ => {}
        }
        // In a fragment, what is around it says how the content is read.
        let current = match self.context {
            Some(context) if self.open.len() == 1 => Some(context),
            _ => self.current(),
        };
        let is_html = match (current, &self.token.kind) {
            (None, _) | (_, Kind::Eof) => true,
            (Some(id), kind) => {
                let element = self.element(id);
                let is_character = matches!(kind, Kind::Character(_) | Kind::Space(_) | Kind::Null);
                let start = if let Kind::Start(start) = kind { Some(start.tag) } else { None };
                match element.namespace {
                    Namespace::Html => true,
                    Namespace::MathMl if is_math_text(element.tag) => {
                        is_character
                            || start
                                .is_some_and(|tag| !matches!(tag, Tag::MGLYPH | Tag::MALIGNMARK))
                    }
                    Namespace::MathMl if element.tag == Tag::ANNOTATION_XML => {
                        start == Some(Tag::SVG)
                            || (self.takes_html(id) && (is_character || start.is_some()))
                    }
                    _ => self.takes_html(id) && (is_character || start.is_some()),
                }
            }
        };
        if is_html { self.handle_html() } else { self.in_foreign(current) }
    }

    // Nodes.

    pub(crate) fn element(&self, id: Id) -> &Element {
        match &self.nodes[id].data {
            Data::Element(element) => element,
            _ => unreachable!("only elements are ever open"),
        }
    }

    pub(crate) fn element_mut(&mut self, id: Id) -> &mut Element {
        match &mut self.nodes[id].data {
            Data::Element(element) => element,
            _ => unreachable!("only elements are ever open"),
        }
    }

    /// The name of an element of HTML.
    pub(crate) fn html_tag(&self, id: Id) -> Option<Tag> {
        let element = self.element(id);
        (element.namespace == Namespace::Html).then_some(element.tag)
    }

    pub(crate) fn current(&self) -> Option<Id> {
        self.open.last().copied()
    }

    /// The name of the current element, when it is one of HTML.
    pub(crate) fn here(&self) -> Option<Tag> {
        self.current().and_then(|id| self.html_tag(id))
    }

    pub(crate) fn is_special(&self, id: Id) -> bool {
        let element = self.element(id);
        is_special(element.namespace, element.tag)
    }

    /// Whether HTML can be inside this element of SVG or MathML.
    fn takes_html(&self, id: Id) -> bool {
        let element = self.element(id);
        match element.namespace {
            Namespace::Html => false,
            Namespace::Svg => limits_scope(Namespace::Svg, element.tag),
            Namespace::MathMl => {
                element.tag == Tag::ANNOTATION_XML
                    && (attribute_is(&element.attributes, "encoding", "text/html")
                        || attribute_is(&element.attributes, "encoding", "application/xhtml+xml"))
            }
        }
    }

    /// Whether an element ends the content that is not HTML.
    pub(crate) fn is_html_or_takes_it(&self, id: Id) -> bool {
        let element = self.element(id);
        element.namespace == Namespace::Html
            || (element.namespace == Namespace::MathMl && is_math_text(element.tag))
            || self.takes_html(id)
    }

    fn add_node(&mut self, flags: u32, data: Data) -> Id {
        self.nodes.push(Node {
            parent: None,
            index: usize::MAX,
            flags,
            children: Vec::new(),
            data,
        });
        self.nodes.len() - 1
    }

    fn make_element(&mut self, tag: Tag) -> Id {
        let element = Element {
            is_template: false,
            tag,
            namespace: Namespace::Html,
            original_tag: Piece::default(),
            original_end_tag: Piece::default(),
            start: self.token.position,
            end: Position::default(),
            attributes: Vec::new(),
        };
        self.add_node(0, Data::Element(element))
    }

    /// The same element again, without what it has inside.
    fn clone_element(&mut self, id: Id, reason: u32) -> Id {
        let element = self.element(id).clone();
        let flags = self.nodes[id].flags & !flag::IMPLICIT_END_TAG | reason | flag::BY_PARSER;
        self.add_node(flags, Data::Element(element))
    }

    /// Where a new node goes: the parent and which child it will be, or the
    /// last one.
    fn place(&self, parent: Option<Id>) -> (Id, Option<usize>) {
        let parent = parent.or(self.root.and_then(|_| self.current())).unwrap_or(DOCUMENT);
        let is_in_table = parent != DOCUMENT
            && matches!(
                self.html_tag(parent),
                Some(Tag::TABLE | Tag::TBODY | Tag::TFOOT | Tag::THEAD | Tag::TR)
            );
        if !self.foster_parents || !is_in_table {
            return (parent, None);
        }
        let last = |tag| self.open.iter().rposition(|&id| self.html_tag(id) == Some(tag));
        let (template, table) = (last(Tag::TEMPLATE), last(Tag::TABLE));
        match (template, table) {
            (Some(template), _) if table.is_none_or(|table| template > table) => {
                (self.open[template], None)
            }
            (_, Some(table)) => {
                let node = &self.nodes[self.open[table]];
                match node.parent {
                    Some(parent) => (parent, Some(node.index)),
                    None => (self.open[table - 1], None),
                }
            }
            _ => (self.open[0], None),
        }
    }

    fn append(&mut self, parent: Id, id: Id) {
        self.insert(id, (parent, None));
    }

    fn insert(&mut self, id: Id, (parent, index): (Id, Option<usize>)) {
        let first = index.unwrap_or(self.nodes[parent].children.len());
        self.nodes[parent].children.insert(first, id);
        self.nodes[id].parent = Some(parent);
        self.renumber(parent, first);
    }

    fn renumber(&mut self, parent: Id, first: usize) {
        for index in first..self.nodes[parent].children.len() {
            let child = self.nodes[parent].children[index];
            self.nodes[child].index = index;
        }
    }

    pub(crate) fn remove_from_parent(&mut self, id: Id) {
        let Some(parent) = self.nodes[id].parent.take() else {
            return;
        };
        let index = mem::replace(&mut self.nodes[id].index, usize::MAX);
        self.nodes[parent].children.remove(index);
        self.renumber(parent, index);
    }

    // Text.

    /// Makes a node of the characters that were waiting.
    pub(crate) fn flush_text(&mut self) {
        if self.pending.text.is_empty() {
            return;
        }
        let text = mem::take(&mut self.pending.text);
        let kind = mem::replace(&mut self.pending.kind, NodeType::Whitespace);
        let place = self.place(None);
        if place.0 == DOCUMENT {
            return;
        }
        let at = self.pending.at;
        let end = self.token.original.at;
        let length = end.zip(at).map_or(0, |(end, at)| end.saturating_sub(at));
        let start = self.pending.start;
        let text = Text { kind, text, original: Piece { at, length }, start };
        let id = self.add_node(0, Data::Text(text));
        self.insert(id, place);
    }

    /// Puts the character of the token in the text.
    pub(crate) fn insert_character(&mut self) {
        let (character, kind) = match self.token.kind {
            Kind::Space(character) => (character, None),
            Kind::Character(character) => (character, Some(NodeType::Text)),
            Kind::CData(character) => (character, Some(NodeType::CData)),
            _ => (REPLACEMENT, None),
        };
        if self.pending.text.is_empty() {
            self.pending.at = self.token.original.at;
            self.pending.start = self.token.position;
        }
        self.pending.text.extend_from_slice(character.encode_utf8(&mut [0; 4]).as_bytes());
        if let Some(kind) = kind {
            self.pending.kind = kind;
        }
    }

    pub(crate) fn has_visible_text(&self) -> bool {
        self.pending.text.iter().any(|byte| !matches!(byte, b' ' | b'\x0c' | b'\r' | b'\n' | b'\t'))
    }

    pub(crate) fn insert_comment(&mut self, parent: Option<Id>) -> bool {
        self.flush_text();
        if let Kind::Comment(text) = &mut self.token.kind {
            let text = Text {
                kind: NodeType::Comment,
                text: mem::take(text),
                original: self.token.original,
                start: self.token.position,
            };
            let id = self.add_node(0, Data::Text(text));
            let parent = parent.or(self.current()).unwrap_or(DOCUMENT);
            self.append(parent, id);
        }
        true
    }

    // Elements.

    fn insert_element(&mut self, id: Id) {
        self.flush_text();
        let place = self.place(None);
        self.insert(id, place);
        self.open.push(id);
    }

    /// Makes an element of the tag in the token and goes into it.
    pub(crate) fn insert_foreign(&mut self, namespace: Namespace) -> Id {
        let (tag, attributes) = match &mut self.token.kind {
            Kind::Start(start) => (start.tag, mem::take(&mut start.attributes)),
            _ => (Tag::UNKNOWN, Vec::new()),
        };
        let id = self.make_element(tag);
        let original_tag = self.token.original;
        let element = self.element_mut(id);
        element.is_template = namespace == Namespace::Html && tag == Tag::TEMPLATE;
        element.namespace = namespace;
        element.original_tag = original_tag;
        element.attributes = attributes;
        self.insert_element(id);
        id
    }

    pub(crate) fn insert_from_token(&mut self) -> Id {
        self.insert_foreign(Namespace::Html)
    }

    /// Makes an element that is not in the page and goes into it.
    pub(crate) fn insert_implied(&mut self, tag: Tag, reason: u32) -> Id {
        let id = self.make_element(tag);
        self.nodes[id].flags |= flag::BY_PARSER | reason;
        self.insert_element(id);
        id
    }

    /// Makes an element of the token that has nothing inside.
    pub(crate) fn insert_void(&mut self) {
        self.insert_from_token();
        self.pop();
    }

    /// Makes an element of the token in which there is only text.
    pub(crate) fn insert_with_text(&mut self, state: State) -> bool {
        self.insert_from_token();
        self.lexer.set_state(state);
        self.original_mode = self.mode;
        self.mode = Mode::Text;
        true
    }

    /// Whether it is the body or the page, and its end tag was already there.
    fn is_closed_page(&self, id: Id) -> bool {
        match self.html_tag(id) {
            Some(Tag::BODY) => self.has_closed_body,
            Some(Tag::HTML) => self.has_closed_html,
            _ => false,
        }
    }

    /// Says that the element ends in the token.
    pub(crate) fn record_end(&mut self, id: Id) {
        let (position, original) = (self.token.position, self.token.original);
        let is_end_tag = matches!(self.token.kind, Kind::End(_));
        let element = self.element_mut(id);
        element.end = position;
        element.original_end_tag = if is_end_tag { original } else { Piece::default() };
    }

    /// Leaves the current element.
    pub(crate) fn pop(&mut self) -> Option<Id> {
        self.flush_text();
        let id = self.open.pop()?;
        if !self.is_closed_page(id) {
            let is_its_end =
                matches!(self.token.kind, Kind::End(tag) if self.html_tag(id) == Some(tag));
            if !is_its_end {
                self.nodes[id].flags |= flag::IMPLICIT_END_TAG;
            }
            self.record_end(id);
        }
        Some(id)
    }

    /// Leaves elements until this one of HTML was left.
    pub(crate) fn pop_through(&mut self, is_it: impl Fn(Tag) -> bool) {
        while let Some(id) = self.pop() {
            if self.html_tag(id).is_some_and(&is_it) {
                break;
            }
        }
    }

    /// Leaves elements until the current one is this one of HTML.
    pub(crate) fn pop_until(&mut self, is_it: impl Fn(Tag) -> bool) {
        while !self.here().is_some_and(&is_it) && self.pop().is_some() {}
    }

    // Scopes.

    fn search_open(
        &self,
        is_it: impl Fn(Tag) -> bool,
        ends: impl Fn(Namespace, Tag) -> bool,
    ) -> bool {
        for &id in self.open.iter().rev() {
            let element = self.element(id);
            if element.namespace == Namespace::Html && is_it(element.tag) {
                return true;
            }
            if ends(element.namespace, element.tag) {
                return false;
            }
        }
        false
    }

    pub(crate) fn has_open(&self, tag: Tag) -> bool {
        self.search_open(
            |open| open == tag,
            |namespace, tag| (namespace, tag) == (Namespace::Html, Tag::HTML),
        )
    }

    pub(crate) fn is_in_scope(&self, tag: Tag) -> bool {
        self.search_open(|open| open == tag, limits_scope)
    }

    pub(crate) fn has_heading_in_scope(&self) -> bool {
        self.search_open(is_heading, limits_scope)
    }

    pub(crate) fn is_in_list_scope(&self, tag: Tag) -> bool {
        self.search_open(
            |open| open == tag,
            |namespace, tag| {
                limits_scope(namespace, tag)
                    || (namespace == Namespace::Html && matches!(tag, Tag::OL | Tag::UL))
            },
        )
    }

    pub(crate) fn is_in_button_scope(&self, tag: Tag) -> bool {
        self.search_open(
            |open| open == tag,
            |namespace, tag| {
                limits_scope(namespace, tag) || (namespace, tag) == (Namespace::Html, Tag::BUTTON)
            },
        )
    }

    pub(crate) fn is_in_table_scope(&self, tag: Tag) -> bool {
        self.search_open(
            |open| open == tag,
            |namespace, tag| {
                namespace == Namespace::Html
                    && matches!(tag, Tag::HTML | Tag::TABLE | Tag::TEMPLATE)
            },
        )
    }

    pub(crate) fn is_in_select_scope(&self) -> bool {
        self.search_open(
            |open| open == Tag::SELECT,
            |namespace, tag| {
                !(namespace == Namespace::Html && matches!(tag, Tag::OPTGROUP | Tag::OPTION))
            },
        )
    }

    pub(crate) fn is_node_in_scope(&self, wanted: Id) -> bool {
        for &id in self.open.iter().rev() {
            if id == wanted {
                return true;
            }
            let element = self.element(id);
            if limits_scope(element.namespace, element.tag) {
                return false;
            }
        }
        false
    }

    // Ends that are not written.

    /// Closes the elements whose end tag may be left out, but not this one.
    pub(crate) fn close_implied(&mut self, but: Tag) {
        while let Some(tag) = self.here()
            && tag != but
            && matches!(
                tag,
                Tag::DD
                    | Tag::DT
                    | Tag::LI
                    | Tag::OPTION
                    | Tag::OPTGROUP
                    | Tag::P
                    | Tag::RP
                    | Tag::RB
                    | Tag::RT
                    | Tag::RTC
            )
        {
            self.pop();
        }
    }

    pub(crate) fn close_implied_thoroughly(&mut self) {
        while let Some(
            Tag::CAPTION
            | Tag::COLGROUP
            | Tag::DD
            | Tag::DT
            | Tag::LI
            | Tag::OPTION
            | Tag::OPTGROUP
            | Tag::P
            | Tag::RP
            | Tag::RT
            | Tag::RTC
            | Tag::TBODY
            | Tag::TD
            | Tag::TFOOT
            | Tag::TH
            | Tag::HEAD
            | Tag::TR,
        ) = self.here()
        {
            self.pop();
        }
    }

    /// Closes everything until this element, which is open. Nothing else than
    /// what may be left out should be there.
    pub(crate) fn close(&mut self, tag: Tag) -> bool {
        self.close_implied(tag);
        let is_correct = self.here() == Some(tag);
        if !is_correct {
            self.error();
            self.pop_until(|open| open == tag);
        }
        self.pop();
        is_correct
    }

    /// Closes the paragraph that a block ends.
    pub(crate) fn close_paragraph(&mut self) -> bool {
        !self.is_in_button_scope(Tag::P) || self.close(Tag::P)
    }

    /// Closes the item that another one ends.
    pub(crate) fn close_item(&mut self, is_item: impl Fn(Tag) -> bool) {
        self.allows_frameset = false;
        for index in (0..self.open.len()).rev() {
            let id = self.open[index];
            let tag = self.html_tag(id);
            if let Some(tag) = tag.filter(|&tag| is_item(tag)) {
                self.close(tag);
                return;
            }
            if self.is_special(id) && !matches!(tag, Some(Tag::ADDRESS | Tag::DIV | Tag::P)) {
                return;
            }
        }
    }

    // Formatting elements.

    /// Where the last one of these is, until what is around a cell.
    pub(crate) fn last_formatting(&self, tag: Tag) -> Option<usize> {
        for (index, &entry) in self.formatting.iter().enumerate().rev() {
            if self.html_tag(entry?) == Some(tag) {
                return Some(index);
            }
        }
        None
    }

    pub(crate) fn add_formatting(&mut self, id: Id) {
        // There are never more than three that are the same.
        let element = self.element(id);
        let mut count = 0;
        let mut earliest = 0;
        for (index, &entry) in self.formatting.iter().enumerate().rev() {
            let Some(other) = entry.map(|other| self.element(other)) else {
                break;
            };
            if (other.namespace, other.tag) == (element.namespace, element.tag)
                && have_same_attributes(&other.attributes, &element.attributes)
            {
                count += 1;
                earliest = index;
            }
        }
        if count >= 3 {
            self.formatting.remove(earliest);
        }
        self.formatting.push(Some(id));
    }

    /// Forgets the ones of the cell, or of what is like a cell.
    pub(crate) fn clear_formatting(&mut self) {
        while let Some(Some(_)) = self.formatting.pop() {}
    }

    fn remove_formatting(&mut self, id: Id) {
        if let Some(index) = self.formatting.iter().position(|&entry| entry == Some(id)) {
            self.formatting.remove(index);
        }
    }

    pub(crate) fn remove_open(&mut self, id: Id) {
        if let Some(index) = self.open.iter().position(|&open| open == id) {
            self.open.remove(index);
        }
    }

    /// Opens again the ones that were closed with the block they were in.
    pub(crate) fn reconstruct_formatting(&mut self) {
        let is_done = |entry: &Option<Id>| entry.is_none_or(|id| self.open.contains(&id));
        let first = self.formatting.iter().rposition(is_done).map_or(0, |index| index + 1);
        for index in first..self.formatting.len() {
            if let Some(id) = self.formatting[index] {
                let clone = self.clone_element(id, flag::RECONSTRUCTED);
                let place = self.place(None);
                self.insert(clone, place);
                self.open.push(clone);
                self.formatting[index] = Some(clone);
            }
        }
    }

    /// Closes a formatting element whose content is crossed with a block. This
    /// is the "adoption agency algorithm", and the numbers are its steps.
    pub(crate) fn adopt(&mut self, subject: Tag) -> bool {
        // 1
        if let Some(id) = self.current()
            && self.html_tag(id) == Some(subject)
            && !self.formatting.contains(&Some(id))
        {
            self.pop();
            return false;
        }
        for _ in 0..8 {
            // 5
            let Some(formatting) =
                self.last_formatting(subject).and_then(|index| self.formatting[index])
            else {
                return false;
            };
            // 6
            let Some(formatting_index) = self.open.iter().position(|&id| id == formatting) else {
                self.error();
                self.remove_formatting(formatting);
                return false;
            };
            // 7
            if !self.is_in_scope(subject) {
                self.error();
                return false;
            }
            // 8
            if self.current() != Some(formatting) {
                self.error();
            }
            // 9 and 10
            let above = &self.open[formatting_index..];
            let Some(furthest_block) = above.iter().copied().find(|&id| self.is_special(id)) else {
                while self.current().is_some_and(|id| id != formatting) {
                    self.pop();
                }
                self.pop();
                self.remove_formatting(formatting);
                return false;
            };
            self.adopt_block(formatting, formatting_index, furthest_block);
        }
        true
    }

    fn formatting_index(&self, id: Id) -> Option<usize> {
        self.formatting.iter().position(|&entry| entry == Some(id))
    }

    fn adopt_block(&mut self, formatting: Id, formatting_index: usize, furthest_block: Id) {
        // 11
        let ancestor = self.open[formatting_index - 1];
        // 12
        let mut bookmark = self.formatting_index(formatting).map_or(0, |index| index + 1);
        // 13
        let mut last = furthest_block;
        let mut node = furthest_block;
        let mut index = self.open.len();
        let mut count = 0;
        loop {
            count += 1;
            // An element that was removed left its place to the one above it.
            index = self.open.iter().position(|&id| id == node).unwrap_or(index) - 1;
            node = self.open[index];
            if node == formatting {
                break;
            }
            let Some(place) = self.formatting_index(node) else {
                self.open.remove(index);
                continue;
            };
            if count > 3 {
                self.formatting.remove(place);
                if place < bookmark {
                    bookmark -= 1;
                }
                continue;
            }
            node = self.clone_element(node, flag::ADOPTION_CLONED);
            self.formatting[place] = Some(node);
            self.open[index] = node;
            if last == furthest_block {
                bookmark = place + 1;
            }
            self.nodes[last].flags |= flag::ADOPTION_MOVED;
            self.remove_from_parent(last);
            self.append(node, last);
            last = node;
        }
        // 14
        self.remove_from_parent(last);
        self.nodes[last].flags |= flag::ADOPTION_MOVED;
        let place = self.place(Some(ancestor));
        self.insert(last, place);
        // 15
        let clone = self.clone_element(formatting, flag::ADOPTION_CLONED);
        self.nodes[formatting].flags |= flag::IMPLICIT_END_TAG;
        // 16
        let children = mem::take(&mut self.nodes[furthest_block].children);
        for &child in &children {
            self.nodes[child].parent = Some(clone);
        }
        self.nodes[clone].children = children;
        // 17
        self.append(furthest_block, clone);
        // 18
        if let Some(index) = self.formatting_index(formatting) {
            if index < bookmark {
                bookmark -= 1;
            }
            self.formatting.remove(index);
        }
        self.formatting.insert(bookmark, Some(clone));
        // 19
        self.remove_open(formatting);
        let after =
            self.open.iter().position(|&id| id == furthest_block).map_or(0, |index| index + 1);
        self.open.insert(after, clone);
    }

    // Modes.

    /// Finds the mode by what is open, after something was closed.
    pub(crate) fn reset_mode(&mut self) {
        for index in (0..self.open.len()).rev() {
            let is_last = index == 0;
            let id = self.context.filter(|_| is_last).unwrap_or(self.open[index]);
            let mode = match self.html_tag(id) {
                Some(Tag::SELECT) => {
                    let mut mode = Mode::InSelect;
                    for &ancestor in self.open[1..index.max(1)].iter().rev() {
                        match self.html_tag(ancestor) {
                            Some(Tag::TEMPLATE) => break,
                            Some(Tag::TABLE) => {
                                mode = Mode::InSelectInTable;
                                break;
                            }
                            _ => {}
                        }
                    }
                    Some(mode)
                }
                Some(Tag::TD | Tag::TH) if !is_last => Some(Mode::InCell),
                Some(Tag::TR) => Some(Mode::InRow),
                Some(Tag::TBODY | Tag::THEAD | Tag::TFOOT) => Some(Mode::InTableBody),
                Some(Tag::CAPTION) => Some(Mode::InCaption),
                Some(Tag::COLGROUP) => Some(Mode::InColumnGroup),
                Some(Tag::TABLE) => Some(Mode::InTable),
                Some(Tag::TEMPLATE) => self.template_modes.last().copied(),
                Some(Tag::HEAD) if !is_last => Some(Mode::InHead),
                Some(Tag::BODY) => Some(Mode::InBody),
                Some(Tag::FRAMESET) => Some(Mode::InFrameset),
                Some(Tag::HTML) if self.head.is_some() => Some(Mode::AfterHead),
                Some(Tag::HTML) => Some(Mode::BeforeHead),
                _ if is_last => Some(Mode::InBody),
                _ => None,
            };
            if let Some(mode) = mode {
                self.mode = mode;
                return;
            }
        }
    }

    // Tokens.

    fn error_of(&mut self, kind: ErrorKind) {
        self.lexer.input.errors.add(kind, self.token.position, self.token.original.at);
    }

    pub(crate) fn error(&mut self) {
        self.error_of(ErrorKind::Parser);
    }

    /// The token should not be there, and nothing is made of it.
    pub(crate) fn refuse(&mut self) -> bool {
        self.error();
        self.ignore();
        false
    }

    pub(crate) fn ignore(&mut self) {
        if let Kind::Start(start) = &mut self.token.kind {
            start.attributes.clear();
        }
    }

    /// Handles the token again, in this mode.
    pub(crate) fn reprocess_in(&mut self, mode: Mode) {
        self.mode = mode;
        self.reprocesses = true;
    }

    pub(crate) fn start_tag(&mut self) -> Option<&mut StartTag> {
        match &mut self.token.kind {
            Kind::Start(start) => Some(start),
            _ => None,
        }
    }

    /// Whether the token is a tag that closes itself, where XHTML allows it.
    pub(crate) fn closes_itself(&mut self) -> bool {
        self.settings.uses_xhtml_rules
            && self.start_tag().is_some_and(|start| start.is_self_closing)
    }

    /// Gives to an element the attributes of the token that it does not have.
    pub(crate) fn merge_attributes(&mut self, id: Id) {
        let attributes = self.start_tag().map(|start| mem::take(&mut start.attributes));
        let element = self.element_mut(id);
        for new in attributes.into_iter().flatten() {
            if attribute(&element.attributes, &new.name).is_none() {
                element.attributes.push(new);
            }
        }
    }

    /// Writes the names of the attributes as SVG and MathML do.
    pub(crate) fn adjust_attributes(&mut self, namespace: Namespace) {
        let Some(start) = self.start_tag() else {
            return;
        };
        if namespace == Namespace::MathMl {
            let mut attributes = start.attributes.iter_mut();
            if let Some(attribute) =
                attributes.find(|attribute| attribute.name.eq_ignore_ascii_case(b"definitionurl"))
            {
                attribute.name = b"definitionURL".to_vec();
            }
        }
        for attribute in &mut start.attributes {
            if namespace == Namespace::Svg
                && let Some(name) = SVG_ATTRIBUTES
                    .iter()
                    .find(|name| name.as_bytes().eq_ignore_ascii_case(&attribute.name))
            {
                attribute.name = name.as_bytes().to_vec();
            }
            let (namespace, name) = match attribute.name.as_slice() {
                b"xmlns" => (AttributeNamespace::XmlNs, "xmlns"),
                b"xmlns:xlink" => (AttributeNamespace::XmlNs, "xlink"),
                b"xlink:actuate" => (AttributeNamespace::XLink, "actuate"),
                b"xlink:arcrole" => (AttributeNamespace::XLink, "arcrole"),
                b"xlink:href" => (AttributeNamespace::XLink, "href"),
                b"xlink:role" => (AttributeNamespace::XLink, "role"),
                b"xlink:show" => (AttributeNamespace::XLink, "show"),
                b"xlink:title" => (AttributeNamespace::XLink, "title"),
                b"xlink:type" => (AttributeNamespace::XLink, "type"),
                b"xml:lang" => (AttributeNamespace::Xml, "lang"),
                b"xml:space" => (AttributeNamespace::Xml, "space"),
                _ => continue,
            };
            attribute.namespace = namespace;
            attribute.name = name.as_bytes().to_vec();
        }
    }

    /// The bytes of a piece of the page.
    pub(crate) fn text_of(&self, piece: Piece) -> &'a [u8] {
        let bytes = self.lexer.input.bytes;
        piece.at.and_then(|at| bytes.get(at..at + piece.length)).unwrap_or_default()
    }

    pub(crate) fn set_quirks(&mut self, new: Quirks) {
        if let Data::Document { quirks, .. } = &mut self.nodes[DOCUMENT].data {
            *quirks = new;
        }
    }

    pub(crate) fn has_quirks(&self) -> bool {
        matches!(self.nodes[DOCUMENT].data, Data::Document { quirks: Quirks::Full, .. })
    }
}

pub fn is_heading(tag: Tag) -> bool {
    matches!(tag, Tag::H1 | Tag::H2 | Tag::H3 | Tag::H4 | Tag::H5 | Tag::H6)
}
