//! Diagrams an author asked for in the text, as `[[FEN: ...]]`.

use std::sync::LazyLock;

use indexmap::IndexMap;
use regex::{Captures, Regex};

use super::figure::append_to_body;
use crate::core::fen::parse_fen;
use crate::error::Result;
use crate::pystr;
use crate::regexes::compile;
use crate::render::svg::{RenderOptions, RenderResult, render_svg};
use crate::render::xmltext::xml_escape;

static PLACEHOLDER: LazyLock<Regex> =
    LazyLock::new(|| compile(r"(?i)\[\[\s*FEN\s*:\s*([^\]]+?)\s*\]\]"));

/// A chapter with its diagrams in place.
#[derive(Default)]
pub struct Filled {
    pub text: String,
    /// How many diagrams were placed.
    pub placed: usize,
    /// What stood in the placeholders left alone, for the author to correct.
    pub unreadable: Vec<String>,
    /// The drawings the chapter now shows, by file name.
    pub drawings: IndexMap<String, RenderResult>,
}

/// A chapter with a figure in each placeholder that could be read.
#[derive(Default)]
pub struct Placed {
    pub text: String,
    /// How many figures were placed.
    pub placed: usize,
    /// What stood in the placeholders left alone, for the author to correct.
    pub unreadable: Vec<String>,
}

/// The figure showing `fen`, whose drawing is noted.
fn figure(
    fen: &str,
    options: &RenderOptions,
    drawings: &mut IndexMap<String, RenderResult>,
) -> Result<String> {
    let drawing = render_svg(fen, options)?;
    let name = format!("dg_{}.svg", drawing.cache_key);
    let figure = format!(
        r#"<figure class="cb-diagram" data-fen="{}" data-stm="{}"><img src="../Images/{name}" alt="{}"/></figure>"#,
        xml_escape(&drawing.fen),
        side_to_move(&drawing.fen),
        xml_escape(&drawing.alt_text)
    );
    drawings.insert(name, drawing);
    Ok(figure)
}

pub(super) fn side_to_move(fen: &str) -> char {
    if fen.contains(" b ") { 'b' } else { 'w' }
}

/// Puts a diagram where each placeholder stands; `None` when there is none.
pub fn fill(text: &str, options: &RenderOptions) -> Result<Option<Filled>> {
    let mut drawings = IndexMap::new();
    let done = fill_with(text, |fen| figure(fen, options, &mut drawings))?;
    Ok(done.map(|Placed { text, placed, unreadable }| Filled {
        text,
        placed,
        unreadable,
        drawings,
    }))
}

/// Puts what `figure` makes of its position where each placeholder stands;
/// `None` when there is none.
pub fn fill_with<E>(
    text: &str,
    mut figure: impl FnMut(&str) -> std::result::Result<String, E>,
) -> std::result::Result<Option<Placed>, E> {
    if !PLACEHOLDER.is_match(text) {
        return Ok(None);
    }
    let text = lift(text);
    let mut filled = Placed::default();
    let mut done = 0;
    for found in PLACEHOLDER.captures_iter(&text) {
        let (whole, written) = (found.get_match(), &found[1]);
        filled.text += &text[done..whole.start()];
        match readable(written) {
            Some(fen) => {
                filled.text += &figure(&fen)?;
                filled.placed += 1;
            }
            None => {
                filled.unreadable.push(written.to_string());
                filled.text += whole.as_str();
            }
        }
        done = whole.end();
    }
    filled.text += &text[done..];
    Ok(Some(filled))
}

/// Puts a diagram of `fen` at the end of a chapter.
pub fn append(text: &str, fen: &str, options: &RenderOptions) -> Result<Filled> {
    let mut drawings = IndexMap::new();
    let figure = figure(fen, options, &mut drawings)?;
    let text = append_to_body(text, &figure).unwrap_or_else(|| format!("{text}{figure}"));
    Ok(Filled { text, placed: 1, unreadable: Vec::new(), drawings })
}

fn readable(written: &str) -> Option<String> {
    parse_fen(written, None).normalized
}

/// Moves every readable placeholder out of the paragraph or heading around it,
/// which holds text only and may not have a figure inside.
fn lift(text: &str) -> String {
    static OPENING: LazyLock<Regex> = LazyLock::new(|| compile(r"(?i)<(p|h[1-6])\b([^>]*)>"));
    static CLOSING: LazyLock<Regex> = LazyLock::new(|| compile(r"(?i)</(p|h[1-6])\s*>"));

    let mut out = String::with_capacity(text.len());
    let mut done = 0;
    while let Some(opening) = OPENING.captures_at(text, done) {
        let (tag, attributes) = (&opening[1], &opening[2]);
        let start = opening.get_match();
        let closing = CLOSING
            .captures_iter(&text[start.end()..])
            .find(|closing| closing[1].eq_ignore_ascii_case(tag))
            .filter(|_| !attributes.ends_with('/'));
        let Some(closing) = closing else {
            out += &text[done..start.end()];
            done = start.end();
            continue;
        };
        let inner = &text[start.end()..start.end() + closing.get_match().start()];
        let end = start.end() + closing.get_match().end();
        out += &text[done..start.start()];
        match split_block(tag, attributes, inner) {
            Some(blocks) => out += &blocks,
            None => out += &text[start.start()..end],
        }
        done = end;
    }
    out + &text[done..]
}

