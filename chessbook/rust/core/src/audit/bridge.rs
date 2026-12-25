//! The C++ layer's calls about checking a book.

use super::api::{report, validate};
use crate::error::Result;
use crate::json::Value;

pub fn call(name: &str, request: &Value) -> Option<Result<Value>> {
    match name {
        "book_report" => Some(Ok(report(request))),
        "validate_book" => Some(Ok(validate(request))),
        _ => None,
    }
}
