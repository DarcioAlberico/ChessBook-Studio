//! Reading a book's markup, for the validator and the report alike, so that the
//! two agree about what a move is.
//!
//! By regular expression over the source rather than through a tree, because a
//! validator has to give line numbers, and the markup is written by this
//! program to the contract in chessbook/MARKUP.md rather than by hand.

use std::collections::{BTreeSet, HashMap};

use indexmap::IndexMap;
use regex::{Captures, Regex};

use crate::json::{Get, Value};
use crate::pystr;

/// Declares patterns that are compiled when they are first used.
macro_rules! patterns {
    ($($name:ident = $source:expr;)*) => {
        $(pub(super) static $name: std::sync::LazyLock<regex::Regex> =
            std::sync::LazyLock::new(|| crate::regexes::compile($source));)*
    };
}
pub(super) use patterns;

patterns! {
    // The opening tag only: a figurine move has a span inside, and stopping at
    // the first closing tag would read `♘f3` as `♘`.
    MOVE_OPEN = r#"<span\b(?P<attrs>[^>]*\bclass="[^"]*\bcb-move\b[^"]*"[^>]*)>"#;
    SPAN_TAG = r"(?i)<(/?)span\b";
    SECTION_TAG = r"(?i)<(/?)section\b";
    DIAGRAM = r#"(?s)<figure\b(?P<attrs>[^>]*\bclass="[^"]*\bcb-diagram\b[^"]*"[^>]*)>(?P<body>.*?)</figure\s*>"#;
    GAME = r#"<section\b(?P<attrs>[^>]*\bclass="[^"]*\bcb-game\b[^"]*"[^>]*)>"#;
    // The moves inside one of these follow each other, by the contract. Those
    // of two lines need not: a variation goes on from before the bracket.
    LINE = r#"(?s)<p\b(?P<attrs>[^>]*\bclass="[^"]*\bcb-line\b[^"]*"[^>]*)>(?P<body>.*?)</p\s*>"#;
    IMAGE = r"<img\b([^>]*)>";
    ATTRIBUTE = r#"([\w:-]+)\s*=\s*"([^"]*)""#;
    TAG = r"<[^>]+>";
    // Only a span that opens the move says what moved: a promotion has one too,
    // for the piece the pawn becomes.
    PIECE_SPAN = r#"(?i)\A\s*<span[^>]*class="[^"]*\bcb-piece\b[^"]*"[^>]*data-piece="([KQRBNP])"[^>]*>[^<]*</span\s*>"#;
    FONT_FACE = r"(?s)@font-face\b[^}]*\}";
    FONT_FACE_NAME = r"(?is)@font-face\b[^}]*?font-family\s*:\s*([^;}\n]+)";
    FONT_FACE_SOURCE = r#"(?is)@font-face\b[^}]*?url\(\s*['"]?([^'")]+)"#;
    FONT_FAMILY = r"(?i)font-family\s*:\s*([^;}\n]+)";
}

/// A file of the book, with its text.
pub struct Document {
    pub bookpath: String,
    pub text: String,
}

impl Document {
    pub fn list(documents: &[Value]) -> Vec<Document> {
        documents
            .iter()
            .map(|entry| Document { bookpath: entry.text("bookpath"), text: entry.text("text") })
            .collect()
    }
}

/// A tag's attributes.
pub type Attributes<'t> = HashMap<&'t str, &'t str>;

pub fn attributes(tag: &str) -> Attributes<'_> {
    ATTRIBUTE.captures_iter(tag).map(|found| found.extract().1.into()).collect()
}

/// The named group of a pattern that always has it.
pub fn group<'t>(found: &Captures<'t>, name: &str) -> &'t str {
    found.name(name).map_or("", |group| group.as_str())
}

/// The visible text of a fragment.
pub fn text_of(markup: &str) -> String {
    let mut text = TAG.replace_all(markup, "").into_owned();
    for (entity, shown) in [
        ("&amp;", "&"),
        ("&lt;", "<"),
        ("&gt;", ">"),
        ("&quot;", "\""),
        ("&#8230;", "…"),
        ("&nbsp;", " "),
    ] {
        text = text.replace(entity, shown);
    }
    pystr::split(&text).join(" ")
}

/// The text the first group of a pattern finds, or nothing.
pub fn field(pattern: &Regex, section: &str) -> String {
    pattern.captures(section).map_or_else(String::new, |found| text_of(&found[1]))
}

/// Where the element opened just before `start` ends. Elements inside it are
/// counted, so that one of them does not end it.
fn end_of(tag: &Regex, text: &str, start: usize) -> Option<usize> {
    let mut depth = 1;
    for found in tag.captures_iter(&text[start..]) {
        depth = if found[1].is_empty() { depth + 1 } else { depth - 1 };
        if depth == 0 {
            return found.get(0).map(|tag| start + tag.end());
        }
    }
    None
}

/// The contents of a span opened just before `start`, and where it ends.
pub fn span_body(text: &str, start: usize) -> (&str, usize) {
    match end_of(&SPAN_TAG, text, start) {
        Some(end) => {
            let close = text[start..end].rfind('<').map_or(end, |at| start + at);
            (&text[start..close], end)
        }
        None => (&text[start..], text.len()),
    }
}

