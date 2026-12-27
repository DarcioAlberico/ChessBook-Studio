//! What a browser makes of a chapter.

use std::borrow::Cow;
use std::cell::{Ref, RefCell};

use html5ever::tendril::{StrTendril, TendrilSink};
use html5ever::tree_builder::{ElementFlags, NodeOrText, QuirksMode, TreeBuilderOpts, TreeSink};
use html5ever::{Attribute, LocalName, Namespace, ParseOpts, QualName, ns, parse_document};

/// The space of markup.
pub const SPACE: &[char] = &[' ', '\n', '\r', '\t', '\u{B}', '\u{C}'];

/// What an instruction, which HTML does not have, is a comment with.
pub const INSTRUCTION: char = '\u{F8FF}';

/// The nodes, of which the first is the document.
pub struct Dom {
    nodes: Vec<Node>,
}

pub struct Node {
    pub data: Data,
    pub children: Vec<usize>,
    parent: Option<usize>,
}

pub enum Data {
    Document,
    Element(Element),
    Text(StrTendril),
    Comment(StrTendril),
}

pub struct Element {
    /// With its prefix, if it is written with one.
    pub name: String,
    /// The names of the attributes and what they say, without escapes.
    pub attributes: Vec<(String, String)>,
    /// Whether it is of a drawing or a formula.
    pub is_foreign: bool,
    qualified: QualName,
    /// Where what is in a `template` is.
    contents: Option<usize>,
}

impl Element {
    pub fn attribute(&self, name: &str) -> Option<&str> {
        self.attributes.iter().find(|(key, _)| key == name).map(|(_, value)| value.as_str())
    }
}

impl Dom {
    pub fn read(text: &str) -> Dom {
        let sink = Sink { nodes: RefCell::new(vec![Node::new(Data::Document)]) };
        let tree_builder = TreeBuilderOpts { scripting_enabled: false, ..Default::default() };
        let options = ParseOpts { tree_builder, ..Default::default() };
        let mut dom = parse_document(sink, options).one(text);
        for place in 0..dom.nodes.len() {
            if let Data::Element(Element { contents: Some(contents), .. }) = dom.nodes[place].data {
                dom.nodes[place].children = std::mem::take(&mut dom.nodes[contents].children);
            }
        }
        dom
    }

    pub fn node(&self, place: usize) -> &Node {
        &self.nodes[place]
    }

    /// The children of a node, in their order.
    pub fn children(&self, node: &Node) -> impl Iterator<Item = &Node> {
        node.children.iter().map(|place| &self.nodes[*place])
    }

    /// How many elements the innermost is in.
    pub fn depth(&self) -> usize {
        let mut deepest = 0;
        let mut left = vec![(0, 0)];
        while let Some((place, depth)) = left.pop() {
            deepest = deepest.max(depth);
            left.extend(self.nodes[place].children.iter().map(|child| (*child, depth + 1)));
        }
        deepest
    }
}

impl Node {
    fn new(data: Data) -> Node {
        Node { data, children: Vec::new(), parent: None }
    }

    /// The name of an element, and nothing for the rest.
    pub fn name(&self) -> &str {
        match &self.data {
            Data::Element(element) => &element.name,
            _ => "",
        }
    }
}

/// What the parser puts the nodes in.
struct Sink {
    nodes: RefCell<Vec<Node>>,
}

impl Sink {
    fn add(&self, data: Data) -> usize {
        let mut nodes = self.nodes.borrow_mut();
        nodes.push(Node::new(data));
        nodes.len() - 1
    }

    /// Puts something among the children of `parent`, before the one at `at`.
    fn insert(&self, parent: usize, at: usize, new: NodeOrText<usize>) {
        let new = match new {
            NodeOrText::AppendNode(node) => {
                self.take_out(node);
                node
            }
            NodeOrText::AppendText(text) => {
                let mut nodes = self.nodes.borrow_mut();
                let before = at.checked_sub(1).map(|before| nodes[parent].children[before]);
                if let Some(Data::Text(present)) = before.map(|before| &mut nodes[before].data) {
                    present.push_tendril(&text);
                    return;
                }
                drop(nodes);
                self.add(Data::Text(text))
            }
        };
        let mut nodes = self.nodes.borrow_mut();
        nodes[parent].children.insert(at, new);
        nodes[new].parent = Some(parent);
    }

    /// Takes a node from where it is. Gives its parent and its place there.
    fn take_out(&self, node: usize) {
        let mut nodes = self.nodes.borrow_mut();
        if let Some(parent) = nodes[node].parent.take() {
            nodes[parent].children.retain(|child| *child != node);
        }
    }
}

