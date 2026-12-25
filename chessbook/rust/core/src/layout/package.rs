//! The files of a book that is open in the program.
//!
//! The program owns the package document and the navigation, takes text as text,
//! and lets the author add anything. These say which files are the core's, and
//! how one goes in.

use std::sync::LazyLock;

use regex::Regex;

use crate::json::{Get, Value, text_of};
use crate::regexes::compile;

/// What a file of the book is to a rebuild.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    /// Games the book is built from.
    Games,
    /// The settings it is built with.
    Project,
    /// Written by a build, which may delete it and write it again.
    Generated,
    /// Everything else belongs to the author.
    Author,
}

impl Role {
    pub fn name(self) -> &'static str {
        match self {
            Role::Games => "games",
            Role::Project => "project",
            Role::Generated => "generated",
            Role::Author => "author",
        }
    }

    /// The role of the file at `path`, wherever the package puts its folders.
    pub fn of(path: &str) -> Role {
        static GAMES: LazyLock<Regex> =
            LazyLock::new(|| compile(r"(?i)(?:^|/)chess/games/[^/]+\.pgn$"));
        static GENERATED: LazyLock<Regex> = LazyLock::new(|| {
            compile(
                r"(?:^|/)(?:(?:chapter_\d+|index_[a-z]+)\.xhtml|dg_[0-9a-f]+\.svg|chessbook\.css)$",
            )
        });
        static PROJECT: LazyLock<Regex> = LazyLock::new(|| compile(r"(?:^|/)chess/project\.json$"));
        match path {
            _ if GAMES.is_match(path) => Role::Games,
            _ if PROJECT.is_match(path) => Role::Project,
            _ if GENERATED.is_match(path) => Role::Generated,
            _ => Role::Author,
        }
    }
}

/// Text or bytes, whichever the program wants for a file.
#[derive(Debug, PartialEq)]
pub enum Payload {
    Text(String),
    Bytes(Vec<u8>),
}

/// A built file on its way into the open book.
#[derive(Debug, PartialEq)]
pub struct Placed {
    /// Relative to the package document, such as `Text/chapter_001.xhtml`.
    pub path: String,
    /// The media type of a file for the manifest. The sources under `chess/`
    /// have none, because a book may keep them outside of it.
    pub media_type: Option<&'static str>,
    pub payload: Payload,
}

const MEDIA_TYPES: [(&str, &str); 7] = [
    ("xhtml", "application/xhtml+xml"),
    ("css", "text/css"),
    ("svg", "image/svg+xml"),
    ("ttf", "font/ttf"),
    ("otf", "font/otf"),
    ("woff", "font/woff"),
    ("woff2", "font/woff2"),
];

/// Where the built file at `href` goes; `None` for one that is the program's own
/// to write, or that an open book has no place for.
pub fn place(href: &str, data: &[u8]) -> Option<Placed> {
    let name = href.rsplit('/').next().unwrap_or(href);
    if href.starts_with("META-INF/") || ["content.opf", "nav.xhtml", "mimetype"].contains(&name) {
        return None;
    }
    let path = href.strip_prefix("OEBPS/").unwrap_or(href);
    let folder = path.split_once('/').map_or("", |(folder, _)| folder);
    let media_type = if ["Text", "Styles", "Images", "Fonts"].contains(&folder) {
        let extension = extension_of(name);
        Some(MEDIA_TYPES.iter().find(|(known, _)| *known == extension)?.1)
    } else {
        None
    };
    let payload = match media_type {
        Some(font) if font.starts_with("font/") => Payload::Bytes(data.to_vec()),
        Some("application/xhtml+xml" | "image/svg+xml") => Payload::Text(ascii_markup(data)),
        _ => Payload::Text(String::from_utf8_lossy(data).into_owned()),
    };
    Some(Placed { path: path.into(), media_type, payload })
}

/// A built file for a book that is being imported whole, package and all.
pub fn import_payload(href: &str, data: Vec<u8>) -> Payload {
    match extension_of(href).as_str() {
        "xhtml" | "html" | "xml" | "svg" => Payload::Text(ascii_markup(&data)),
        "css" | "opf" | "ncx" | "json" | "pgn" => {
            Payload::Text(String::from_utf8_lossy(&data).into_owned())
        }
        _ => Payload::Bytes(data),
    }
}

