//! What `sigil_gumboc.py` calls of the library of Gumbo, with the same names:
//! a page of HTML goes in and a tree comes out.
//!
//! This is a translation of Gumbo, which Google wrote in C and Sigil changed so
//! that it also reads XHTML. The tree has to be the same, and so what the
//! library did in another way than the standard is still done in that way.

mod abi;
mod doctype;
mod entities;
mod input;
mod lexer;
mod modes;
mod names;
mod output;
mod parser;
mod reference;
mod tag;
#[cfg(test)]
mod tests;

use std::ffi::{CStr, c_char};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::{ptr, slice};

use abi::{COptions, COutput, CPiece, CVector, Namespace, Position};
use output::{NO_VECTOR, Owned};
use parser::{Parser, Settings, name_in_tag};
use tag::Tag;

/// A constant that others read. The pointers in it are null.
#[repr(transparent)]
pub struct Constant<T>(T);

// SAFETY: nobody changes it, and what it points to is nothing.
unsafe impl<T> Sync for Constant<T> {}

#[unsafe(no_mangle)]
#[allow(non_upper_case_globals)]
pub static kGumboDefaultOptions: COptions = COptions {
    tab_stop: 4,
    use_xhtml_rules: true,
    stop_on_first_error: false,
    max_tree_depth: 400,
    max_errors: 50,
};

#[unsafe(no_mangle)]
#[allow(non_upper_case_globals)]
pub static kGumboEmptySourcePosition: Position = Position { line: 0, column: 0, offset: 0 };

#[unsafe(no_mangle)]
#[allow(non_upper_case_globals)]
pub static kGumboEmptyVector: Constant<CVector> = Constant(NO_VECTOR);

/// A panic must not go into the program that called.
fn guarded<T>(otherwise: T, work: impl FnOnce() -> T) -> T {
    catch_unwind(AssertUnwindSafe(work)).unwrap_or(otherwise)
}

/// The bytes at a pointer, or none when it is null.
///
/// # Safety
///
/// The pointer is null or one to as many bytes as this, which stay there.
unsafe fn bytes_at<'a>(data: *const c_char, length: usize) -> &'a [u8] {
    if data.is_null() {
        return &[];
    }
    // SAFETY: as the caller promises.
    unsafe { slice::from_raw_parts(data.cast(), length) }
}

/// Reads a page.
///
/// # Safety
///
/// As for [`gumbo_parse_fragment`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn gumbo_parse_with_options(
    options: *const COptions,
    page: *const c_char,
    length: usize,
) -> *mut COutput {
    // SAFETY: as the caller promises.
    unsafe { gumbo_parse_fragment(options, page, length, Tag::LAST, Namespace::Html as u32) }
}

/// Reads what is inside an element, or a page when the element is the one after
/// the last. The output is null if the page could not be read at all.
///
/// # Safety
///
/// The options are null or right, and the page has as many bytes as this. It
/// stays where it is for as long as the output is used.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn gumbo_parse_fragment(
    options: *const COptions,
    page: *const c_char,
    length: usize,
    context: Tag,
    context_namespace: u32,
) -> *mut COutput {
    // SAFETY: as the caller promises.
    let options = unsafe { options.as_ref() }.unwrap_or(&kGumboDefaultOptions);
    // SAFETY: as the caller promises.
    let page = unsafe { bytes_at(page, length) };
    let settings = Settings {
        tab_stop: options.tab_stop.max(1) as u32,
        uses_xhtml_rules: options.use_xhtml_rules,
        stops_on_first_error: options.stop_on_first_error,
        max_depth: options.max_tree_depth as usize,
        max_errors: usize::try_from(options.max_errors).ok(),
    };
    guarded(ptr::null_mut(), || {
        let mut parser = Parser::new(page, settings);
        if context != Tag::LAST {
            let namespace = match context_namespace {
                1 => Namespace::Svg,
                2 => Namespace::MathMl,
                _ => Namespace::Html,
            };
            parser.set_context(context, namespace);
        }
        parser.run();
        Box::into_raw(Owned::new(&parser, page)).cast()
    })
}

/// Lets go of what was read.
///
/// # Safety
///
/// The output is null or came from here, and nothing of it is used any more.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn gumbo_destroy_output(output: *mut COutput) {
    if !output.is_null() {
        // SAFETY: it is the beginning of what was made for it.
        drop(unsafe { Box::from_raw(output.cast::<Owned>()) });
    }
}

/// Makes a piece with a whole tag, such as `<p class="a">`, one with its name.
///
/// # Safety
///
/// The piece is null or right.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn gumbo_tag_from_original_text(text: *mut CPiece) {
    // SAFETY: as the caller promises.
    let Some(piece) = (unsafe { text.as_mut() }).filter(|piece| !piece.data.is_null()) else {
        return;
    };
    // SAFETY: as the caller promises.
    let name = name_in_tag(unsafe { bytes_at(piece.data, piece.length) });
    if !name.is_empty() {
        piece.data = name.as_ptr().cast();
    }
    piece.length = name.len();
}

/// The name of an element as SVG writes it, or null if it is in lower case.
///
/// # Safety
///
/// The piece is null or right.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn gumbo_normalize_svg_tagname(name: *const CPiece) -> *const c_char {
    // SAFETY: as the caller promises.
    let Some(piece) = (unsafe { name.as_ref() }) else {
        return ptr::null();
    };
    // SAFETY: as the caller promises.
    let name = unsafe { bytes_at(piece.data, piece.length) };
    let is_it = |tag: &&&str| tag.as_bytes()[..tag.len() - 1].eq_ignore_ascii_case(name);
    names::SVG_TAGS.iter().find(is_it).map_or(ptr::null(), |tag| tag.as_ptr().cast())
}

/// The name of an element, which is empty when it is not a known one.
#[unsafe(no_mangle)]
pub extern "C" fn gumbo_normalized_tagname(tag: Tag) -> *const c_char {
    tag.c_name()
}

/// The element with this name.
///
/// # Safety
///
/// The name is null or a text that ends in zero.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn gumbo_tag_enum(name: *const c_char) -> Tag {
    if name.is_null() {
        return Tag::UNKNOWN;
    }
    // SAFETY: as the caller promises.
    Tag::from_any_case(unsafe { CStr::from_ptr(name) }.to_bytes())
}
