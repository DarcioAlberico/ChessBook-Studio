//! The tree as the launcher reads it. All of it is in a few blocks of memory
//! that belong together, so that it goes away at once.

use std::ffi::{c_char, c_void};
use std::ptr;

use crate::abi::{
    CAttribute, CContents, CDocument, CElement, CError, CNode, COutput, CPiece, CText, CVector,
    NodeType, Quirks, Status,
};
use crate::lexer::Piece;
use crate::parser::{DOCUMENT, Data, Element, Id, Node, Parser};

/// Things that never move, so that others can point to them.
struct Store<T>(Vec<T>);

impl<T> Store<T> {
    fn new(count: usize) -> Self {
        Store(Vec::with_capacity(count))
    }

    fn add(&mut self, item: T) -> *mut T {
        assert!(self.0.len() < self.0.capacity(), "there is room for everything");
        self.0.push(item);
        let last = self.0.len() - 1;
        // SAFETY: that is where the item was put.
        unsafe { self.0.as_mut_ptr().add(last) }
    }

    /// Where an item is, or will be.
    fn at(&mut self, index: usize) -> *mut T {
        assert!(index < self.0.capacity(), "there is room for everything");
        // SAFETY: it is inside the memory of the store.
        unsafe { self.0.as_mut_ptr().add(index) }
    }
}

/// The output, and everything that it points to.
#[repr(C)]
pub struct Owned {
    /// It comes first: a pointer to it is one to all of this.
    output: COutput,
    nodes: Store<CNode>,
    attributes: Store<CAttribute>,
    errors: Store<CError>,
    pointers: Store<*mut c_void>,
    text: Store<u8>,
}

pub const NO_VECTOR: CVector = CVector { data: ptr::null_mut(), length: 0, capacity: 0 };

fn empty_document() -> CDocument {
    CDocument {
        children: NO_VECTOR,
        has_doctype: false,
        name: c"".as_ptr(),
        public_identifier: c"".as_ptr(),
        system_identifier: c"".as_ptr(),
        quirks: Quirks::None,
    }
}

impl Owned {
    /// The pieces point into the bytes that the parser read.
    pub fn new(parser: &Parser, bytes: &[u8]) -> Box<Owned> {
        let mut texts = 0;
        let mut attributes = 0;
        for node in &parser.nodes {
            match &node.data {
                Data::Document { doctype, .. } => {
                    if let Some(doctype) = doctype {
                        texts +=
                            doctype.name.len() + doctype.public.len() + doctype.system.len() + 3;
                    }
                }
                Data::Element(element) => {
                    attributes += element.attributes.len();
                    for attribute in &element.attributes {
                        texts += attribute.name.len() + attribute.value.len() + 2;
                    }
                }
                Data::Text(text) => texts += text.text.len() + 1,
            }
        }
        let errors = &parser.errors().found;
        let children: usize = parser.nodes.iter().map(|node| node.children.len()).sum();
        let mut owned = Box::new(Owned {
            output: COutput {
                document: ptr::null_mut(),
                root: ptr::null_mut(),
                errors: NO_VECTOR,
                status: if parser.is_too_deep { Status::TreeTooDeep } else { Status::Ok },
            },
            nodes: Store::new(parser.nodes.len()),
            attributes: Store::new(attributes),
            errors: Store::new(errors.len()),
            pointers: Store::new(children + attributes + errors.len()),
            text: Store::new(texts),
        });
        for node in &parser.nodes {
            owned.add_node(node, bytes);
        }
        for error in errors {
            let original = error.at.map_or(ptr::null(), |at| text_at(bytes, at));
            let kind = error.kind as u32;
            owned.errors.add(CError { kind, position: error.position, original });
        }
        owned.output.document = owned.nodes.at(DOCUMENT);
        owned.output.root = parser.root.map_or(ptr::null_mut(), |root| owned.nodes.at(root));
        let first = owned.errors.0.as_mut_ptr();
        owned.output.errors =
            owned.vector((0..errors.len()).map(|index| first.wrapping_add(index)));
        owned
    }

    fn vector<T>(&mut self, items: impl ExactSizeIterator<Item = *mut T>) -> CVector {
        let length = items.len() as u32;
        let mut data: *mut *mut c_void = ptr::null_mut();
        for item in items {
            let place = self.pointers.add(item.cast());
            if data.is_null() {
                data = place;
            }
        }
        CVector { data, length, capacity: length }
    }

    /// Keeps a text, with a zero at the end.
    fn text(&mut self, text: &[u8]) -> *const c_char {
        let start = self.text.0.len();
        for &byte in text {
            self.text.add(byte);
        }
        self.text.add(0);
        self.text.at(start).cast_const().cast()
    }

    fn children(&mut self, children: &[Id]) -> CVector {
        let first = self.nodes.0.as_mut_ptr();
        self.vector(children.iter().map(|&child| first.wrapping_add(child)))
    }

    fn add_node(&mut self, node: &Node, bytes: &[u8]) {
        let children = self.children(&node.children);
        let (kind, contents) = match &node.data {
            Data::Document { doctype, quirks } => {
                let mut document = CDocument { children, quirks: *quirks, ..empty_document() };
                if let Some(doctype) = doctype {
                    document.has_doctype = true;
                    document.name = self.text(&doctype.name);
                    document.public_identifier = self.text(&doctype.public);
                    document.system_identifier = self.text(&doctype.system);
                }
                (NodeType::Document, CContents { document })
            }
            Data::Element(element) => {
                let kind = if element.is_template { NodeType::Template } else { NodeType::Element };
                (kind, CContents { element: self.element(element, children, bytes) })
            }
            Data::Text(text) => {
                let contents = CText {
                    text: self.text(&text.text),
                    original: piece(text.original, bytes),
                    start: text.start,
                };
                (text.kind, CContents { text: contents })
            }
        };
        let parent = node.parent.map_or(ptr::null_mut(), |parent| self.nodes.at(parent));
        let index_within_parent = node.index as u32;
        self.nodes.add(CNode { kind, parent, index_within_parent, flags: node.flags, contents });
    }

    fn element(&mut self, element: &Element, children: CVector, bytes: &[u8]) -> CElement {
        let first = self.attributes.0.len();
        for attribute in &element.attributes {
            let new = CAttribute {
                namespace: attribute.namespace,
                name: self.text(&attribute.name),
                original_name: piece(attribute.original_name, bytes),
                value: self.text(&attribute.value),
                original_value: piece(attribute.original_value, bytes),
                name_start: attribute.name_start,
                name_end: attribute.name_end,
                value_start: attribute.value_start,
                value_end: attribute.value_end,
            };
            self.attributes.add(new);
        }
        let start = self.attributes.0.as_mut_ptr().wrapping_add(first);
        let count = element.attributes.len();
        CElement {
            children,
            tag: element.tag,
            namespace: element.namespace,
            original_tag: piece(element.original_tag, bytes),
            original_end_tag: piece(element.original_end_tag, bytes),
            start: element.start,
            end: element.end,
            attributes: self.vector((0..count).map(|index| start.wrapping_add(index))),
        }
    }
}

fn text_at(bytes: &[u8], at: usize) -> *const c_char {
    bytes.as_ptr().wrapping_add(at).cast()
}

fn piece(piece: Piece, bytes: &[u8]) -> CPiece {
    CPiece { data: piece.at.map_or(ptr::null(), |at| text_at(bytes, at)), length: piece.length }
}
