//! The C++ layer's calls about books and their chapters.

use std::sync::LazyLock;

use regex::Regex;

use super::api::report;
use super::basic::DiagramMode;
use super::book::{BookSpec, build};
use super::cache::BuildCache;
use super::epub::Files;
use super::export::{Assets, assemble, count_sections, html_folder};
use super::figure::{Drawing, append_to_body, replace_image};
use super::indexes::INDEX_KINDS;
use super::templates::{TEMPLATES, Template};
use crate::base64;
use crate::bridge::refusal;
use crate::core::desk::collection_title;
use crate::core::game::Game;
use crate::core::pgn::parse_pgn_text;
use crate::core::san::PIECE_LETTERS;
use crate::error::Result;
use crate::json::{Get, Map, Value, json};
use crate::render::fontprofile::available_profiles;

pub fn call(name: &str, request: &Value) -> Option<Result<Value>> {
    Some(match name {
        "build_book" => build_book(request),
        "export_book" => export_book(request),
        "book_options" => Ok(book_options()),
        "sample_page" => sample_page(request),
        "diagram_figure" => Ok(json!({"figure": Drawing::from_value(request).figure()})),
        "replace_image" => {
            let text = request.text("text");
            let after =
                replace_image(&text, &request.texts("names"), &Drawing::from_value(request));
            Ok(json!({"changed": after != text, "text": after}))
        }
        "append_to_body" => {
            Ok(match append_to_body(&request.text("text"), &request.text("markup")) {
                Some(text) => json!({"text": text}),
                None => refusal("the document has no body"),
            })
        }
        _ => return None,
    })
}

/// Builds a book, whose binary files go back in base64. With `cache_path` only
/// the games that changed since the last build are set again. A book without a
/// title takes one from the games, or else from `file_name`.
fn build_book(request: &Value) -> Result<Value> {
    let mut games: Vec<Game> = request.list("games").iter().map(Game::from_value).collect();
    let mut spec = BookSpec::from_project(request.field("spec"))?;
    if let Some(name) = request.some_text("file_name")
        && request.field("spec").some_text("title").is_none()
    {
        spec.title = collection_title(&games, &name);
    }
    let path = request.text("cache_path");
    let mut cache = (!path.is_empty()).then(|| BuildCache::load(&path));
    let mut book = build(&mut games, &spec, cache.as_mut())?;
    if let Some(cache) = cache {
        cache.save(&path)?;
    }

    let mut files = Map::new();
    let mut binary = Vec::new();
    for (href, data) in std::mem::take(&mut book.files) {
        let text = String::from_utf8(data).unwrap_or_else(|error| {
            binary.push(href.clone());
            base64::encode(error.as_bytes())
        });
        files.insert(href, text.into());
    }
    binary.sort_unstable();
    let mut reply = report(&book);
    reply["files"] = files.into();
    reply["binary"] = json!(binary);
    Ok(reply)
}

/// The first game of a PGN as one page, to show what a design looks like.
///
/// `problem` says why there is none: `no_game` or `no_page`. The images are left
/// out, because the book they belong to exists nowhere the page could find it.
fn sample_page(request: &Value) -> Result<Value> {
    static IMAGE: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"<img\b[^>]*>").expect("a valid pattern"));
    let mut games = parse_pgn_text(&request.text("text"), "sample.pgn").games;
    games.truncate(1);
    if games.is_empty() {
        return Ok(json!({"problem": "no_game"}));
    }
    let mut spec = BookSpec::from_project(request.field("spec"))?;
    // A page, not a book: an index of one entry would only cost time.
    spec.indexes.clear();
    spec.keep_source = false;
    let book = build(&mut games, &spec, None)?;
    let file = |is_wanted: fn(&str) -> bool| {
        let href = book.files.keys().filter(|href| is_wanted(href)).min()?;
        Some(String::from_utf8_lossy(&book.files[href]).into_owned())
    };
    let Some(page) = file(|href| href.contains("/Text/chapter_")) else {
        return Ok(json!({"problem": "no_page"}));
    };
    Ok(json!({
        "page": IMAGE.replace_all(&page, ""),
        "stylesheet": file(|href| href.ends_with("chessbook.css")),
        "warnings": report(&book)["warnings"],
    }))
}

