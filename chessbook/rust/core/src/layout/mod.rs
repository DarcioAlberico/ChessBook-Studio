//! Games to a book: typography, templates, indexes and the EPUB package.

pub mod api;
pub mod basic;
pub mod book;
pub mod bridge;
pub mod cache;
pub mod epub;
pub mod export;
pub mod figure;
pub mod indexes;
pub mod locate;
pub mod package;
pub mod placeholder;
pub mod prose;
pub mod recover;
pub mod templates;
pub mod typeset;

use crate::pystr;
use crate::render::xmltext::xml_escape;

/// A header value, or nothing where PGN's placeholders for "unknown" stand.
fn present(value: &str) -> &str {
    match pystr::strip(value) {
        "?" | "-" => "",
        value => value,
    }
}

/// ` name="value"`, or nothing for an empty value.
fn attr(name: &str, value: &str) -> String {
    if value.is_empty() { String::new() } else { format!(r#" {name}="{}""#, xml_escape(value)) }
}

fn result_glyph(result: &str) -> &str {
    if result == "1/2-1/2" { "½-½" } else { result }
}

/// The head every document of a book has, up to `<body>`. `attributes` are
/// those of `<html>` after its namespace.
fn document(attributes: &str, title: &str, body: &str) -> String {
    let title = xml_escape(title);
    format!(
        r#"<?xml version="1.0" encoding="utf-8"?>
<!DOCTYPE html>
<html xmlns="http://www.w3.org/1999/xhtml"{attributes}>
<head>
  <title>{title}</title>
  <meta charset="utf-8"/>
  <link rel="stylesheet" type="text/css" href="../Styles/chessbook.css"/>
</head>
<body>
{body}
</body>
</html>
"#
    )
}

fn language_attributes(language: &str) -> String {
    let language = xml_escape(language);
    format!(r#" lang="{language}" xml:lang="{language}""#)
}