/// An attribute with the prefix it is written with.
fn plain(attribute: Attribute) -> (String, String) {
    let Attribute { name, value } = attribute;
    let name = match name.prefix.as_deref() {
        Some(prefix) if !prefix.is_empty() => format!("{prefix}:{}", name.local),
        _ => name.local.to_string(),
    };
    (name, value.to_string())
}

impl TreeSink for Sink {
    type Handle = usize;
    type Output = Dom;
    type ElemName<'a> = Name<'a>;

    fn finish(self) -> Dom {
        Dom { nodes: self.nodes.into_inner() }
    }

    fn parse_error(&self, _: Cow<'static, str>) {}

    fn get_document(&self) -> usize {
        0
    }

    fn elem_name<'a>(&'a self, target: &'a usize) -> Name<'a> {
        Name(Ref::map(self.nodes.borrow(), |nodes| match &nodes[*target].data {
            Data::Element(element) => &element.qualified,
            _ => unreachable!("only elements are asked for their names"),
        }))
    }

    fn create_element(
        &self,
        name: QualName,
        attributes: Vec<Attribute>,
        flags: ElementFlags,
    ) -> usize {
        let contents = flags.template.then(|| self.add(Data::Document));
        self.add(Data::Element(Element {
            // A quote in a name comes of one that is missing before it.
            name: name.local.replace(['"', '\''], "_"),
            attributes: attributes.into_iter().map(plain).collect(),
            is_foreign: name.ns != ns!(html),
            qualified: name,
            contents,
        }))
    }

    fn create_comment(&self, text: StrTendril) -> usize {
        self.add(Data::Comment(text))
    }

    fn create_pi(&self, target: StrTendril, data: StrTendril) -> usize {
        self.add(Data::Comment(format!("{INSTRUCTION}{target} {data}").into()))
    }

    fn append(&self, parent: &usize, child: NodeOrText<usize>) {
        let at = self.nodes.borrow()[*parent].children.len();
        self.insert(*parent, at, child);
    }

    fn append_based_on_parent_node(
        &self,
        element: &usize,
        previous: &usize,
        child: NodeOrText<usize>,
    ) {
        let has_parent = self.nodes.borrow()[*element].parent.is_some();
        if has_parent {
            self.append_before_sibling(element, child);
        } else {
            self.append(previous, child);
        }
    }

    fn append_doctype_to_document(&self, _: StrTendril, _: StrTendril, _: StrTendril) {}

    fn get_template_contents(&self, target: &usize) -> usize {
        match &self.nodes.borrow()[*target].data {
            Data::Element(Element { contents: Some(contents), .. }) => *contents,
            _ => *target,
        }
    }

    fn same_node(&self, one: &usize, other: &usize) -> bool {
        one == other
    }

    fn set_quirks_mode(&self, _: QuirksMode) {}

    fn append_before_sibling(&self, sibling: &usize, new: NodeOrText<usize>) {
        if let NodeOrText::AppendNode(node) = &new {
            self.take_out(*node);
        }
        let nodes = self.nodes.borrow();
        let Some(parent) = nodes[*sibling].parent else { return };
        let children = &nodes[parent].children;
        let at = children.iter().position(|child| child == sibling).unwrap_or(children.len());
        drop(nodes);
        self.insert(parent, at, new);
    }

    fn add_attrs_if_missing(&self, target: &usize, attributes: Vec<Attribute>) {
        if let Data::Element(element) = &mut self.nodes.borrow_mut()[*target].data {
            for (name, value) in attributes.into_iter().map(plain) {
                if element.attribute(&name).is_none() {
                    element.attributes.push((name, value));
                }
            }
        }
    }

    fn remove_from_parent(&self, target: &usize) {
        self.take_out(*target);
    }

    fn reparent_children(&self, node: &usize, new_parent: &usize) {
        let mut nodes = self.nodes.borrow_mut();
        let children = std::mem::take(&mut nodes[*node].children);
        for child in &children {
            nodes[*child].parent = Some(*new_parent);
        }
        nodes[*new_parent].children.extend(children);
    }
}

/// The name of an element, for as long as it is looked at.
#[derive(Debug)]
pub struct Name<'a>(Ref<'a, QualName>);

impl html5ever::interface::ElemName for Name<'_> {
    fn ns(&self) -> &Namespace {
        &self.0.ns
    }

    fn local_name(&self) -> &LocalName {
        &self.0.local
    }
}