/// The open book as HTML: `single`, one self-contained file; `printable`, the
/// same with its images beside it, which is what the PDF is made from; or
/// `folder`, a tree without the EPUB packaging.
fn export_book(request: &Value) -> Result<Value> {
    let files: Files = request
        .entries("files")
        .iter()
        .map(|(name, entry)| {
            let data = match entry.get("base64") {
                Some(_) => base64::decode(&entry.text("base64"))?,
                None => entry.text("text").into_bytes(),
            };
            Ok((name.clone(), data))
        })
        .collect::<Result<_>>()?;
    let encoded = |files: Files| -> Map<String, Value> {
        files.into_iter().map(|(name, data)| (name, base64::encode(&data).into())).collect()
    };
    let title = request.text("title");
    let language = request.filled("language", "en");
    // An assembled book with nothing in it is a valid page with a title, so the
    // caller is told how much there was.
    let sections = count_sections(&files);
    Ok(match request.text("mode").as_str() {
        "folder" => {
            let files = encoded(html_folder(&files, &title, &language));
            json!({"mode": "folder", "sections": sections, "files": files})
        }
        "printable" => {
            let (html, images) = assemble(&files, &title, &language, true, Assets::Beside);
            let images = encoded(images);
            json!({"mode": "printable", "html": html, "sections": sections, "images": images})
        }
        _ => {
            let (html, _) = assemble(&files, &title, &language, true, Assets::Inline);
            json!({"mode": "single", "html": html, "sections": sections})
        }
    })
}

/// Everything a book-settings dialog offers, and the defaults, so that the C++
/// does not keep the same lists a second time.
fn book_options() -> Value {
    let mut languages: Vec<&str> = PIECE_LETTERS.iter().map(|(code, _)| *code).collect();
    languages.sort_unstable();
    let mut profiles: Vec<String> = available_profiles().into_keys().collect();
    profiles.sort_unstable();
    json!({
        "templates": TEMPLATES.iter().map(Template::to_value).collect::<Vec<_>>(),
        "indexes": INDEX_KINDS,
        "diagram_modes": DiagramMode::ALL.map(DiagramMode::name),
        "notation_languages": languages,
        "font_profiles": profiles,
        "chapter_modes": ["none", "header", "count"],
        "defaults": BookSpec::default().to_project(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bridge::answer;

    const PGN: &str = "[Event \"Linares\"]\n[White \"A\"]\n[Black \"B\"]\n\n1. e4 {[#]} e5 *\n";

    #[test]
    fn a_sample_is_the_first_game_without_images() {
        let text = format!("{PGN}\n{}", PGN.replace("e4", "d4"));
        let reply = answer("sample_page", &json!({"text": text, "spec": {}}));
        let page = reply.text("page");
        assert!(page.contains("e4") && !page.contains("d4"), "{page}");
        assert!(page.contains("cb-diagram") && !page.contains("<img"), "{page}");
        assert!(reply.text("stylesheet").contains(".cb-diagram"));
        assert!(reply["warnings"].is_array());
    }

    #[test]
    fn a_sample_says_why_there_is_none() {
        assert_eq!(answer("sample_page", &json!({"text": ""}))["problem"], "no_game");
        let reply = answer("sample_page", &json!({"text": PGN, "spec": {"nonsense": 1}}));
        assert_eq!(reply["ok"], false);
    }

    #[test]
    fn a_book_without_a_title_is_named() {
        let package = |spec: Value, file_name: Value| {
            let games: Vec<Value> =
                parse_pgn_text(PGN, "").games.iter().map(Game::to_value).collect();
            let request = json!({"games": games, "spec": spec, "file_name": file_name});
            answer("build_book", &request)["files"].text("OEBPS/content.opf")
        };
        assert!(package(json!({}), "file".into()).contains(">Linares</dc:title>"));
        assert!(package(json!({"title": ""}), "file".into()).contains(">Linares</dc:title>"));
        assert!(package(json!({"title": "Mine"}), "file".into()).contains(">Mine</dc:title>"));
        assert!(!package(json!({}), Value::Null).contains("Linares</dc:title>"));
    }

    #[test]
    fn chapters_are_changed_through_the_bridge() {
        let drawing = json!({
            "text": "<body><p><img src=\"a.png\"/></p></body>",
            "names": ["a.png"], "fen": "f", "alt_text": "t", "href": "b.svg",
        });
        let reply = answer("replace_image", &drawing);
        let figure = answer("diagram_figure", &drawing).text("figure");
        assert_eq!(reply["changed"], true);
        assert_eq!(reply["text"], format!("<body>{figure}</body>"));
        assert_eq!(answer("append_to_body", &json!({"text": "x", "markup": "y"}))["ok"], false);
    }
}
