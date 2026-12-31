//! What the launcher reads in memory, laid out as `sigil_gumboc.py` declares it.

use std::ffi::{c_char, c_int, c_void};

use crate::tag::Tag;

/// A place in the page. Lines and columns begin at 1, offsets at 0.
#[repr(C)]
#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct Position {
    pub line: u32,
    pub column: u32,
    pub offset: u32,
}

/// A piece of the text that was given to be read.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct CPiece {
    pub data: *const c_char,
    pub length: usize,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct CVector {
    pub data: *mut *mut c_void,
    pub length: u32,
    pub capacity: u32,
}

#[repr(C)]
pub struct COptions {
    pub tab_stop: c_int,
    pub use_xhtml_rules: bool,
    pub stop_on_first_error: bool,
    pub max_tree_depth: u32,
    pub max_errors: c_int,
}

/// The vocabulary of an attribute that had a prefix.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum AttributeNamespace {
    None,
    XLink,
    Xml,
    XmlNs,
}

/// The vocabulary of an element.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Namespace {
    Html,
    Svg,
    MathMl,
}

#[repr(C)]
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Quirks {
    None,
    Full,
    Limited,
}

#[repr(C)]
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum NodeType {
    Document,
    Element,
    Text,
    CData,
    Comment,
    Whitespace,
    Template,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub enum Status {
    Ok,
    TreeTooDeep,
}

#[repr(C)]
pub struct CAttribute {
    pub namespace: AttributeNamespace,
    pub name: *const c_char,
    pub original_name: CPiece,
    pub value: *const c_char,
    pub original_value: CPiece,
    pub name_start: Position,
    pub name_end: Position,
    pub value_start: Position,
    pub value_end: Position,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct CDocument {
    pub children: CVector,
    pub has_doctype: bool,
    pub name: *const c_char,
    pub public_identifier: *const c_char,
    pub system_identifier: *const c_char,
    pub quirks: Quirks,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct CElement {
    pub children: CVector,
    pub tag: Tag,
    pub namespace: Namespace,
    pub original_tag: CPiece,
    pub original_end_tag: CPiece,
    pub start: Position,
    pub end: Position,
    pub attributes: CVector,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct CText {
    pub text: *const c_char,
    pub original: CPiece,
    pub start: Position,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub union CContents {
    pub document: CDocument,
    pub element: CElement,
    pub text: CText,
}

#[repr(C)]
pub struct CNode {
    pub kind: NodeType,
    pub parent: *mut CNode,
    pub index_within_parent: u32,
    pub flags: u32,
    pub contents: CContents,
}

/// Something wrong in the page. The library in C also told more about each
/// kind of error, which the launcher never reads.
#[repr(C)]
pub struct CError {
    pub kind: u32,
    pub position: Position,
    pub original: *const c_char,
}

#[repr(C)]
pub struct COutput {
    pub document: *mut CNode,
    pub root: *mut CNode,
    pub errors: CVector,
    pub status: Status,
}
