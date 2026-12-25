//! The chess core as the C++ layer calls it. `include/sigil_chess.h` declares
//! the same functions and says what each one does.
//!
//! No panic leaves this file: unwinding into C++ would end the program.

use std::ffi::{c_int, c_void};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::{ptr, slice};

use sigil_chess::bridge;
use sigil_chess::core::pgn_source::{Kind, game_at, highlight};

/// The `len` items at `data`. Null is an empty text, as an empty `QString` or
/// `QByteArray` may give it.
///
/// # Safety
/// Unless null, `data` points to `len` items that stay unchanged for `'a`.
unsafe fn items<'a, T>(data: *const T, len: usize) -> &'a [T] {
    if data.is_null() { &[] } else { unsafe { slice::from_raw_parts(data, len) } }
}

/// # Safety
/// `name` and `request` are readable for their lengths, `reply_len` is writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sigil_chess_call(
    name: *const u8,
    name_len: usize,
    request: *const u8,
    request_len: usize,
    reply_len: *mut usize,
) -> *mut u8 {
    let (name, request) = unsafe { (items(name, name_len), items(request, request_len)) };
    let answer = || {
        let (name, request) = (String::from_utf8_lossy(name), String::from_utf8_lossy(request));
        bridge::call(&name, &request)
    };
    let reply = catch_unwind(AssertUnwindSafe(answer)).unwrap_or_default();
    unsafe { *reply_len = reply.len() };
    Box::into_raw(reply.into_bytes().into_boxed_slice()).cast()
}

/// # Safety
/// `reply` and `len` are what one `sigil_chess_call` gave, not yet freed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sigil_chess_free(reply: *mut u8, len: usize) {
    if !reply.is_null() {
        drop(unsafe { Box::from_raw(ptr::slice_from_raw_parts_mut(reply, len)) });
    }
}

/// # Safety
/// `text` is readable for `len` units, `start` and `end` are writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sigil_chess_pgn_game_at(
    text: *const u16,
    len: usize,
    offset: usize,
    start: *mut usize,
    end: *mut usize,
) {
    let text = unsafe { items(text, len) };
    let game = catch_unwind(|| game_at(text, offset)).unwrap_or((0, text.len()));
    unsafe { (*start, *end) = game };
}

type Mark = unsafe extern "C" fn(*mut c_void, usize, usize, c_int);

/// # Safety
/// `line` is readable for `len` units, and `mark` may be called with `context`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sigil_chess_pgn_highlight(
    line: *const u16,
    len: usize,
    in_comment: bool,
    mark: Mark,
    context: *mut c_void,
) -> bool {
    let line = unsafe { items(line, len) };
    let mark = |start, length, kind: Kind| unsafe { mark(context, start, length, kind as c_int) };
    catch_unwind(AssertUnwindSafe(|| highlight(line, in_comment, mark))).unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn call(name: &str, request: &[u8]) -> String {
        let mut len = 0;
        unsafe {
            let reply = sigil_chess_call(
                name.as_ptr(),
                name.len(),
                request.as_ptr(),
                request.len(),
                &mut len,
            );
            let text = String::from_utf8(items(reply, len).to_vec()).unwrap();
            sigil_chess_free(reply, len);
            text
        }
    }

    #[test]
    fn calls_answer_in_json() {
        assert!(call("position", b"{}").contains("\"turn\": \"w\""));
        assert!(call("nothing", b"{}").contains("\"ok\": false"));
        assert!(call("position", b"\xff{").contains("\"ok\": false"));
    }

    #[test]
    fn null_text_is_empty() {
        let (mut start, mut end) = (9, 9);
        unsafe { sigil_chess_pgn_game_at(ptr::null(), 0, 3, &mut start, &mut end) };
        assert_eq!((start, end), (0, 0));
        unsafe { sigil_chess_free(ptr::null_mut(), 0) };
    }

    #[test]
    fn marks_reach_the_caller() {
        unsafe extern "C" fn mark(context: *mut c_void, start: usize, len: usize, kind: c_int) {
            unsafe { (*context.cast::<Vec<_>>()).push((start, len, kind)) };
        }
        let line: Vec<u16> = "e4 {x".encode_utf16().collect();
        let mut marks: Vec<(usize, usize, c_int)> = Vec::new();
        let open = unsafe {
            let context = (&raw mut marks).cast();
            sigil_chess_pgn_highlight(line.as_ptr(), line.len(), false, mark, context)
        };
        assert!(open);
        assert_eq!(marks, [(0, 2, Kind::Move as c_int), (3, 2, Kind::Comment as c_int)]);
    }
}
