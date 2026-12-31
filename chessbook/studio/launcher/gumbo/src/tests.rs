use std::ffi::{CStr, CString};
use std::ptr;

use crate::abi::{CNode, COptions, NodeType};
use crate::tag::Tag;
use crate::*;

const HTML: COptions = COptions { use_xhtml_rules: false, ..kGumboDefaultOptions };

/// The tree below a node, one node in each line, as a plugin would find it.
unsafe fn write(node: *const CNode, depth: usize, out: &mut String) {
    // SAFETY: the node is of an output that is still there.
    let node = unsafe { &*node };
    let text = |pointer| {
        // SAFETY: every text of an output ends in zero.
        unsafe { CStr::from_ptr(pointer) }.to_string_lossy().into_owned()
    };
    let indent = "  ".repeat(depth);
    let children = match node.kind {
        // SAFETY: it is what this type of node has inside.
        NodeType::Document => unsafe { node.contents.document }.children,
        NodeType::Element | NodeType::Template => {
            // SAFETY: as above.
            let element = unsafe { node.contents.element };
            out.push_str(&format!("{indent}<{}", text(gumbo_normalized_tagname(element.tag))));
            for index in 0..element.attributes.length as usize {
                // SAFETY: there are as many attributes as the vector says.
                let attribute = unsafe {
                    &**element.attributes.data.add(index).cast::<*const abi::CAttribute>()
                };
                out.push_str(&format!(" {}={:?}", text(attribute.name), text(attribute.value)));
            }
            out.push_str(">\n");
            element.children
        }
        kind => {
            // SAFETY: as above.
            let content = text(unsafe { node.contents.text }.text);
            out.push_str(&format!("{indent}{kind:?} {content:?}\n"));
            return;
        }
    };
    for index in 0..children.length as usize {
        // SAFETY: there are as many children as the vector says.
        unsafe { write((*children.data.add(index)).cast(), depth + 1, out) };
    }
}

/// The body of a page, or the content of an element, and how many errors
/// there are.
fn read(page: &str, options: &COptions, context: Tag) -> (String, u32) {
    // SAFETY: the page stays there until the end, and the output is ours.
    unsafe {
        let output = gumbo_parse_fragment(options, page.as_ptr().cast(), page.len(), context, 0);
        let mut tree = String::new();
        write((*output).document, 0, &mut tree);
        let errors = (*output).errors.length;
        gumbo_destroy_output(output);
        (tree, errors)
    }
}

/// Checks what is in the body of a page.
#[track_caller]
fn check(page: &str, options: &COptions, expected: &[&str]) {
    let (tree, _) = read(page, options, Tag::LAST);
    let body: Vec<&str> = tree.lines().filter_map(|line| line.strip_prefix("      ")).collect();
    assert_eq!(body, expected, "{page}");
}

#[test]
fn writes_what_a_page_leaves_out() {
    let (tree, errors) = read("<!DOCTYPE html><title>t</title><p>a<p>b", &HTML, Tag::LAST);
    let expected = [
        "  <html>",
        "    <head>",
        "      <title>",
        "        Text \"t\"",
        "    <body>",
        "      <p>",
        "        Text \"a\"",
        "      <p>",
        "        Text \"b\"",
    ];
    assert_eq!(tree.lines().collect::<Vec<_>>(), expected);
    assert_eq!(errors, 0);
}

#[test]
fn closes_what_xhtml_closes() {
    let xhtml = &kGumboDefaultOptions;
    check("<a id='x'/>b", xhtml, &[r#"<a id="x">"#, r#"Text "b""#]);
    check("<a id='x'/>b", &HTML, &[r#"<a id="x">"#, r#"  Text "b""#]);
    check("<br/>b", xhtml, &["<br>", r#"Text "b""#]);
}

#[test]
fn moves_what_is_crossed() {
    check(
        "<b>1<p>2</b>3</p>",
        &HTML,
        &["<b>", r#"  Text "1""#, "<p>", "  <b>", r#"    Text "2""#, r#"  Text "3""#],
    );
    check(
        "<table>x<tr><td>1</table>",
        &HTML,
        &[r#"Text "x""#, "<table>", "  <tbody>", "    <tr>", "      <td>", r#"        Text "1""#],
    );
}

#[test]
fn writes_names_as_svg_does() {
    check(
        "<svg viewbox='0' xlink:href='#a'><![CDATA[<c>]]></svg>",
        &HTML,
        &[r##"<svg viewBox="0" href="#a">"##, r#"  CData "<c>""#],
    );
}

#[test]
fn reads_references() {
    check("&lt;&copy2&#x41;&bogus;&#128;", &HTML, &["Text \"<\u{a9}2A&bogus;\u{20ac}\""]);
    check("<a b='&copy=1&amp;c'></a>", &HTML, &[r#"<a b="&copy=1&c">"#]);
}

#[test]
fn reads_what_is_inside_an_element() {
    let (tree, _) = read("<td>1</td>", &HTML, Tag::TR);
    assert_eq!(tree, "  <html>\n    <td>\n      Text \"1\"\n");
}

#[test]
fn survives_strange_pages() {
    // The library in C stopped the whole program with the first one.
    for page in ["x<html/>y", "", "\0", "<", "</", "<!", "&", "<a b='", "\u{1}<select/></table>"] {
        let (tree, _) = read(page, &kGumboDefaultOptions, Tag::LAST);
        assert!(tree.contains("  <html>\n"), "{page}: {tree}");
    }
    // SAFETY: null is the same as an empty page, and as no output.
    unsafe {
        let output = gumbo_parse_with_options(ptr::null(), ptr::null(), 0);
        assert!(!output.is_null());
        gumbo_destroy_output(output);
        gumbo_destroy_output(ptr::null_mut());
    }
}

#[test]
fn stops_when_too_deep() {
    let page = "<div>".repeat(1000);
    // SAFETY: as in `read`.
    unsafe {
        let output = gumbo_parse_with_options(&HTML, page.as_ptr().cast(), page.len());
        assert!(matches!((*output).status, abi::Status::TreeTooDeep));
        assert_eq!((*output).errors.length, 1);
        gumbo_destroy_output(output);
    }
}

#[test]
fn knows_the_names() {
    let tag = |name: &str| {
        let name = CString::new(name).unwrap();
        // SAFETY: the name ends in zero.
        unsafe { gumbo_tag_enum(name.as_ptr()) }
    };
    assert_eq!(tag("Annotation-XML"), Tag::ANNOTATION_XML);
    assert_eq!((tag("a").0, tag("my-tag")), (0, Tag::UNKNOWN));

    let page = "<ForeignObject x='1'>";
    let mut piece = CPiece { data: page.as_ptr().cast(), length: page.len() };
    // SAFETY: the piece is inside the page, and the name of SVG is a constant.
    unsafe {
        gumbo_tag_from_original_text(&mut piece);
        assert_eq!(piece.length, "ForeignObject".len());
        assert_eq!(CStr::from_ptr(gumbo_normalize_svg_tagname(&piece)), c"foreignObject");
    }
}