/// The contents of a section opened just before `start`.
pub fn section_text(text: &str, start: usize) -> &str {
    &text[start..end_of(&SECTION_TAG, text, start).unwrap_or(text.len())]
}

/// A move as the book prints it.
pub struct PrintedMove<'t> {
    /// Where its span starts and ends in the fragment it was read from.
    pub start: usize,
    pub end: usize,
    pub attributes: Attributes<'t>,
    pub san: String,
    /// The English letter of the piece, which the markup states whatever
    /// language or font the book uses. Empty when there is no piece span.
    pub piece: String,
    /// What is printed after the piece.
    pub tail: String,
}

pub fn moves_in(fragment: &str) -> Vec<PrintedMove<'_>> {
    MOVE_OPEN
        .captures_iter(fragment)
        .filter_map(|found| {
            let open = found.get(0)?;
            let (body, end) = span_body(fragment, open.end());
            let head = PIECE_SPAN.captures(body);
            Some(PrintedMove {
                start: open.start(),
                end,
                attributes: attributes(group(&found, "attrs")),
                san: text_of(body),
                piece: head.as_ref().map_or_else(String::new, |head| head[1].to_string()),
                tail: head.map_or_else(String::new, |head| text_of(&body[head[0].len()..])),
            })
        })
        .collect()
}

/// Languages told apart by their piece letters.
const LETTERS: [(&str, &str); 5] =
    [("de", "KDTLS"), ("en", "KQRBN"), ("es", "RDTAC"), ("fr", "RDTFC"), ("pt", "RDTBC")];

/// The languages that could have written some moves.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Languages(u8);

impl Languages {
    /// `None` when a move says nothing: a pawn move has no letter, and castling
    /// is written alike everywhere.
    pub fn of(san: &str) -> Option<Languages> {
        let letter = san.chars().next()?;
        let mut found = 0;
        for (index, (_, letters)) in LETTERS.iter().enumerate() {
            found |= u8::from(letters.contains(letter)) << index;
        }
        (found != 0).then_some(Languages(found))
    }

    pub fn and(self, other: Languages) -> Languages {
        Languages(self.0 & other.0)
    }

    pub fn or(self, other: Languages) -> Languages {
        Languages(self.0 | other.0)
    }

    pub fn is_empty(self) -> bool {
        self.0 == 0
    }

    /// In alphabetical order.
    pub fn names(self) -> Vec<&'static str> {
        let has = |index: usize| self.0 >> index & 1 == 1;
        LETTERS.iter().enumerate().filter(|(i, _)| has(*i)).map(|(_, (name, _))| *name).collect()
    }
}

/// The families a stylesheet embeds, with their sources, and all it names.
#[derive(Default)]
pub struct FontUsage {
    pub embedded: IndexMap<String, String>,
    pub used: BTreeSet<String>,
}

impl FontUsage {
    pub fn read(&mut self, css: &str) {
        for block in FONT_FACE.find_iter(css) {
            if let Some(name) = FONT_FACE_NAME.captures(block.as_str()) {
                let source = FONT_FACE_SOURCE.captures(block.as_str());
                let source = source.map_or_else(String::new, |source| source[1].to_string());
                self.embedded.insert(clean_family(&name[1]).into(), source);
            }
        }
        for families in FONT_FAMILY.captures_iter(css) {
            let families = families.extract::<1>().1[0].split(',').map(clean_family);
            self.used.extend(families.filter(|name| !name.is_empty()).map(String::from));
        }
    }
}

fn clean_family(raw: &str) -> &str {
    pystr::strip(pystr::strip(raw).trim_matches(['\'', '"']))
}

/// Whether an address leads out of the book.
pub fn is_external(href: &str) -> bool {
    ["http://", "https://", "data:", "#"].iter().any(|start| href.starts_with(start))
}

/// A relative address, seen from the document that has it.
pub fn resolve_path(bookpath: &str, href: &str) -> String {
    if is_external(href) {
        return href.into();
    }
    let folder = bookpath.rfind('/').map_or("", |slash| &bookpath[..=slash]);
    let folder = match folder.trim_end_matches('/') {
        "" => folder,
        trimmed => trimmed,
    };
    if folder.is_empty() { normal_path(href) } else { normal_path(&format!("{folder}/{href}")) }
}

/// `posixpath.normpath`.
fn normal_path(path: &str) -> String {
    let slashes = path.len() - path.trim_start_matches('/').len();
    // Two slashes at the start mean something of their own; three do not.
    let root = match slashes {
        0 => "",
        2 => "//",
        _ => "/",
    };
    let mut parts: Vec<&str> = Vec::new();
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." if parts.last().is_some_and(|last| *last != "..") => {
                parts.pop();
            }
            ".." if !root.is_empty() => {}
            part => parts.push(part),
        }
    }
    match [root, &parts.join("/")].concat() {
        path if path.is_empty() => ".".into(),
        path => path,
    }
}