fn extension_of(name: &str) -> String {
    name.rsplit_once('.').map_or_else(String::new, |(_, extension)| extension.to_lowercase())
}

/// Markup in ASCII, with character references for the rest: they show the same,
/// and no plugin bridge or Windows locale can read them wrong.
fn ascii_markup(data: &[u8]) -> String {
    let text = String::from_utf8_lossy(data);
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if c.is_ascii() {
            out.push(c);
        } else {
            out += &format!("&#{};", c as u32);
        }
    }
    out
}

/// A manifest id for a file name, since an id may not hold every character.
pub fn manifest_id(name: &str) -> String {
    let is_safe = |c: char| c.is_ascii_alphanumeric() || c == '_' || c == '-';
    name.chars().map(|c| if is_safe(c) { c } else { '_' }).collect()
}

/// The fonts a project file records permission to redistribute. One that cannot
/// be read records none.
pub fn declared_licences(project: &str) -> Vec<String> {
    let project: Value = serde_json::from_str(project).unwrap_or_default();
    project.field("fonts").list("licensed").iter().map(text_of).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_built_files_are_the_builds_to_delete() {
        for (path, role) in [
            ("chess/games/a.pgn", Role::Games),
            ("OEBPS/chess/games/A b.PGN", Role::Games),
            ("chess/games/a.pgn.orig", Role::Author),
            ("chess/games/x/a.pgn", Role::Author),
            ("mychess/games/a.pgn", Role::Author),
            ("OEBPS/chess/project.json", Role::Project),
            ("Text/chapter_001.xhtml", Role::Generated),
            ("index_players.xhtml", Role::Generated),
            ("Images/dg_0af.svg", Role::Generated),
            ("Styles/chessbook.css", Role::Generated),
            ("Text/my_chapter_001.xhtml", Role::Author),
            ("Text/preface.xhtml", Role::Author),
            ("Images/dg_board.svg", Role::Author),
        ] {
            assert_eq!(Role::of(path), role, "{path}");
        }
    }

    #[test]
    fn files_go_in_as_the_program_takes_them() {
        let text = |text: &str| Payload::Text(text.into());
        let placed = |href| place(href, "é".as_bytes()).map(|p| (p.path, p.media_type, p.payload));
        for own in ["mimetype", "META-INF/container.xml", "OEBPS/content.opf", "OEBPS/nav.xhtml"] {
            assert_eq!(placed(own), None);
        }
        assert_eq!(placed("OEBPS/Images/a.png"), None);
        let xhtml = Some("application/xhtml+xml");
        assert_eq!(
            placed("OEBPS/Text/a.xhtml"),
            Some(("Text/a.xhtml".into(), xhtml, text("&#233;")))
        );
        assert_eq!(placed("OEBPS/Styles/a.css").unwrap().2, text("é"));
        assert_eq!(placed("OEBPS/Fonts/a.TTF").unwrap().2, Payload::Bytes("é".into()));
        assert_eq!(
            placed("OEBPS/chess/games/a.pgn"),
            Some(("chess/games/a.pgn".into(), None, text("é")))
        );
        assert_eq!(import_payload("OEBPS/content.opf", "é".into()), text("é"));
        assert_eq!(import_payload("a.SVG", "é".into()), text("&#233;"));
        assert_eq!(import_payload("mimetype", b"x".to_vec()), Payload::Bytes(b"x".to_vec()));
        assert_eq!(manifest_id("chapter 1.xhtml"), "chapter_1_xhtml");
    }

    #[test]
    fn licences_come_from_the_project() {
        assert_eq!(declared_licences(r#"{"fonts": {"licensed": ["a", "b"]}}"#), ["a", "b"]);
        for none in ["", "{", "[]", "{}", r#"{"fonts": null}"#, r#"{"fonts": {"licensed": null}}"#]
        {
            assert!(declared_licences(none).is_empty(), "{none}");
        }
    }
}