/// A block's text and its placeholders, one after the other; `None` when no
/// placeholder in it can be read.
///
/// The block is split where both halves stay well formed. A placeholder inside
/// inline markup goes after the block instead.
fn split_block(tag: &str, attributes: &str, inner: &str) -> Option<String> {
    static ID: LazyLock<Regex> = LazyLock::new(|| compile(r#"\s+id\s*=\s*("[^"]*"|'[^']*')"#));

    let usable: Vec<Captures> =
        PLACEHOLDER.captures_iter(inner).filter(|found| readable(&found[1]).is_some()).collect();
    if usable.is_empty() {
        return None;
    }
    let mut out = String::new();
    let mut opened = false;
    let mut close = |out: &mut String, part: &str| {
        if !pystr::strip(part).is_empty() {
            // An id may be there only once.
            let kept = if opened { ID.replace_all(attributes, "") } else { attributes.into() };
            *out += &format!("<{tag}{kept}>{part}</{tag}>");
            opened = true;
        }
    };
    // The text since the last place the block could be split, and the
    // placeholders that were inside it.
    let (mut held, mut deferred) = (String::new(), String::new());
    let mut done = 0;
    for found in usable {
        let found = found.get_match();
        held += &inner[done..found.start()];
        done = found.end();
        if !balanced(&held) {
            deferred += found.as_str();
            continue;
        }
        close(&mut out, &held);
        out += &deferred;
        out += found.as_str();
        held.clear();
        deferred.clear();
    }
    held += &inner[done..];
    close(&mut out, &held);
    Some(out + &deferred)
}

/// Whether every element a fragment opens is also closed in it.
fn balanced(fragment: &str) -> bool {
    static TAG: LazyLock<Regex> = LazyLock::new(|| compile(r"<(/?)[\w:-]+[^>]*?(/?)>"));
    let depth: i32 = TAG
        .captures_iter(fragment)
        .map(|tag| match (&tag[1], &tag[2]) {
            (_, "/") => 0,
            ("/", _) => -1,
            _ => 1,
        })
        .sum();
    depth == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    const KINGS: &str = "4k3/8/8/8/8/8/8/4K3";

    /// The chapter with `@` for a placeholder going in and `F` for a figure
    /// coming out.
    fn filled(text: &str) -> String {
        let text = text.replace('@', &format!("[[FEN: {KINGS}]]"));
        let filled = fill(&text, &RenderOptions::default()).unwrap().unwrap();
        compile("<figure.*?</figure>").replace_all(&filled.text, "F").into_owned()
    }

    #[test]
    fn a_placeholder_becomes_a_figure() {
        for text in ["[[fen:KINGS]]", "[[ FEN :  KINGS  ]]", "[[FEN: KINGS b - - 0 1]]"] {
            let text = text.replace("KINGS", KINGS);
            let filled = fill(&text, &RenderOptions::default()).unwrap().unwrap();
            let side = if text.contains(" b ") { "b" } else { "w" };
            let (name, _) = filled.drawings.first().unwrap();
            assert!(filled.text.starts_with(&format!(
                "<figure class=\"cb-diagram\" data-fen=\"{KINGS} {side} - - 0 1\" \
                 data-stm=\"{side}\"><img src=\"../Images/{name}\" alt=\""
            )));
        }
        assert!(fill("[[FEN]] none", &RenderOptions::default()).unwrap().is_none());
    }

    #[test]
    fn an_unreadable_one_stays_and_a_repeated_one_shares_its_drawing() {
        let text = format!("[[FEN: x]] [[FEN: {KINGS}]] [[FEN: {KINGS} w - - 0 1]]");
        let filled = fill(&text, &RenderOptions::default()).unwrap().unwrap();
        assert!(filled.text.starts_with("[[FEN: x]] <figure"));
        assert_eq!((filled.placed, filled.drawings.len()), (2, 1));
        assert_eq!(filled.unreadable, ["x"]);
    }

    #[test]
    fn no_figure_lands_inside_a_paragraph() {
        for (text, expected) in [
            ("<p>@</p>", "F"),
            (
                "<p id=\"a\" class=\"b\">x @ y</p>",
                "<p id=\"a\" class=\"b\">x </p>F<p class=\"b\"> y</p>",
            ),
            ("<p>a <em>b @ c</em> d</p>", "<p>a <em>b  c</em> d</p>F"),
            ("<p>a <em>b @</em> c @ d</p>", "<p>a <em>b </em> c </p>FF<p> d</p>"),
            ("<H2>T @</h2>", "<H2>T </H2>F"),
            ("<p/>@<p>x<br/>@</p>", "<p/>F<p>x<br/></p>F"),
            ("<pre>@</pre><p>open @", "<pre>F</pre><p>open F"),
            ("<p>[[FEN: x]]</p>@", "<p>[[FEN: x]]</p>F"),
        ] {
            assert_eq!(filled(text), expected, "{text}");
        }
    }

    #[test]
    fn a_diagram_goes_to_the_end() {
        let at_end = |text: &str| append(text, KINGS, &RenderOptions::default()).unwrap().text;
        assert!(at_end("<body><p>x</p></body>").ends_with("</figure>\n</body>"));
        assert!(at_end("<p>x</p>").ends_with("</figure>"));
        let error = append("", "nonsense", &RenderOptions::default()).err().unwrap();
        assert_eq!(error.kind, "ValueError");
    }
}
