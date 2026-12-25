//! The `audit.*` calls.

use super::markup::Document;
use super::report::{Sizes, build_report};
use super::validate::{Surroundings, validate_book};
use crate::error::Result;
use crate::json::{Get, Value};

/// Runs a call; `None` when this area has no such function.
pub fn call(function: &str, args: &Value) -> Option<Result<Value>> {
    match function {
        "build_report" => Some(Ok(report(args))),
        "validate_book" => Some(Ok(validate(args))),
        _ => None,
    }
}

/// `files` are the paths of everything in the book.
pub(super) fn validate(request: &Value) -> Value {
    let documents = Document::list(request.list("documents"));
    let stylesheets = Document::list(request.list("stylesheets"));
    let around = Surroundings {
        files: request.texts("files"),
        stylesheets: &stylesheets,
        declared_licences: request.texts("declared_licences"),
    };
    validate_book(&documents, &around).to_value()
}

/// `files` have sizes here, `{"bookpath": ..., "bytes": ...}`: what a diagram
/// costs is a property of its file.
pub(super) fn report(request: &Value) -> Value {
    let documents = Document::list(request.list("documents"));
    let stylesheets = Document::list(request.list("stylesheets"));
    let size = |file: &Value| (file.text("bookpath"), file.integer("bytes", 0));
    let sizes = Sizes(request.list("files").iter().map(size).collect());
    build_report(&documents, &stylesheets, &sizes).to_value()
}
